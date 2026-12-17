//! La sesión compartida dirige la rueda al monitor identificado por el nodo
//! PipeWire, incluso si hay dos salidas con la misma resolución.
use anyhow::{Context, Result, bail, ensure};
use ashpd::desktop::{
    PersistMode, ResponseError,
    remote_desktop::{Axis, DeviceType, RemoteDesktop},
    screencast::{CursorMode, Screencast, SourceType},
};
use std::{
    io::Write as _,
    os::fd::{AsRawFd, OwnedFd},
    path::{Path, PathBuf},
    time::Duration,
};

const TOKEN_FILE: &str = "portal-restore-token";

fn token_path() -> Option<PathBuf> {
    let mut path = crate::preferences::default_path().ok()?;
    path.set_file_name(TOKEN_FILE);
    Some(path)
}

fn load_token(path: &Path) -> Option<String> {
    let token = std::fs::read_to_string(path).ok()?;
    let token = token.trim();
    (!token.is_empty()).then(|| token.to_owned())
}

fn store_token(path: &Path, token: Option<&str>) -> std::io::Result<()> {
    let Some(token) = token.map(str::trim).filter(|token| !token.is_empty()) else {
        return match std::fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error),
        };
    };
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let temporary = path.with_extension("tmp");
    let mut file = {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.mode(0o600);
        }
        options.open(&temporary)?
    };
    file.write_all(token.as_bytes())?;
    file.write_all(b"\n")?;
    file.sync_all()?;
    std::fs::rename(&temporary, path)
}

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
        let token_path = token_path();
        let stored_token = token_path.as_deref().and_then(load_token);
        let restore_token = stored_token.as_deref();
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
                    restore_token,
                    PersistMode::ExplicitlyRevoked,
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
        let selected = match proxy.start(&session.0, None).await {
            Ok(request) => match request.response() {
                Ok(selected) => selected,
                Err(error) => {
                    if stored_token.is_some()
                        && let Some(path) = token_path.as_deref()
                    {
                        let _ = store_token(path, None);
                    }
                    return Err(error.into());
                }
            },
            Err(error) => {
                if stored_token.is_some()
                    && let Some(path) = token_path.as_deref()
                {
                    let _ = store_token(path, None);
                }
                return Err(error.into());
            }
        };
        if let Some(path) = token_path.as_deref()
            && let Err(error) = store_token(path, selected.restore_token())
        {
            eprintln!("capturador: no se pudo guardar el token del portal: {error}");
        }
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

#[cfg(test)]
mod token_tests {
    use super::*;

    #[test]
    fn restore_token_is_private_and_removed_when_absent() {
        let path = std::env::temp_dir().join(format!(
            "capturador-portal-token-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        store_token(&path, Some("  token-uno \n")).unwrap();
        assert_eq!(load_token(&path).as_deref(), Some("token-uno"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        store_token(&path, None).unwrap();
        assert!(!path.exists());
        store_token(&path, None).unwrap();
        assert_eq!(load_token(&path), None);
    }
}
