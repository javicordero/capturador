//! La sesión compartida dirige la rueda al monitor identificado por el nodo
//! PipeWire, incluso si hay dos salidas con la misma resolución.
use anyhow::{Context, Result, bail, ensure};
use ashpd::desktop::{
    PersistMode, ResponseError,
    remote_desktop::{Axis, DeviceType, RemoteDesktop},
    screencast::{CursorMode, Screencast, SourceType},
};
use std::{
    os::fd::{AsRawFd, OwnedFd},
    time::Duration,
};

// RAII también si falla Start, se cancela el permiso o expira la espera.
struct PortalSession(ashpd::desktop::Session<'static, RemoteDesktop<'static>>);
impl Drop for PortalSession {
    fn drop(&mut self) {
        async_io::block_on(futures_lite::future::race(
            async {
                let _ = self.0.close().await;
            },
            async {
                async_io::Timer::after(Duration::from_secs(2)).await;
            },
        ));
    }
}

pub struct PointerInjector {
    proxy: RemoteDesktop<'static>,
    session: PortalSession,
    node: u32,
    logical: Option<(i32, i32)>,
    monitor: Option<(i32, i32, i32, i32)>,
    fd: OwnedFd,
}

impl PointerInjector {
    pub fn open() -> Result<Option<Self>> {
        async_io::block_on(futures_lite::future::race(Self::create(), async {
            async_io::Timer::after(Duration::from_secs(180)).await;
            bail!("RemoteDesktop: timeout")
        }))
    }

    async fn create() -> Result<Option<Self>> {
        // Solo se vuelve al selector normal antes de presentar el diálogo.
        let setup = async {
            let proxy = RemoteDesktop::new().await?;
            ensure!(
                proxy
                    .available_device_types()
                    .await?
                    .contains(DeviceType::Pointer),
                "Sin puntero"
            );
            let cast = Screencast::new().await?;
            let sources = cast.available_source_types().await? & SourceType::Monitor;
            ensure!(
                sources.contains(SourceType::Monitor)
                    && cast
                        .available_cursor_modes()
                        .await?
                        .contains(CursorMode::Hidden),
                "Sin monitor o cursor oculto"
            );
            let session = PortalSession(proxy.create_session().await?);
            proxy
                .select_devices(
                    &session.0,
                    DeviceType::Pointer.into(),
                    None,
                    PersistMode::DoNot,
                )
                .await?
                .response()?;
            cast.select_sources(
                &session.0,
                CursorMode::Hidden,
                sources,
                false,
                None,
                PersistMode::DoNot,
            )
            .await?
            .response()?;
            Ok::<_, anyhow::Error>((proxy, cast, session))
        }
        .await;
        let Ok((proxy, cast, session)) = setup else {
            return Ok(None);
        };
        let selected = proxy.start(&session.0, None).await?.response()?;
        let stream = selected
            .streams()
            .and_then(|s| s.first())
            .context("Sin fuente de pantalla")?;
        let node = stream.pipe_wire_node_id();
        let monitor = stream.source_type() == Some(SourceType::Monitor)
            || (stream.source_type().is_none() && stream.position().is_some());
        let size = stream.size().filter(|&(w, h)| monitor && w > 0 && h > 0);
        let logical = size.filter(|_| selected.devices().contains(DeviceType::Pointer));
        let monitor_bounds = size.and_then(|(w, h)| stream.position().map(|(x, y)| (x, y, w, h)));
        let fd = cast.open_pipe_wire_remote(&session.0).await?;
        Ok(Some(Self {
            proxy,
            session,
            node,
            logical,
            monitor: monitor_bounds,
            fd,
        }))
    }

    pub fn cancelled(error: &anyhow::Error) -> bool {
        matches!(
            error.downcast_ref::<ashpd::Error>(),
            Some(ashpd::Error::Response(ResponseError::Cancelled))
        )
    }

    pub fn pipeline(&self) -> String {
        format!(
            "pipewiresrc fd={} path={} do-timestamp=true keepalive-time=250 always-copy=true",
            self.fd.as_raw_fd(),
            self.node
        )
    }

    pub fn can_scroll(&self) -> bool {
        self.logical.is_some()
    }

    /// Rectángulo lógico (x, y, ancho, alto) del monitor compartido, para
    /// colocar el overlay fullscreen en esa misma salida.
    pub fn monitor_bounds(&self) -> Option<(i32, i32, i32, i32)> {
        self.monitor
    }

    pub fn point_at(&self, x: f64, y: f64) -> Result<()> {
        let (w, h) = self.logical.context("Sin posición del monitor")?;
        ensure!(
            (0.0..1.0).contains(&x) && (0.0..1.0).contains(&y),
            "Fuera del monitor"
        );
        async_io::block_on(self.proxy.notify_pointer_motion_absolute(
            &self.session.0,
            self.node,
            x * f64::from(w),
            y * f64::from(h),
        ))?;
        Ok(())
    }

    pub fn wheel_down(&self) -> Result<()> {
        async_io::block_on(self.proxy.notify_pointer_axis_discrete(
            &self.session.0,
            Axis::Vertical,
            1,
        ))?;
        Ok(())
    }
}
