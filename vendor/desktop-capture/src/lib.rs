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

/// Capture cannot start. Only failures before the first consent request allow
/// a caller to offer its conventional still-image path.
#[derive(Debug)]
pub struct Unavailable;
impl std::fmt::Display for Unavailable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ScreenCast unavailable")
    }
}

use ashpd::enumflags2::BitFlags;

/// Advertised features, not consent or proof that a stream will start.
#[derive(Debug, Clone, Copy)]
pub struct Capabilities {
    pub sources: BitFlags<SourceType>,
    pub cursors: BitFlags<CursorMode>,
}

impl Capabilities {
    fn select(
        self,
        source: Source,
        hide_cursor: bool,
    ) -> Result<(BitFlags<SourceType>, CursorMode)> {
        let sources = match source {
            Source::Window => SourceType::Window.into(),
            Source::Monitor | Source::Monitors => SourceType::Monitor.into(),
            Source::WindowOrMonitor => (SourceType::Window | SourceType::Monitor) & self.sources,
        };
        ensure!(
            !sources.is_empty() && self.sources.contains(sources),
            "Unsupported ScreenCast source"
        );
        let cursor = if hide_cursor {
            CursorMode::Hidden
        } else {
            CursorMode::Embedded
        };
        ensure!(self.cursors.contains(cursor), "Unsupported cursor mode");
        Ok((sources, cursor))
    }

    pub fn supports(self, source: Source, hide_cursor: bool) -> bool {
        self.select(source, hide_cursor).is_ok()
    }
}

/// Read properties without creating a session or requesting permission.
fn portal() -> Result<(Screencast<'static>, Capabilities)> {
    async_io::block_on(futures_lite::future::race(
        async {
            let proxy = Screencast::new().await?;
            let sources = proxy.available_source_types().await?;
            let cursors = proxy.available_cursor_modes().await?;
            Ok((proxy, Capabilities { sources, cursors }))
        },
        async {
            async_io::Timer::after(Duration::from_secs(5)).await;
            bail!("ScreenCast capability query timed out")
        },
    ))
}

pub fn capabilities() -> Result<Capabilities> {
    portal().map(|(_, caps)| caps)
}

pub fn require_plugins(names: &[&str]) -> Result<()> {
    gst::init()?;
    let missing: Vec<_> = names
        .iter()
        .copied()
        .filter(|name| gst::ElementFactory::find(name).is_none())
        .collect();
    ensure!(
        missing.is_empty(),
        "GStreamer: falta / missing {}",
        missing.join(", ")
    );
    Ok(())
}

const BASE: &[&str] = &["pipewiresrc", "videoconvert"];

/// Independent checks: a missing encoder must not hide a portal failure or vice versa.
pub fn diagnostics(extra: &[&str]) -> String {
    let portal = match capabilities() {
        Ok(c) => format!(
            "window={} monitor={} hidden_cursor={} embedded_cursor={}",
            c.sources.contains(SourceType::Window),
            c.sources.contains(SourceType::Monitor),
            c.cursors.contains(CursorMode::Hidden),
            c.cursors.contains(CursorMode::Embedded)
        ),
        Err(e) => format!("{e:#}"),
    };
    let plugins = require_plugins(&[BASE, extra].concat())
        .err()
        .map_or_else(|| "GStreamer: OK".to_owned(), |e| format!("{e:#}"));
    format!("ScreenCast: {portal}\n{plugins}")
}

/// Keep one authorized session open through preview and recording. None = cancelled.
pub fn with_sources<T>(
    source: Source,
    hide_cursor: bool,
    cancelled: impl Fn() -> bool,
    run: impl FnOnce(&[u32], &dyn Fn(u32) -> Result<Input>) -> Result<T>,
) -> Result<Option<T>> {
    require_plugins(BASE).context(Unavailable)?;
    let (proxy, caps) = portal().context(Unavailable)?;
    let (sources, cursor) = caps.select(source, hide_cursor).context(Unavailable)?;
    if cancelled() {
        return Ok(None);
    }
    let session = async_io::block_on(proxy.create_session()).context(Unavailable)?;
    let authorize = async {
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
        self.poll_for(Duration::from_millis(50), read)
    }

    /// Wait for errors or EOS for up to `delay`, then borrow the latest new sample.
    /// A zero delay checks the bus and sample without blocking.
    pub fn poll_for<T>(
        &mut self,
        delay: Duration,
        read: impl FnOnce(i32, i32, &[u8]) -> Result<T>,
    ) -> Result<Option<T>> {
        let delay = gst::ClockTime::try_from(delay)?;
        let bus = self.pipe.bus().context("GStreamer bus")?;
        let types = [gst::MessageType::Error, gst::MessageType::Eos];
        let message = if delay.is_zero() {
            bus.pop_filtered(&types)
        } else {
            bus.timed_pop_filtered(delay, &types)
        };
        if let Some(msg) = message {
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
    fn only_requests_advertised_sources_and_cursor() {
        let caps = Capabilities {
            sources: SourceType::Window.into(),
            cursors: CursorMode::Hidden.into(),
        };
        assert_eq!(
            caps.select(Source::WindowOrMonitor, true).unwrap().0,
            BitFlags::from(SourceType::Window)
        );
        assert!(!caps.supports(Source::Monitors, true));
        assert!(!caps.supports(Source::Window, false));
        let virtual_only = Capabilities {
            sources: SourceType::Virtual.into(),
            ..caps
        };
        assert!(!virtual_only.supports(Source::WindowOrMonitor, true));
    }

    #[test]
    fn reads_real_rgba_and_can_cancel() -> Result<()> {
        let mut frames = Frames::start(
            "videotestsrc is-live=true pattern=red ! video/x-raw,width=64,height=48",
        )?;
        assert!(frames.first(|| true)?.is_none());
        let (w, h, b) = frames.first(|| false)?.unwrap();
        assert_eq!((w, h, b.len()), (64, 48, 64 * 48 * 4));
        assert_eq!(&b[..4], &[255, 0, 0, 255]);
        let start = Instant::now();
        loop {
            if let Some(next) = frames.poll_for(Duration::from_millis(10), |_, _, pixels| {
                Ok(pixels[..4].to_vec())
            })? {
                assert_eq!(next, &b[..4]);
                break;
            }
            ensure!(start.elapsed() < Duration::from_secs(3), "No second frame");
        }
        frames.pipe.bus().unwrap().post(gst::message::Eos::new())?;
        assert!(frames.poll_for(Duration::ZERO, |_, _, _| Ok(())).is_err());
        Ok(())
    }
}
