//! Layout puro: tamaño de miniatura y tarjeta, presupuesto por área de
//! trabajo, rectángulos de la pila y anclaje en píxeles físicos.
use super::*;

impl ToastStack {
    /// Tamaño de la miniatura de una captura de `dimensions` dentro de la caja
    /// `max`, conservando el aspecto. Usa todo el lado que la caja permite: la
    /// captura nunca queda diminuta dentro de un área grande.
    pub fn thumb_size_pt(dimensions: (u32, u32), max: (f32, f32)) -> (f32, f32) {
        let (width, height) = sanitized_dimensions(dimensions);
        let max_w = sanitized_side(max.0, THUMB_MAX_WIDTH_PT);
        let max_h = sanitized_side(max.1, THUMB_MAX_HEIGHT_PT);
        let fit = (max_w / width).min(max_h / height);
        ((width * fit).max(1.0), (height * fit).max(1.0))
    }

    /// Caja máxima que admite el área de trabajo `work_area_pt` con `count`
    /// tarjetas: ancho útil entre márgenes y alto repartido entre la pila, de
    /// modo que N tarjetas sigan cabiendo por encima del borde inferior.
    pub fn budget_max_thumb(work_area_pt: (f32, f32), count: usize) -> (f32, f32) {
        let count = count.clamp(1, MAX_VISIBLE) as f32;
        let work_w = sanitized_side(work_area_pt.0, THUMB_MAX_WIDTH_PT);
        let work_h = sanitized_side(work_area_pt.1, THUMB_MAX_HEIGHT_PT);
        let max_w = (work_w - RIGHT_MARGIN_PT - LEFT_SAFE_PT - CARD_PADDING_PT * 2.0)
            .clamp(THUMB_MIN_PT, THUMB_MAX_WIDTH_PT);
        let usable_h = work_h
            - BOTTOM_MARGIN_PT
            - TOP_SAFE_PT
            - (count - 1.0) * CARD_GAP_PT
            - count * CARD_PADDING_PT * 2.0;
        let max_h = (usable_h / count).clamp(THUMB_MIN_PT, THUMB_MAX_HEIGHT_PT);
        (max_w, max_h)
    }

    /// Tamaño de la tarjeta `index`: la miniatura y su aire, sin estirarse; una
    /// tarjeta de texto mide su caja fija. La barra de acciones se superpone a
    /// la miniatura al pasar el puntero, así que no suma alto; el ancho mínimo
    /// reserva sitio para que la barra quepa sin cambiar el tamaño de la tarjeta.
    pub fn card_size_pt(&self, index: usize) -> Option<(f32, f32)> {
        let card = self.cards.get(index)?;
        Some(match card.dimensions() {
            Some(dimensions) => {
                let (width, height) = Self::thumb_size_pt(dimensions, self.max_thumb_pt);
                (
                    width.max(BAR_MIN_WIDTH) + CARD_PADDING_PT * 2.0,
                    height + CARD_PADDING_PT * 2.0,
                )
            }
            None => (MESSAGE_CARD_WIDTH_PT, MESSAGE_CARD_HEIGHT_PT),
        })
    }

    /// Ancho de la ventana: la tarjeta más ancha de la pila (sin hueco
    /// horizontal desperdiciado).
    pub fn window_width_pt(&self) -> f32 {
        (0..self.cards.len())
            .filter_map(|index| self.card_size_pt(index))
            .map(|(width, _)| width)
            .fold(MIN_WINDOW_SIZE_PT.0, f32::max)
    }

    /// Espacio de la barra común y su separación de la primera tarjeta.
    pub(super) fn group_height(&self) -> f32 {
        if self.selected_ids().nth(1).is_some() {
            BAR_HEIGHT + CARD_GAP_PT
        } else {
            0.0
        }
    }

    pub fn window_height_pt(&self) -> f32 {
        let count = self.cards.len().min(MAX_VISIBLE);
        if count == 0 {
            return 0.0;
        }
        let cards: f32 = (0..count)
            .filter_map(|index| self.card_size_pt(index))
            .map(|(_, height)| height)
            .sum();
        self.group_height() + cards + count.saturating_sub(1) as f32 * CARD_GAP_PT
    }

    /// Rectángulo puro de la tarjeta `index` en coordenadas de la ventana, en
    /// puntos: `(x, y, ancho, alto)`. Las tarjetas se alinean a la derecha y se
    /// apilan de arriba abajo en orden de llegada.
    pub fn card_rect(&self, index: usize) -> Option<(f32, f32, f32, f32)> {
        if index >= MAX_VISIBLE {
            return None;
        }
        let (width, height) = self.card_size_pt(index)?;
        let mut y = self.group_height();
        for previous in 0..index {
            let (_, previous_height) = self.card_size_pt(previous)?;
            y += previous_height + CARD_GAP_PT;
        }
        Some((self.window_width_pt() - width, y, width, height))
    }

    /// Posiciones `(x, y)` de las tarjetas actuales (sin scroll).
    pub fn card_positions(&self) -> Vec<(f32, f32)> {
        (0..self.cards.len().min(MAX_VISIBLE))
            .filter_map(|index| self.card_rect(index))
            .map(|(x, y, _, _)| (x, y))
            .collect()
    }

    /// Rectángulo físico `(x, y, ancho, alto)` de la tarjeta `index` a `dpi`,
    /// redondeando **cada borde** por separado.
    ///
    /// No usa `platform::client_pixels`: ese conversor es de *tamaños* y nunca
    /// devuelve 0 (Windows rechaza una ventana de tamaño cero), así que un
    /// desplazamiento de 0 pt saldría como 1 px y la tarjeta parecería
    /// sobresalir del cliente. Al redondear los bordes, dos tarjetas contiguas
    /// comparten la separación esperada y el borde derecho del aviso coincide
    /// exactamente con el ancho del cliente a cualquier escala.
    pub fn card_pixel_rect(&self, index: usize, dpi: u32) -> Option<(i32, i32, i32, i32)> {
        let (x, y, w, h) = self.card_rect(index)?;
        let scale = crate::platform::dpi_scale(dpi);
        let edge = |pt: f32| (f64::from(pt) * scale).round() as i32;
        let (left, top) = (edge(x), edge(y));
        Some((left, top, edge(x + w) - left, edge(y + h) - top))
    }
}
/// Dimensiones de captura saneadas: un valor vacío cae a 16:10.
fn sanitized_dimensions(dimensions: (u32, u32)) -> (f32, f32) {
    let (width, height) = (dimensions.0 as f32, dimensions.1 as f32);
    if width.is_finite() && height.is_finite() && width >= 1.0 && height >= 1.0 {
        (width, height)
    } else {
        (16.0, 10.0)
    }
}

/// Lado saneado: no finito o no positivo cae a `fallback`.
pub(super) fn sanitized_side(value: f32, fallback: f32) -> f32 {
    if value.is_finite() && value > 0.0 {
        value
    } else {
        fallback
    }
}

/// Escala de monitor saneada (winit siempre da una positiva).
pub(super) fn sanitized_scale(scale: f64) -> f64 {
    if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    }
}

/// Convierte un tamaño lógico en puntos a píxeles físicos redondeando como
/// Rune, nunca a cero.
pub(super) fn logical_to_px(size_pt: (f32, f32), scale: f64) -> (i32, i32) {
    let px = |value: f32| (f64::from(value.max(0.0)) * scale).round().max(1.0) as i32;
    (px(size_pt.0), px(size_pt.1))
}

/// Esquina superior izquierda, en píxeles físicos del escritorio, que deja una
/// ventana de `size_px` pegada a la esquina inferior derecha de `work_area`:
/// [`RIGHT_MARGIN_PT`] a la izquierda de su borde derecho y
/// [`BOTTOM_MARGIN_PT`] por encima de su borde inferior, ambos escalados por
/// `scale`.
///
/// Si la ventana no cabe, se recorta al origen del área de trabajo (nunca sale
/// por arriba ni por la izquierda). Puro, para probar la aritmética sin
/// ventana.
pub fn anchor_position(
    work_area: ((i32, i32), (u32, u32)),
    size_px: (i32, i32),
    scale: f64,
) -> (i32, i32) {
    let scale = sanitized_scale(scale);
    let inset = (f64::from(RIGHT_MARGIN_PT) * scale).round() as i32;
    let margin = (f64::from(BOTTOM_MARGIN_PT) * scale).round() as i32;
    let ((x, y), (width, height)) = work_area;
    let right = x.saturating_add(width as i32);
    let bottom = y.saturating_add(height as i32);
    (
        (right - size_px.0.max(1) - inset).max(x),
        (bottom - size_px.1.max(1) - margin).max(y),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::toast::test_support::*;

    #[test]
    fn appending_keeps_earlier_cards_and_heights_grow_at_the_bottom() {
        let mut s = stack();
        push(&mut s, 1, true);
        let first = s.card_rect(0).unwrap();
        push(&mut s, 2, true);
        push(&mut s, 3, true);

        assert_eq!(s.card_rect(0), Some(first));
        assert_eq!(s.card_rect(0).unwrap().1, 0.0, "la primera empieza arriba");
        let second = s.card_rect(1).unwrap();
        let third = s.card_rect(2).unwrap();
        assert!(second.1 > first.1 && third.1 > second.1);
        assert_eq!(s.ids(), vec![1, 2, 3]);
        assert_eq!(
            s.window_height_pt(),
            s.card_size_pt(0).unwrap().1 * 3.0 + CARD_GAP_PT * 2.0
        );
        assert_eq!(s.count(), 3);
    }

    #[test]
    fn dismissing_a_middle_card_reflows_and_lowers_the_window() {
        let mut s = stack();
        for id in 1..=3 {
            push(&mut s, id, true);
        }
        let (_, card_height) = s.card_size_pt(0).unwrap();
        let before = s.window_height_pt();
        assert!(s.dismiss(2));
        assert_eq!(s.ids(), vec![1, 3]);
        assert_eq!(
            s.card_rect(1).unwrap().1,
            s.card_rect(0).unwrap().1 + card_height + CARD_GAP_PT
        );
        assert_eq!(s.window_height_pt(), before - card_height - CARD_GAP_PT);
        assert!(!s.dismiss(99), "descartar dos veces no cambia nada");
    }

    /// La tarjeta se ciñe a la miniatura: ancho = miniatura + aire, alto según
    /// el aspecto de la captura (no un cuadrado fijo) y el ancho de la ventana
    /// es el de la tarjeta más ancha.
    #[test]
    fn the_card_hugs_the_thumbnail_and_follows_the_capture_aspect() {
        let mut s = stack();
        push_sized(&mut s, 1, LANDSCAPE, true);
        let (thumb_w, thumb_h) = ToastStack::thumb_size_pt(LANDSCAPE, s.max_thumb_pt());
        assert!(
            (thumb_w / thumb_h - 640.0 / 400.0).abs() < 0.01,
            "aspecto apaisado: {thumb_w}x{thumb_h}"
        );
        assert!(
            (thumb_w - THUMB_MAX_WIDTH_PT).abs() < 0.01
                || (thumb_h - THUMB_MAX_HEIGHT_PT).abs() < 0.01,
            "usa todo el lado que la caja permite: {thumb_w}x{thumb_h}"
        );
        let (card_w, card_h) = s.card_size_pt(0).unwrap();
        assert!((card_w - (thumb_w + CARD_PADDING_PT * 2.0)).abs() < 0.01);
        assert!(
            (card_h - (thumb_h + CARD_PADDING_PT * 2.0)).abs() < 0.01,
            "la tarjeta es la miniatura y su aire: {card_h} vs {thumb_h}"
        );
        assert!(
            (s.window_width_pt() - card_w).abs() < 0.01,
            "sin hueco horizontal desperdiciado"
        );

        // Una captura vertical cambia el alto, no se fuerza a cuadrado.
        let mut portrait = stack();
        push_sized(&mut portrait, 2, PORTRAIT, true);
        let (portrait_w, portrait_h) = ToastStack::thumb_size_pt(PORTRAIT, portrait.max_thumb_pt());
        assert!(
            portrait_h > portrait_w,
            "vertical: {portrait_w}x{portrait_h}"
        );
        assert!((portrait_h - THUMB_MAX_HEIGHT_PT).abs() < 0.01);
        assert!(
            (portrait_w / portrait_h - 400.0 / 640.0).abs() < 0.01,
            "aspecto vertical"
        );

        // Dimensiones inválidas no rompen: cae a un aspecto sano.
        let (safe_w, safe_h) =
            ToastStack::thumb_size_pt((0, 0), (THUMB_MAX_WIDTH_PT, THUMB_MAX_HEIGHT_PT));
        assert!(safe_w >= 1.0 && safe_h >= 1.0);
        let (nan_w, nan_h) =
            ToastStack::thumb_size_pt((u32::MAX, u32::MAX), (f32::NAN, f32::INFINITY));
        assert!(nan_w.is_finite() && nan_h.is_finite());
    }

    #[test]
    fn heights_have_no_overlaps_or_gaps_at_common_scales() {
        for scale in [1.0_f32, 1.5, 1.75] {
            let dpi = (96.0 * scale).round() as u32;
            for n in 1..=MAX_VISIBLE {
                let mut s = stack();
                for id in 1..=n as u64 {
                    // Alterna aspectos: cada tarjeta tiene su alto.
                    let dimensions = if id % 2 == 0 { PORTRAIT } else { LANDSCAPE };
                    push_sized(&mut s, id, dimensions, true);
                }
                let (width_px, height_px) =
                    crate::platform::client_pixels(s.window_width_pt(), s.window_height_pt(), dpi);
                let mut previous_bottom = None;
                for index in 0..n {
                    // Bordes redondeados por separado (card_pixel_rect), no
                    // tamaños: `client_pixels` convertiría el desplazamiento 0
                    // en 1 px y la tarjeta parecería sobresalir.
                    let (x_px, y_px, w_px, h_px) = s.card_pixel_rect(index, dpi).expect("rect");
                    assert!(x_px >= 0 && x_px + w_px <= width_px, "ancho n={n}");
                    if let Some(bottom) = previous_bottom {
                        // Cada borde se redondea por separado: el hueco esperado es
                        // CARD_GAP_PT con tolerancia de 1 px.
                        let gap_px = crate::platform::client_pixels(0.0, CARD_GAP_PT, dpi).1;
                        assert!(y_px >= bottom, "solape n={n} scale={scale}");
                        assert!(
                            (y_px - bottom - gap_px).abs() <= 1,
                            "hueco n={n} scale={scale}: {} px, esperado {gap_px}",
                            y_px - bottom
                        );
                    }
                    previous_bottom = Some(y_px + h_px);
                }
                // WIN-01: la ventana mide exactamente la pila, sin aire exterior.
                assert_eq!(
                    height_px,
                    previous_bottom.unwrap(),
                    "alto n={n} scale={scale}"
                );
            }
        }
    }

    /// El hueco entre tarjetas apiladas es real y el alto total lo incluye, con
    /// alturas variables por aspecto (no un alto uniforme). Falla si el hueco
    /// es cero.
    #[test]
    fn stacked_cards_keep_a_visible_gap_and_the_total_height_includes_it() {
        let aspects: [(u32, u32); 4] = [(800, 200), (400, 400), (640, 400), (400, 640)];
        let mut s = stack();
        for (index, dimensions) in aspects.iter().enumerate() {
            push_sized(&mut s, index as u64 + 1, *dimensions, true);
        }
        let heights: Vec<f32> = (0..aspects.len())
            .filter_map(|index| s.card_size_pt(index))
            .map(|(_, height)| height)
            .collect();
        assert_eq!(heights.len(), aspects.len());
        assert!(
            heights
                .windows(2)
                .any(|pair| (pair[0] - pair[1]).abs() > 0.01),
            "la prueba necesita alturas variables: {heights:?}"
        );
        let total = heights.iter().sum::<f32>() + CARD_GAP_PT * (heights.len() - 1) as f32;
        assert!(
            (s.window_height_pt() - total).abs() < 0.01,
            "alto total {} != suma {} + huecos",
            s.window_height_pt(),
            heights.iter().sum::<f32>()
        );
        for index in 1..aspects.len() {
            let (_, previous_y, _, previous_height) = s.card_rect(index - 1).unwrap();
            let (_, y, _, _) = s.card_rect(index).unwrap();
            let gap = y - (previous_y + previous_height);
            assert!(gap > 0.0, "hueco cero antes de la tarjeta {index}");
            assert!(
                (gap - CARD_GAP_PT).abs() < 0.01,
                "hueco inconsistente {gap} != {CARD_GAP_PT}"
            );
        }

        // El layout real dibuja el mismo hueco y la pila entera llena la
        // ventana: si el alto total no contara los huecos, la de arriba se
        // saldría por el borde superior.
        let size = (s.window_width_pt(), s.window_height_pt());
        let runtime = render(s, size, true);
        let first = element(&runtime, "toast-card-1");
        assert!(
            first.rect[1].abs() < 0.01,
            "la pila no empieza arriba: {:?}",
            first.rect
        );
        let mut previous_bottom = first.rect[1] + first.rect[3];
        for id in 2..=aspects.len() as u64 {
            let card = element(&runtime, &format!("toast-card-{id}"));
            let gap = card.rect[1] - previous_bottom;
            assert!(
                gap > 0.0,
                "sin hueco dibujado antes de la tarjeta {id}: {gap}"
            );
            assert!(
                (gap - CARD_GAP_PT).abs() < 0.5,
                "hueco dibujado inconsistente antes de {id}: {gap}"
            );
            previous_bottom = card.rect[1] + card.rect[3];
        }
        assert!(
            (previous_bottom - size.1).abs() < 0.5,
            "la pila no llena la ventana: {previous_bottom} != {}",
            size.1
        );
    }

    #[test]
    fn height_is_capped_at_max_visible_and_card_rect_beyond_is_none() {
        let mut s = stack();
        for id in 1..=MAX_VISIBLE as u64 + 3 {
            push(&mut s, id, true);
        }
        assert_eq!(s.count(), MAX_VISIBLE);
        assert!(s.card_rect(MAX_VISIBLE).is_none());
        assert_eq!(ToastStack::default().window_height_pt(), 0.0);
    }

    /// WIN-01: el cliente es exactamente la pila: una captura 640×400 mide
    /// 358×226 (miniatura 352×220 + aire; la barra se superpone al pasar el
    /// puntero) y tres 358×694.
    #[test]
    fn one_card_is_358_by_226_and_three_cards_are_358_by_694() {
        let near = |a: f32, b: f32| (a - b).abs() < 0.01;
        let mut one = stack();
        push_sized(&mut one, 1, LANDSCAPE, true);
        let (width, height) = one.card_size_pt(0).unwrap();
        assert!(
            near(width, 358.0) && near(height, 226.0),
            "{width}×{height}"
        );
        let (x, y, w, h) = one.card_rect(0).unwrap();
        assert!(near(x, 0.0) && near(y, 0.0) && near(w, width) && near(h, height));
        assert!(near(one.window_height_pt(), 226.0));

        let mut three = stack();
        for id in 1..=3 {
            push_sized(&mut three, id, LANDSCAPE, true);
        }
        assert!(near(
            three.window_height_pt(),
            226.0 * 3.0 + CARD_GAP_PT * 2.0
        ));
        assert!(near(three.card_rect(1).unwrap().1, 234.0));
        assert!(near(three.card_rect(2).unwrap().1, 468.0));
    }

    /// Cliente == superficie: la raíz llena el viewport exacto, sin relleno
    /// exterior, y la tarjeta ocupa la pila entera cuando es la única.
    #[test]
    fn client_equals_surface_at_every_scale() {
        let near = |a: f32, b: f32| (a - b).abs() < 0.01;
        for scale in [1.0_f32, 1.5, 1.75] {
            let mut with_card = stack();
            push_sized(&mut with_card, 1, LANDSCAPE, true);
            let size = (with_card.window_width_pt(), with_card.window_height_pt());
            let mut card_runtime = rune::Runtime::new(
                with_card,
                view,
                size,
                rune::Env {
                    system_dark: true,
                    scale,
                },
            );
            card_runtime.frame(0.0);
            let elements = card_runtime.elements();
            let root_index = elements
                .iter()
                .position(|e| e.key.as_deref() == Some("toast-root"))
                .expect("sin elemento toast-root");
            let root_rect = elements[root_index].rect;
            assert!(
                near(root_rect[0], 0.0)
                    && near(root_rect[1], 0.0)
                    && near(root_rect[2], size.0)
                    && near(root_rect[3], size.1),
                "la raíz no mide el cliente a escala {scale}: {root_rect:?}"
            );
            assert_eq!(elements[root_index].inset, [0.0; 4], "relleno exterior");
            let card = element(&card_runtime, "toast-card-1");
            assert!(
                near(card.rect[0], 0.0)
                    && near(card.rect[1], 0.0)
                    && near(card.rect[2], size.0)
                    && near(card.rect[3], size.1),
                "la única tarjeta ocupa la pila a escala {scale}: {:?}",
                card.rect
            );
            assert!(
                (card.layer_opacity - 1.0).abs() < 0.01,
                "sin desvanecido la tarjeta es opaca"
            );
        }
    }

    /// La pila se ancla abajo a la derecha del área de trabajo: márgenes
    /// pequeños y un ancho máximo sensato, sin invadir el HUD de arriba.
    #[test]
    fn placement_constants_anchor_to_the_bottom_right() {
        assert_eq!(RIGHT_MARGIN_PT, 16.0);
        assert_eq!(BOTTOM_MARGIN_PT, 16.0);
        assert_eq!(MAX_CARD_WIDTH_PT, 366.0);
        assert_eq!(MAX_CARD_HEIGHT_PT, 226.0);
        assert!(MIN_WINDOW_SIZE_PT.0 < MAX_CARD_WIDTH_PT);
        assert!(MIN_WINDOW_SIZE_PT.1 < MAX_CARD_HEIGHT_PT);
    }

    /// 1/3/N tarjetas: la esquina inferior derecha del área de trabajo queda
    /// fija (con hueco para la barra de tareas) y la pila crece hacia arriba.
    #[test]
    fn anchor_position_one_three_or_n_stays_bottom_right_and_grows_upwards() {
        // 1080p con barra de tareas de 40 px: área de trabajo 1920×1040.
        let work = ((0, 0), (1920, 1040));
        let scale = 1.0;
        let mut previous_top = i32::MAX;
        for count in 1..=MAX_VISIBLE {
            let mut s = stack();
            s.set_max_thumb_pt(ToastStack::budget_max_thumb((1920.0, 1040.0), count));
            for id in 1..=count as u64 {
                push_sized(&mut s, id, LANDSCAPE, true);
            }
            let size = logical_to_px((s.window_width_pt(), s.window_height_pt()), scale);
            let (x, y) = anchor_position(work, size, scale);
            assert_eq!(
                x + size.0,
                1920 - RIGHT_MARGIN_PT as i32,
                "borde derecho fijo con {count} tarjetas"
            );
            assert_eq!(
                y + size.1,
                1040 - BOTTOM_MARGIN_PT as i32,
                "borde inferior fijo con {count} tarjetas"
            );
            assert!(y >= 0, "no se sale por arriba con {count} tarjetas");
            assert!(
                y < previous_top,
                "al crecer sube el borde superior ({count})"
            );
            assert!(
                size.1 + BOTTOM_MARGIN_PT as i32 <= 1040,
                "la pila cabe en el área de trabajo"
            );
            previous_top = y;
        }
    }

    /// Monitores a la izquierda o arriba del principal: el origen negativo se
    /// conserva y la ventana no se sale.
    #[test]
    fn anchor_position_keeps_negative_origins_inside_the_work_area() {
        let work = ((-1920, -100), (1920, 1032));
        let size = (358, 226);
        let (x, y) = anchor_position(work, size, 1.0);
        assert_eq!(x, -1920 + 1920 - 358 - 16);
        assert_eq!(y, -100 + 1032 - 226 - 16);
        assert!(x >= work.0.0 && y >= work.0.1);
    }

    /// DPI 175 %: márgenes y tamaño se escalan; una ventana más grande que el
    /// área de trabajo se recorta al origen en vez de salirse.
    #[test]
    fn anchor_position_scales_with_dpi_and_clamps_oversized_windows() {
        let work = ((0, 0), (3840, 2080));
        let (x, y) = anchor_position(work, (641, 396), 1.75);
        assert_eq!(x, 3840 - 641 - 28);
        assert_eq!(y, 2080 - 396 - 28);
        let (x, y) = anchor_position(((0, 0), (100, 100)), (500, 500), 1.0);
        assert_eq!((x, y), (0, 0), "no se sale por arriba/izquierda");
    }

    /// El presupuesto reparte el alto del área de trabajo: con N tarjetas la
    /// pila entera (y el margen inferior) cabe incluso en una pantalla pequeña.
    #[test]
    fn budget_keeps_the_full_stack_inside_small_work_areas() {
        for work in [(1920.0_f32, 1040.0_f32), (1366.0, 728.0), (800.0, 560.0)] {
            for count in 1..=MAX_VISIBLE {
                let max = ToastStack::budget_max_thumb(work, count);
                assert!(max.0 >= THUMB_MIN_PT && max.0 <= THUMB_MAX_WIDTH_PT);
                assert!(max.1 >= THUMB_MIN_PT && max.1 <= THUMB_MAX_HEIGHT_PT);
                let mut s = stack();
                s.set_max_thumb_pt(max);
                for id in 1..=count as u64 {
                    push_sized(&mut s, id, LANDSCAPE, true);
                }
                let total = s.window_height_pt() + BOTTOM_MARGIN_PT;
                assert!(
                    total <= work.1 + 0.01,
                    "{} tarjetas en {work:?}: {total} pt no caben",
                    count
                );
                assert!(
                    s.window_width_pt() + RIGHT_MARGIN_PT <= work.0,
                    "ancho fuera del área de trabajo"
                );
            }
        }
    }
}
