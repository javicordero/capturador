//! Blocking ScreenCast session for a worker. No UI, encoding or global input.
use anyhow::{Context, Result, bail, ensure};
use ashpd::desktop::{
    PersistMode, ResponseError,
    screencast::{CursorMode, Screencast, SourceType},
};
use gst::prelude::*;
use std::{
    os::fd::{AsRawFd, OwnedFd},
    time::{Duration, Instant},
};

#[derive(Clone, Copy)]
pub enum Source {
    Window,
    Monitor,
    Monitors,
    WindowOrMonitor,
}

/// The descriptor must outlive the pipeline that uses its node.
pub struct Input {
    fd: OwnedFd,
    node: u32,
}

impl Input {
    pub fn pipeline(&self) -> String {
        format!(
            "pipewiresrc fd={} path={} do-timestamp=true keepalive-time=250 always-copy=true",
            self.fd.as_raw_fd(),
            self.node
        )
    }
}

/// Keep one authorized session open through preview and recording. None = cancelled.
pub fn with_sources<T>(
    source: Source,
    hide_cursor: bool,
    cancelled: impl Fn() -> bool,
    run: impl FnOnce(&[u32], &dyn Fn(u32) -> Result<Input>) -> Result<T>,
) -> Result<Option<T>> {
    gst::init()?;
    for name in ["pipewiresrc", "videoconvert"] {
        ensure!(
            gst::ElementFactory::find(name).is_some(),
            "GStreamer: missing {name}"
        );
    }
    let proxy = async_io::block_on(Screencast::new())?;
    let session = async_io::block_on(proxy.create_session())?;
    let authorize = async {
        let available = proxy.available_source_types().await?;
        let sources = match source {
            Source::Window => SourceType::Window.into(),
            Source::Monitor | Source::Monitors => SourceType::Monitor.into(),
            Source::WindowOrMonitor => (SourceType::Window | SourceType::Monitor) & available,
        };
        ensure!(
            !sources.is_empty() && available.contains(sources),
            "Unsupported ScreenCast source"
        );
        let cursor = if hide_cursor {
            CursorMode::Hidden
        } else {
            CursorMode::Embedded
        };
        ensure!(
            proxy.available_cursor_modes().await?.contains(cursor),
            "Unsupported cursor mode"
        );
        let multi = matches!(source, Source::Monitors);
        proxy
            .select_sources(&session, cursor, sources, multi, None, PersistMode::DoNot)
            .await?
            .response()?;
        let streams = proxy.start(&session, None).await?.response()?;
        let ids: Vec<_> = streams
            .streams()
            .iter()
            .map(|s| s.pipe_wire_node_id())
            .collect();
        ensure!(!ids.is_empty(), "No source");
        ensure!(!multi || ids.len() > 1, "Two displays required");
        Ok(Some(ids))
    };
    let cancel = async {
        let start = Instant::now();
        while !cancelled() {
            ensure!(
                start.elapsed() < Duration::from_secs(180),
                "ScreenCast timeout"
            );
            async_io::Timer::after(Duration::from_millis(100)).await;
        }
        Ok(None)
    };
    let result: Result<Option<Vec<u32>>> =
        async_io::block_on(futures_lite::future::race(authorize, cancel));
    let result = match result {
        Ok(Some(ids)) => run(&ids, &|node| {
            Ok(Input {
                fd: async_io::block_on(proxy.open_pipe_wire_remote(&session))?,
                node,
            })
        })
        .map(Some),
        Ok(None) => Ok(None),
        Err(e)
            if matches!(
                e.downcast_ref::<ashpd::Error>(),
                Some(ashpd::Error::Response(ResponseError::Cancelled))
            ) =>
        {
            Ok(None)
        }
        Err(e) => Err(e.context("ScreenCast")),
    };
    let _ = async_io::block_on(session.close());
    result
}

/// Bounded preview: only the latest sample is retained, no frame queue.
pub struct Frames {
    pipe: gst::Pipeline,
    sink: gst::Element,
    last: Option<gst::Buffer>,
}
impl Drop for Frames {
    fn drop(&mut self) {
        let _ = self.pipe.set_state(gst::State::Null);
    }
}
impl Frames {
    pub fn start(input: &str) -> Result<Self> {
        gst::init()?;
        let pipe = gst::parse::launch(&format!(
            "{input} ! videoconvert ! video/x-raw,format=RGBA ! fakesink name=still sync=false"
        ))?
        .downcast::<gst::Pipeline>()
        .map_err(|_| anyhow::anyhow!("GStreamer pipeline"))?;
        let sink = pipe.by_name("still").context("Missing sink")?;
        let frames = Self {
            pipe,
            sink,
            last: None,
        };
        frames.pipe.set_state(gst::State::Playing)?;
        Ok(frames)
    }

    /// The callback borrows the frame: callers only copy their selected pixels.
    pub fn poll<T>(
        &mut self,
        read: impl FnOnce(i32, i32, &[u8]) -> Result<T>,
    ) -> Result<Option<T>> {
        let bus = self.pipe.bus().context("GStreamer bus")?;
        if let Some(msg) = bus.timed_pop_filtered(
            gst::ClockTime::from_mseconds(50),
            &[gst::MessageType::Error, gst::MessageType::Eos],
        ) {
            if let gst::MessageView::Error(e) = msg.view() {
                bail!("{}", e.error());
            }
            bail!("PipeWire: EOS");
        }
        let Some(sample) = self.sink.property::<Option<gst::Sample>>("last-sample") else {
            return Ok(None);
        };
        let buf = sample.buffer().context("Missing buffer")?;
        if self
            .last
            .as_ref()
            .is_some_and(|last| last.as_ptr() == buf.as_ptr())
        {
            return Ok(None);
        }
        let caps = sample
            .caps()
            .context("caps")?
            .structure(0)
            .context("format")?;
        let (w, h) = (caps.get::<i32>("width")?, caps.get::<i32>("height")?);
        let pixels = buf.map_readable()?;
        ensure!(
            w > 0
                && h > 0
                && w <= 32768
                && h <= 32768
                && pixels.len() == w as usize * h as usize * 4,
            "RGBA stride"
        );
        self.last = Some(buf.to_owned());
        read(w, h, &pixels).map(Some)
    }

    pub fn first(&mut self, cancelled: impl Fn() -> bool) -> Result<Option<(i32, i32, Vec<u8>)>> {
        let start = Instant::now();
        while !cancelled() {
            ensure!(
                start.elapsed() < Duration::from_secs(10),
                "PipeWire: timeout"
            );
            if let Some(frame) = self.poll(|w, h, b| {
                ensure!(b.len() <= 256 * 1024 * 1024, "Preview too large");
                Ok((w, h, b.to_vec()))
            })? {
                return Ok(Some(frame));
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_real_rgba_and_can_cancel() -> Result<()> {
        let mut frames = Frames::start(
            "videotestsrc is-live=true pattern=red ! video/x-raw,width=64,height=48",
        )?;
        assert!(frames.first(|| true)?.is_none());
        let (w, h, b) = frames.first(|| false)?.unwrap();
        assert_eq!((w, h, b.len()), (64, 48, 64 * 48 * 4));
        assert_eq!(&b[..4], &[255, 0, 0, 255]);
        Ok(())
    }
}
