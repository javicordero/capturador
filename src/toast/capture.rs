//! Captura en disco: abrir con el visor del sistema, arrastrar como archivo y
//! materializar la miniatura cuando el PNG original ya no existe.
use std::path::{Path, PathBuf};

use rune::{DragItem, DragOperation};

use super::*;

impl ToastStack {
    /// Exporta la selección si se arrastra una de sus tarjetas; si no, solo `id`.
    ///
    /// Devuelve `None` si la tarjeta no existe o falta algún PNG:
    /// el arrastre exige un archivo real, no materializa nada.
    pub fn drag_item(&self, id: u64) -> Option<DragItem> {
        let source = self.cards.iter().find(|card| card.id == id)?;
        let mut item = DragItem::new().operation(DragOperation::Copy);
        for card in &self.cards {
            if card.id == id || (source.selected && card.selected) {
                item = item.file(card.path().filter(|path| path.is_file())?);
            }
        }
        Some(item)
    }

    /// Asegura un PNG abrible para `id`: la ruta de la tarjeta si sigue en
    /// disco o, si no, la miniatura ya decodificada escrita en
    /// [`materialized_path`]. Devuelve la ruta lista para abrir.
    pub fn prepare_open(&mut self, id: u64) -> Option<PathBuf> {
        if let Some(path) = self.path(id).filter(|path| path.is_file()) {
            return Some(path.to_path_buf());
        }
        let target = materialized_path(id);
        if target.is_file() {
            return Some(target);
        }
        self.materialize_png(id)
    }

    /// Escribe la miniatura decodificada de `id` como PNG en la ruta estable.
    /// Sin miniatura decodificada no hay nada que materializar.
    fn materialize_png(&self, id: u64) -> Option<PathBuf> {
        let thumb = self.thumbs.get(&id)?;
        let (width, height, rgba) = thumb.image.pixels().to_rgba()?;
        if width == 0 || height == 0 {
            return None;
        }
        let path = materialized_path(id);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).ok()?;
        }
        image::RgbaImage::from_raw(width, height, rgba)?
            .save(&path)
            .ok()?;
        Some(path)
    }
}
/// Ruta estable donde el aviso materializa la miniatura de `id` cuando el PNG
/// original ya no está: `%TEMP%\capturador-aviso\captura-<id>.png`.
///
/// Es determinista para que `ui.rs` pueda comprobarla después de recibir
/// [`Command::Open`] sin consultar el estado del aviso, y sobrevive a la tarjeta
/// (el visor puede tardar en leer el archivo).
pub fn materialized_path(id: u64) -> PathBuf {
    std::env::temp_dir()
        .join(MATERIALIZED_DIR)
        .join(format!("captura-{id}.png"))
}

/// Abre `path` con `open` solo si el archivo existe.
///
/// La costura `open` permite probar la decisión (existe / falta / error) sin
/// lanzar ningún visor real; en producción es [`open_in_default_app`], que
/// delega en la fachada de plataforma.
pub fn open_capture_with(
    path: &Path,
    open: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<(), OpenError> {
    if !path.is_file() {
        return Err(OpenError::Missing);
    }
    open(path).map_err(OpenError::Failed)
}

/// Muestra `path` en su carpeta con `reveal` solo si el archivo existe.
///
/// Misma costura que [`open_capture_with`] para probar la decisión sin abrir
/// un gestor de archivos real; en producción es [`show_in_folder`].
pub fn show_in_folder_with(
    path: &Path,
    reveal: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<(), OpenError> {
    if !path.is_file() {
        return Err(OpenError::Missing);
    }
    reveal(path).map_err(OpenError::Failed)
}

/// Abre `path` con el visor por defecto del sistema.
pub fn open_in_default_app(path: &Path) -> Result<(), String> {
    crate::platform::open_in_default_app(path)
}

/// Muestra `path` seleccionado en el gestor de archivos del sistema.
pub fn show_in_folder(path: &Path) -> Result<(), String> {
    crate::platform::show_in_folder(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::toast::test_support::*;
    use std::time::SystemTime;

    /// Doble clic: emite `Open(id)` una sola vez. Una pulsación simple no hace
    /// nada (la tarjeta no tiene `on_press`), y el gesto lo resuelve Rune con el
    /// intervalo del sistema, no un umbral inventado.
    #[test]
    fn double_press_opens_once_and_a_single_press_does_not() {
        let (mut s, seen) = recording_stack();
        s.push(1, png(1), SystemTime::now(), LANDSCAPE, false);
        let size = (s.window_width_pt(), s.window_height_pt());
        let mut runtime = rune::Runtime::new(s, view, size, rune::Env::new(true, 1.0));
        runtime.frame(0.0);
        let (x, y) = runtime.find("toast-card-1").expect("tarjeta visible");

        runtime.pointer_move(x, y);
        runtime.pointer_down(x, y);
        runtime.pointer_up(x, y);
        runtime.frame(1.0 / 60.0);
        assert!(
            seen.lock().unwrap().is_empty(),
            "una pulsación simple no abre"
        );

        runtime.pointer_down(x, y);
        runtime.pointer_up(x, y);
        runtime.frame(1.0 / 60.0);
        assert_eq!(
            *seen.lock().unwrap(),
            vec![Action {
                command: Command::Open,
                ids: vec![1]
            }],
            "el doble clic emite Open con su id, una sola vez"
        );
    }

    /// El arrastre de la tarjeta pide una sesión del sistema con el PNG real
    /// (no una ruta inventada) y no emite `Open`.
    #[test]
    fn dragging_the_card_asks_for_the_real_png_as_a_file() {
        let (mut s, seen) = recording_stack();
        let path = png(3);
        s.push(3, path.clone(), SystemTime::now(), LANDSCAPE, false);
        let size = (s.window_width_pt(), s.window_height_pt());
        let mut runtime = rune::Runtime::new(s, view, size, rune::Env::new(true, 1.0));
        runtime.frame(0.0);
        let (x, y) = runtime.find("toast-card-3").expect("tarjeta visible");

        runtime.pointer_move(x, y);
        runtime.pointer_down(x, y);
        runtime.pointer_move(x + 20.0, y);
        runtime.frame(1.0 / 60.0);
        assert!(
            runtime
                .events
                .iter()
                .any(|event| event.starts_with("drag-out ")),
            "la tarjeta pide el arrastre del sistema: {:?}",
            runtime.events
        );
        let drag = runtime.state.drag_item(3).expect("el PNG existe");
        assert_eq!(drag.paths().to_vec(), vec![path]);
        assert!(
            seen.lock().unwrap().is_empty(),
            "arrastrar no abre la captura"
        );

        runtime.pointer_up(x + 20.0, y);
        runtime.frame(1.0 / 60.0);

        // Sin archivo real no se ofrece ningún arrastre.
        let mut missing = stack();
        missing.push(
            9,
            std::env::temp_dir()
                .join("opencode")
                .join("toast-arrastre-sin-archivo.png"),
            SystemTime::now(),
            LANDSCAPE,
            false,
        );
        assert!(missing.drag_item(9).is_none());
    }

    /// Si el PNG de la tarjeta ya no está, el doble clic materializa la
    /// miniatura decodificada en la ruta estable de `%TEMP%`; sin miniatura no
    /// hay nada que materializar.
    #[test]
    fn prepare_open_materializes_the_thumbnail_when_the_original_png_is_gone() {
        let id = 90_000 + (std::process::id() as u64);
        let source = std::env::temp_dir()
            .join("opencode")
            .join(format!("toast-materialize-{}-{id}.png", std::process::id()));
        std::fs::create_dir_all(source.parent().unwrap()).unwrap();
        std::fs::copy(png(5), &source).expect("copia del PNG sintético");

        let mut s = stack();
        s.push(id, source.clone(), SystemTime::now(), LANDSCAPE, false);
        s.thumbnail(id)
            .expect("miniatura pedida")
            .wait()
            .expect("PNG decodificado");
        let target = materialized_path(id);
        let _ = std::fs::remove_file(&target);
        std::fs::remove_file(&source).expect("se borra el original");

        let opened = s.prepare_open(id).expect("materializa la miniatura");
        assert_eq!(opened, target);
        assert!(opened.is_file());
        let decoded = image::open(&opened).expect("PNG materializado válido");
        assert!(decoded.width() > 0 && decoded.height() > 0);
        let _ = std::fs::remove_file(&opened);

        let mut without_thumb = stack();
        without_thumb.push(
            id + 1,
            std::env::temp_dir()
                .join("opencode")
                .join("toast-sin-miniatura.png"),
            SystemTime::now(),
            LANDSCAPE,
            false,
        );
        assert_eq!(without_thumb.prepare_open(id + 1), None);
    }

    /// La costura de apertura solo llama al abridor si el archivo existe y
    /// propaga su error; las pruebas no lanzan ningún visor real.
    #[test]
    fn open_capture_with_checks_the_file_before_calling_the_opener() {
        let path = png(7);
        let opened = std::cell::RefCell::new(Vec::new());
        open_capture_with(&path, |p| {
            opened.borrow_mut().push(p.to_path_buf());
            Ok(())
        })
        .expect("abre el archivo existente");
        assert_eq!(opened.borrow().as_slice(), std::slice::from_ref(&path));

        let missing = std::env::temp_dir()
            .join("opencode")
            .join("toast-abrir-sin-archivo.png");
        let _ = std::fs::remove_file(&missing);
        let called = std::cell::Cell::new(false);
        assert_eq!(
            open_capture_with(&missing, |_| {
                called.set(true);
                Ok(())
            }),
            Err(OpenError::Missing)
        );
        assert!(!called.get(), "sin archivo no se llama al visor");

        assert_eq!(
            open_capture_with(&path, |_| Err("sin visor".into())),
            Err(OpenError::Failed("sin visor".into()))
        );
    }

    #[test]
    fn show_in_folder_with_checks_the_file_before_calling_the_revealer() {
        let path = png(8);
        let shown = std::cell::RefCell::new(Vec::new());
        show_in_folder_with(&path, |p| {
            shown.borrow_mut().push(p.to_path_buf());
            Ok(())
        })
        .expect("muestra el archivo existente");
        assert_eq!(shown.borrow().as_slice(), std::slice::from_ref(&path));

        let missing = std::env::temp_dir()
            .join("opencode")
            .join("toast-mostrar-sin-archivo.png");
        let _ = std::fs::remove_file(&missing);
        let called = std::cell::Cell::new(false);
        assert_eq!(
            show_in_folder_with(&missing, |_| {
                called.set(true);
                Ok(())
            }),
            Err(OpenError::Missing)
        );
        assert!(!called.get(), "sin archivo no se abre la carpeta");

        assert_eq!(
            show_in_folder_with(&path, |_| Err("sin gestor de archivos".into())),
            Err(OpenError::Failed("sin gestor de archivos".into()))
        );
    }
}
