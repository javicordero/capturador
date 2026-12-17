//! El diálogo del portal puede dejar el foco en otra aplicación. KWin ordena
//! las ventanas visibles bajo el centro del recorte, incluso con layer-shell.
//! Solo se activa una ventana al iniciar el gesto; nunca al dibujar o en reposo.
use super::*;
use std::io::Write;

struct Reply(mpsc::SyncSender<(bool, bool)>);

#[zbus::interface(name = "com.capturador.ScrollFocus")]
impl Reply {
    fn focused(&self, ok: bool, excluded: bool) {
        let _ = self.0.try_send((ok, excluded));
    }
}

fn center(c: Crop, (x, y, w, h): (i32, i32, i32, i32)) -> (i64, i64) {
    let axis = |origin: i32, span: i32, start: i32, length: i32, frame: i32| {
        i64::from(origin)
            + (2 * i64::from(start) + i64::from(length)) * i64::from(span) / (2 * i64::from(frame))
    };
    (
        axis(x, w, c.left, c.width, c.frame.0),
        axis(y, h, c.top, c.height, c.frame.1),
    )
}

pub(super) fn activate(crop: Crop, monitor: Option<(i32, i32, i32, i32)>) -> Result<bool> {
    let Some(bounds) = monitor.filter(|_| crate::platform::is_kde_session()) else {
        return Ok(false);
    };
    let (x, y) = center(crop, bounds);
    let (tx, rx) = mpsc::sync_channel(1);
    let _bus = async_io::block_on(async {
        let bus = zbus::connection::Builder::session()?
            .method_timeout(Duration::from_millis(500))
            .serve_at("/ScrollFocus", Reply(tx))?
            .build()
            .await?;
        let destination = bus.unique_name().context("D-Bus")?;
        // Archivo privado de un solo uso. Solo se interpolan enteros y el
        // nombre único asignado por el bus, nunca datos de las ventanas.
        let mut file = tempfile::Builder::new()
            .prefix("capturador-focus-")
            .tempfile_in(
                std::env::var_os("XDG_RUNTIME_DIR")
                    .map(std::path::PathBuf::from)
                    .unwrap_or_else(std::env::temp_dir),
            )?;
        let pid = std::process::id();
        let (_, _, width, height) = bounds;
        writeln!(
            file,
            r#"
const windows = workspace.windowAt({{x: {x}, y: {y}}}, -1);
// En Plasma 6.8 la superficie layer-shell también es normalWindow.
const selector = windows.find(w => w.pid === {pid} &&
    Math.abs(w.frameGeometry.width - {width}) <= 1 &&
    Math.abs(w.frameGeometry.height - {height}) <= 1);
if (selector && typeof selector.excludeFromCapture === "boolean")
    selector.excludeFromCapture = true;
const target = windows.find(w => w.pid !== {pid} && (w.normalWindow || w.dialog));
if (target && target.wantsInput && workspace.activeWindow !== target)
    workspace.activeWindow = target;
callDBus("{destination}", "/ScrollFocus", "com.capturador.ScrollFocus", "Focused",
         !!target && workspace.activeWindow === target, !!selector && selector.excludeFromCapture === true);
"#
        )?;
        let name = file
            .path()
            .file_name()
            .and_then(|n| n.to_str())
            .context("KWin script")?;
        let path = file.path().to_str().context("KWin script")?;
        let manager =
            zbus::Proxy::new(&bus, "org.kde.KWin", "/Scripting", "org.kde.kwin.Scripting").await?;
        let id: i32 = manager.call("loadScript", &(path, name)).await?;
        ensure!(id >= 0, "KWin: loadScript");
        let run = bus
            .call_method(
                Some("org.kde.KWin"),
                format!("/Scripting/Script{id}"),
                Some("org.kde.kwin.Script"),
                "run",
                &(),
            )
            .await;
        let _: zbus::Result<bool> = manager.call("unloadScript", &(name,)).await;
        run?;
        drop(manager);
        Ok::<_, anyhow::Error>(bus)
    })?;
    match rx.recv_timeout(Duration::from_millis(350)) {
        Ok((true, excluded)) => Ok(excluded),
        _ => bail!(
            "No se pudo enfocar la ventana seleccionada / Could not focus the selected window"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn center_on_scaled_secondary_monitor() {
        let c = Crop {
            left: 100,
            top: 200,
            width: 800,
            height: 600,
            frame: (1920, 1080),
        };
        assert_eq!(center(c, (-1536, 32, 1536, 864)), (-1136, 432));
    }
}
