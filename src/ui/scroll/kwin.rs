//! El portal describe el monitor. En Plasma se puede contrastar el límite
//! inferior de una ventana con la imagen autorizada antes de abrir el selector.
use super::*;

pub(super) struct Window {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    zone: i32,
}

impl Window {
    pub fn at_bottom(&self, c: Crop, y: i32) -> bool {
        c.left >= self.left
            && c.left + c.width <= self.right
            && c.top >= self.top
            && c.top < self.bottom - self.zone
            && (y - self.bottom).abs() <= self.zone
    }
}

pub(super) fn windows(
    monitor: Option<(i32, i32, i32, i32)>,
    frame: (i32, i32),
    pixels: &[u8],
) -> Vec<Window> {
    let Some((x, y, w, h)) = monitor else {
        return vec![];
    };
    if !crate::platform::is_kde_session() || w <= 0 || h <= 0 {
        return vec![];
    }
    let rects = async_io::block_on(futures_lite::future::or(query(), async {
        async_io::Timer::after(Duration::from_millis(150)).await;
        Ok(vec![])
    }))
    .unwrap_or_default();
    visible_windows((x, y, w, h), frame, pixels, rects)
}

fn visible_windows(
    (x, y, w, h): (i32, i32, i32, i32),
    frame: (i32, i32),
    pixels: &[u8],
    rects: Vec<[f64; 4]>,
) -> Vec<Window> {
    let sx = frame.0 as f64 / w as f64;
    let sy = frame.1 as f64 / h as f64;
    rects
        .into_iter()
        .filter_map(|[l, t, width, height]| {
            let win = Window {
                left: ((l - x as f64) * sx).round() as i32,
                top: ((t - y as f64) * sy).round() as i32,
                right: ((l + width - x as f64) * sx).round() as i32,
                bottom: ((t + height - y as f64) * sy).round() as i32,
                zone: (24. * sy).round() as i32,
            };
            // KRunner también lista ventanas tapadas. No activar un borde
            // intermedio si la línea de separación no aparece en la captura.
            let a = win.left.max(0);
            let b = win.right.min(frame.0);
            if b - a < 120 || height < 180. || win.bottom < 4 || win.bottom + 3 >= frame.1 {
                return None;
            }
            let pixel = |x: i32, y: i32| {
                let start = (y as usize * frame.0 as usize + x as usize) * 4;
                &pixels[start..start + 3]
            };
            let visible = (0..32)
                .filter(|i| {
                    let x = a + (b - a) * (2 * i + 1) / 64;
                    let inside = pixel(x, win.bottom - 3);
                    (-1..=2).any(|dy| {
                        pixel(x, win.bottom + dy)
                            .iter()
                            .zip(inside)
                            .any(|(a, b)| a.abs_diff(*b) > 18)
                    })
                })
                .count();
            (visible >= 24).then_some(win)
        })
        .collect()
}

// Únicamente lectura; descartar títulos, iconos e identificadores al salir.
async fn query() -> zbus::Result<Vec<[f64; 4]>> {
    type Props = std::collections::HashMap<String, zbus::zvariant::OwnedValue>;
    type Entry = (String, String, String, i32, f64, Props);
    let bus = zbus::Connection::session().await?;
    let runner =
        zbus::Proxy::new(&bus, "org.kde.KWin", "/WindowsRunner", "org.kde.krunner1").await?;
    let kwin = zbus::Proxy::new(&bus, "org.kde.KWin", "/KWin", "org.kde.KWin").await?;
    let entries: Vec<Entry> = runner.call("Match", &("",)).await?;
    let mut result = Vec::new();
    for (id, ..) in entries.into_iter().take(48) {
        let Some((_, uuid)) = id.split_once('_') else {
            continue;
        };
        let Ok(props): zbus::Result<Props> = kwin.call("getWindowInfo", &(uuid,)).await else {
            continue;
        };
        if props.get("minimized").and_then(|v| bool::try_from(v).ok()) != Some(false) {
            continue;
        }
        let num = |key: &str| f64::try_from(props.get(key)?).ok();
        if let (Some(x), Some(y), Some(w), Some(h)) =
            (num("x"), num("y"), num("width"), num("height"))
        {
            result.push([x, y, w, h]);
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fractional_scale_visible_edge_and_covered_window() {
        let mut pixels = vec![0; 500 * 400 * 4];
        pixels[300 * 500 * 4..].fill(200);
        let windows = visible_windows(
            (800, 0, 400, 320),
            (500, 400),
            &pixels,
            vec![[840., 40., 320., 200.], [840., 40., 320., 230.]],
        );
        assert_eq!(windows.len(), 1);
        let c = Crop {
            frame: (500, 400),
            top: 75,
            left: 70,
            width: 320,
            height: 215,
        };
        assert!(windows[0].at_bottom(c, 290));
        assert!(!windows[0].at_bottom(c, 220));
        assert!(!windows[0].at_bottom(Crop { left: 10, ..c }, 290));
    }

    #[test]
    #[ignore = "requiere una sesión de Plasma con ventanas abiertas"]
    fn kwin_geometry() {
        let rects = async_io::block_on(query()).unwrap();
        assert!(rects.iter().any(|[_, _, w, h]| *w > 0. && *h > 0.));
    }
}
