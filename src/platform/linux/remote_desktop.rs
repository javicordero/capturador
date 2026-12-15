//! Rueda sintética en Wayland vía el portal RemoteDesktop (un solo consumidor:
//! la captura con scroll de Capturador; por eso no vive en desktop-platform).
//!
//! Solo se pide el dispositivo de puntero, sin teclado ni movimiento absoluto:
//! el eje cae en la ventana bajo el puntero físico, que el llamador coloca
//! haciendo click-through su ventana de preview en ese instante. El token de
//! restauración se cachea en memoria del proceso (PersistMode::Application)
//! para no repetir el diálogo de permiso en capturas posteriores.
//!
//! Sin el portal, sin el dispositivo de puntero concedido o ante cualquier
//! error se devuelve Err y el llamador degrada al desplazamiento manual.

use std::sync::{Mutex, OnceLock};

use anyhow::{Context, Result, bail, ensure};
use ashpd::desktop::PersistMode;
use ashpd::desktop::remote_desktop::{Axis, DeviceType, RemoteDesktop};
use ashpd::enumflags2::BitFlags;
use std::time::Duration;

fn token_cache() -> &'static Mutex<Option<String>> {
    static TOKENS: OnceLock<Mutex<Option<String>>> = OnceLock::new();
    TOKENS.get_or_init(|| Mutex::new(None))
}

/// Sesión RemoteDesktop concedida con acceso de puntero.
pub struct PointerInjector {
    proxy: RemoteDesktop<'static>,
    session: ashpd::desktop::Session<'static, RemoteDesktop<'static>>,
}

impl PointerInjector {
    /// Crea la sesión y pide el diálogo de permiso (bloqueante, con tope).
    /// Err si el compositor no anuncia puntero en RemoteDesktop (p. ej.
    /// wlroots) o si el usuario deniega.
    pub fn new() -> Result<Self> {
        async_io::block_on(futures_lite::future::race(Self::create(), async {
            async_io::Timer::after(Duration::from_secs(180)).await;
            bail!("RemoteDesktop: timeout esperando el permiso")
        }))
    }

    async fn create() -> Result<Self> {
        let proxy = RemoteDesktop::new().await.context("RemoteDesktop")?;
        let available = proxy
            .available_device_types()
            .await
            .context("RemoteDesktop sin AvailableDeviceTypes")?;
        let pointer: BitFlags<DeviceType> = DeviceType::Pointer.into();
        ensure!(available.contains(pointer), "RemoteDesktop sin puntero");
        let session = proxy.create_session().await.context("RemoteDesktop")?;
        let token = token_cache().lock().ok().and_then(|t| t.clone());
        proxy
            .select_devices(
                &session,
                pointer,
                token.as_deref(),
                PersistMode::Application,
            )
            .await
            .context("RemoteDesktop")?
            .response()
            .context("RemoteDesktop")?;
        let selected = proxy
            .start(&session, None)
            .await
            .context("RemoteDesktop")?
            .response()
            .context("RemoteDesktop")?;
        ensure!(
            selected.devices().contains(pointer),
            "RemoteDesktop sin puntero concedido"
        );
        if let Some(token) = selected.restore_token()
            && let Ok(mut slot) = token_cache().lock()
        {
            *slot = Some(token.to_owned());
        }
        Ok(Self { proxy, session })
    }

    /// Un notch de rueda hacia abajo en la ventana bajo el puntero físico.
    pub fn wheel_down(&mut self) -> Result<()> {
        async_io::block_on(async {
            self.proxy
                .notify_pointer_axis_discrete(&self.session, Axis::Vertical, 1)
                .await
        })
        .context("NotifyPointerAxisDiscrete")
    }
}

impl Drop for PointerInjector {
    fn drop(&mut self) {
        let _ = async_io::block_on(self.session.close());
    }
}
