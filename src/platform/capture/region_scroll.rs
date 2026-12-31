//! La franja de referencia permanece estable mientras el usuario ajusta
//! la selección. El último fotograma permite ampliarla fuera de la franja.
use super::Region;
use crate::platform::capture::stitching::DEFAULT_MAX_STITCH_BYTES;
use anyhow::{Result, ensure};
use desktop_region::Crop;

pub(crate) struct Live {
    pub crop: Crop,
    initial: Crop,
    rows: std::collections::VecDeque<u8>,
    position: i64,
    offset: usize,
    last: Vec<u8>,
    previous: Crop,
    pub unmatched: bool,
    /// Filas finales de la franja que se sustituyen en cuanto llegan limpias.
    footer: usize,
}

impl Live {
    pub fn new(crop: Crop, bytes: &[u8]) -> Result<Self> {
        let mut this = Self {
            crop,
            initial: crop,
            rows: Default::default(),
            position: 0,
            offset: 0,
            last: Vec::new(),
            previous: crop,
            unmatched: false,
            footer: 0,
        };
        let strip = this.strip(crop.frame.0, crop.frame.1, bytes)?;
        ensure!(strip.len() <= DEFAULT_MAX_STITCH_BYTES, "Scroll: 256 MiB");
        this.rows.extend(strip);
        this.last.extend_from_slice(bytes);
        Ok(this)
    }

    /// Las últimas `footer` filas de cada franja no son fiables: al ampliar por
    /// abajo mandan las del fotograma nuevo.
    #[cfg(any(windows, test))]
    pub(crate) fn with_footer(mut self, footer: usize) -> Self {
        self.footer = footer;
        self
    }

    #[cfg(target_os = "linux")]
    pub fn strip_height(&self) -> i32 {
        self.initial.height
    }

    fn reference(&self) -> Crop {
        Crop {
            top: self.initial.top,
            height: self.initial.height,
            ..self.crop
        }
    }

    fn strip<'a>(&self, w: i32, h: i32, bytes: &'a [u8]) -> Result<&'a [u8]> {
        let c = self.reference();
        ensure!(
            (w, h) == c.frame && w > 0 && h > 0,
            "La fuente cambió de tamaño / Source resized"
        );
        ensure!(
            c.top >= 0
                && c.height > 0
                && c.top <= h - c.height
                && c.left >= 0
                && c.width > 0
                && c.left <= w - c.width,
            "Invalid selection"
        );
        let stride = w as usize * 4;
        ensure!(bytes.len() == stride * h as usize, "Invalid RGBA frame");
        Ok(&bytes[c.top as usize * stride..(c.top + c.height) as usize * stride])
    }

    pub fn height(&self) -> usize {
        self.rows.len() / (self.crop.frame.0 as usize * 4)
    }

    pub fn fold(&mut self, w: i32, h: i32, bytes: &[u8]) -> Result<()> {
        let strip = self.strip(w, h, bytes)?;
        let stride = w as usize * 4;
        let c = self.reference();
        let n = c.height as usize;
        // Al ensanchar hay un marco antiguo dentro del área nueva. Medir
        // sobre la parte común hasta que llegue el primer fotograma limpio.
        let prev = self.previous;
        let left = c.left.max(prev.left);
        let right = (c.left + c.width).min(prev.left + prev.width);
        let common = Crop {
            left,
            width: right - left,
            ..c
        };
        let track = if common.width >= 16 { common } else { c };
        let Some(motion) = movement(self.strip(w, h, &self.last)?, strip, stride, track) else {
            self.unmatched = true;
            return Ok(());
        };
        self.unmatched = false;
        let delta = motion.delta;
        if delta == 0 && c.left == prev.left && c.width == prev.width {
            return Ok(());
        }
        let start = self.offset as isize + delta;
        let prepend = (-start).max(0) as usize;
        let offset = start.max(0) as usize;
        let total = self.height();
        let needed = (total + prepend).max(offset + n);
        ensure!(
            needed <= DEFAULT_MAX_STITCH_BYTES / stride,
            "Scroll: 256 MiB"
        );

        // Posición de la vista dentro del intervalo ya visitado. Volver por
        // él solo mueve el cursor; solo se amplía al superar un extremo.
        if prepend > 0 {
            let seam = motion.first.max(prepend);
            self.rows.drain(..(seam - prepend) * stride);
            self.rows.extend(&strip[..seam * stride]);
            self.rows.rotate_right(seam * stride);
        } else if offset + n > total {
            let seam = motion
                .last
                .min((total - offset).saturating_sub(self.footer));
            self.rows.truncate((offset + seam) * stride);
            self.rows.extend(&strip[seam * stride..]);
        }
        self.offset = offset;
        self.position += delta as i64;
        debug_assert_eq!(self.height(), needed);
        // En compositores sin exclusión de la capa, recuperar el borde
        // anterior únicamente donde la fila de la página siga coincidiendo.
        if c.left < prev.left || c.left + c.width > prev.left + prev.width {
            let rows = self.rows.make_contiguous();
            for y in 0..n {
                let src = y * stride;
                let dst = (offset + y) * stride;
                let a = track.left as usize * 4;
                let b = a + track.width as usize * 4;
                if rows[dst + a..dst + b] != strip[src + a..src + b] {
                    continue;
                }
                for (a, b) in [
                    (c.left, prev.left.min(c.left + c.width)),
                    ((prev.left + prev.width).max(c.left), c.left + c.width),
                ] {
                    if a < b {
                        let range = a as usize * 4..b as usize * 4;
                        rows[dst + range.start..dst + range.end]
                            .copy_from_slice(&strip[src + range.start..src + range.end]);
                    }
                }
            }
        }
        self.previous = c;
        self.last.copy_from_slice(bytes);
        Ok(())
    }

    pub fn position(&self) -> i64 {
        self.position
    }
    fn output_range(&self) -> (i64, i64, i64) {
        let c = self.crop;
        // La coordenada de pantalla se traslada al intervalo cosido incluso
        // tras volver por filas ya visitadas. Conservar los extremos intactos.
        let origin = self.offset as i64 - i64::from(self.initial.top);
        let top = if c.top == self.initial.top {
            0
        } else {
            origin + i64::from(c.top)
        };
        let bottom = if c.top + c.height == self.initial.top + self.initial.height {
            self.height() as i64
        } else {
            origin + i64::from(c.top + c.height)
        };
        (origin, top, bottom)
    }

    #[cfg(windows)]
    pub(crate) fn output_height(&self) -> i64 {
        let (_, top, bottom) = self.output_range();
        bottom - top
    }

    pub fn finish(self) -> Region {
        let c = self.crop;
        let (origin, top, bottom) = self.output_range();
        let height = (bottom - top) as usize;
        let stride = c.frame.0 as usize * 4;
        let width = c.width as usize * 4;
        // Compactar sobre el mismo búfer para evitar duplicar una captura larga.
        let total = self.height() as i64;
        let mut rows: Vec<u8> = self.rows.into();
        let mut written = 0;
        for y in top.max(0)..bottom.min(total) {
            let from = y as usize * stride + c.left as usize * 4;
            rows.copy_within(from..from + width, written);
            written += width;
        }
        rows.truncate(written);
        // Las filas que exceden la franja se leen del último fotograma válido.
        for y in total.max(top)..bottom {
            let from = (y - origin) as usize * stride + c.left as usize * 4;
            rows.extend_from_slice(&self.last[from..from + width]);
        }
        let tail = rows.len();
        for y in top..bottom.min(0) {
            let from = (y - origin) as usize * stride + c.left as usize * 4;
            rows.extend_from_slice(&self.last[from..from + width]);
        }
        rows.rotate_left(tail);
        rows.shrink_to_fit();
        debug_assert_eq!(rows.len(), height * width);
        for p in rows.as_chunks_mut::<4>().0 {
            p[3] = 255;
        }
        Region {
            width: c.width as u32,
            height: height as u32,
            rgba: rows,
            hdr: None,
        }
    }
}

struct Movement {
    delta: isize,
    first: usize,
    last: usize,
}

// Primero comprobar filas completas. Una columna fija, una animación o una
// barra lateral pueden cambiar todas las filas; en ese caso se exige acuerdo
// entre bandas independientes y se omiten las que no se han movido.
fn movement(old: &[u8], new: &[u8], stride: usize, crop: Crop) -> Option<Movement> {
    let margin = (crop.width as usize / 8).min(32);
    let x = crop.left as usize + margin;
    let width = crop.width as usize - 2 * margin;
    let n = old.len() / stride;
    let row = |y: usize| y * stride + x * 4..y * stride + (x + width) * 4;
    if (0..n).all(|y| old[row(y)] == new[row(y)]) {
        return Some(Movement {
            delta: 0,
            first: 0,
            last: n - 1,
        });
    }
    if let Some(m) = band(old, new, stride, x, width) {
        return Some(m);
    }
    if width < 48 {
        return None;
    }
    let mut candidates = Vec::new();
    for i in 0..5 {
        let start = width * i / 5;
        let end = width * (i + 1) / 5;
        if let Some(m) = band(old, new, stride, x + start, end - start) {
            candidates.push(m);
        }
    }
    for m in &candidates {
        let same = candidates.iter().filter(|v| v.delta == m.delta);
        let count = same.clone().count();
        if count >= 2 && count * 2 > candidates.len() {
            return Some(Movement {
                delta: m.delta,
                first: same.clone().map(|v| v.first).min()?,
                last: same.map(|v| v.last).max()?,
            });
        }
    }
    None
}

fn band(old: &[u8], new: &[u8], stride: usize, x: usize, width: usize) -> Option<Movement> {
    let n = old.len() / stride;
    let row = |y: usize| y * stride + x * 4..y * stride + (x + width) * 4;
    let mut positions = std::collections::HashMap::with_capacity(n);
    for y in 0..n {
        positions
            .entry(crc32fast::hash(&old[row(y)]))
            .and_modify(|v| *v = None)
            .or_insert(Some(y));
    }
    let mut votes = vec![0usize; 2 * n];
    let mut hits = Vec::new();
    for y in 0..n {
        if let Some(&Some(j)) = positions.get(&crc32fast::hash(&new[row(y)]))
            && j != y
            && old[row(j)] == new[row(y)]
        {
            let index = n + j - y;
            votes[index] += 1;
            hits.push((index, y));
        }
    }
    let (index, &count) = votes.iter().enumerate().max_by_key(|(_, v)| *v)?;
    let delta = index as isize - n as isize;
    if count < 4 || count * 2 <= hits.len() || n - delta.unsigned_abs() < (n / 3).max(4) {
        return None;
    }
    let mut matched = hits.iter().filter_map(|&(d, y)| (d == index).then_some(y));
    let first = matched.next()?;
    let last = matched.next_back()?;
    if last - first < (n / 10).max(3) {
        return None;
    }
    let changed = (first..=last)
        .filter(|&y| old[row(y.checked_add_signed(delta).unwrap())] != new[row(y)])
        .count();
    if changed * 4 > last - first + 1 {
        return None;
    }
    Some(Movement { delta, first, last })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn vertical_resize_tracks_current_rows_after_reversing() {
        let crop = Crop {
            frame: (96, 120),
            left: 8,
            top: 15,
            width: 80,
            height: 90,
        };
        let frame = |start: u8| {
            (0..120u8)
                .flat_map(|y| (0..96u8).flat_map(move |x| [start + y, x, 31, 255]))
                .collect::<Vec<_>>()
        };
        for (starts, top, bottom, first, end) in [
            ([70, 90, 75], 15, 70, 65, 145),
            ([30, 10, 25], 45, 105, 70, 155),
            ([70, 90, 105], 15, 117, 65, 222),
            ([30, 20, 10], 3, 105, 13, 155),
        ] {
            let mut live = Live::new(crop, &frame(50)).unwrap();
            for start in starts {
                live.fold(96, 120, &frame(start)).unwrap();
                live.crop.top = top;
                live.crop.height = bottom - top;
            }
            let image = live.finish();
            assert_eq!(image.height, end - first);
            for (i, p) in image.rgba.as_chunks::<4>().0.iter().enumerate() {
                assert_eq!(
                    *p,
                    [first as u8 + (i / 80) as u8, 8 + (i % 80) as u8, 31, 255]
                );
            }
        }
    }

    #[test]
    fn damaged_footer_corners_never_stay_inside_the_image() {
        let c = Crop {
            frame: (96, 96),
            left: 0,
            top: 0,
            width: 96,
            height: 96,
        };
        // Las 8 filas de abajo pierden sus esquinas en cada fotograma.
        let frame = |start: u8| {
            (0..96u8)
                .flat_map(|y| {
                    (0..96u8).flat_map(move |x| {
                        let cut = y >= 88 && !(8..88).contains(&x);
                        [if cut { 0 } else { start + y }, x, 31, 255]
                    })
                })
                .collect::<Vec<_>>()
        };
        let mut live = Live::new(c, &frame(60)).unwrap().with_footer(8);
        for start in [63, 66, 90, 120, 100, 40, 20, 50, 90, 122] {
            live.fold(96, 96, &frame(start)).unwrap();
        }
        let result = live.finish();
        assert_eq!(result.height, 198);
        for (i, p) in result.rgba.as_chunks::<4>().0.iter().enumerate() {
            let (x, y) = (i % 96, i / 96);
            if y < 190 {
                assert_eq!(*p, [20 + y as u8, x as u8, 31, 255], "({x}, {y})");
            }
        }
    }

    #[test]
    fn both_directions_keep_each_row_once_across_a_reversal() {
        let c = Crop {
            frame: (96, 96),
            left: 8,
            top: 0,
            width: 80,
            height: 96,
        };
        let frame = |start: u8| {
            (0..96u8)
                .flat_map(|y| {
                    let row = if y < 6 {
                        0
                    } else if y >= 88 {
                        255
                    } else {
                        start + y
                    };
                    (0..96u8).flat_map(move |x| [row, x, 31, 255])
                })
                .collect::<Vec<_>>()
        };
        let mut live = Live::new(c, &frame(60)).unwrap();
        for start in [40, 20, 45, 65, 90, 120, 105, 78, 50, 24, 0, 30, 60] {
            live.fold(96, 96, &frame(start)).unwrap();
            assert_eq!(live.position(), i64::from(start) - 60);
        }
        let result = live.finish();
        assert_eq!((result.width, result.height), (80, 216));
        for (i, p) in result.rgba.as_chunks::<4>().0.iter().enumerate() {
            let y = i / 80;
            let source = if y < 6 {
                0
            } else if y >= 208 {
                255
            } else {
                y as u8
            };
            assert_eq!(*p, [source, (i % 80 + 8) as u8, 31, 255]);
        }
    }

    #[test]
    fn ignore_a_repainting_sidebar_in_both_directions() {
        let c = Crop {
            frame: (240, 100),
            left: 0,
            top: 0,
            width: 240,
            height: 100,
        };
        let frame = |start: u8| {
            (0..100u8)
                .flat_map(|y| {
                    (0..240u8).flat_map(move |x| {
                        if x < 95 {
                            [y, start, x, 255]
                        } else {
                            [start + y, x, 22, 255]
                        }
                    })
                })
                .collect::<Vec<_>>()
        };
        let mut live = Live::new(c, &frame(50)).unwrap();
        for start in [80, 110, 80, 40, 10] {
            live.fold(240, 100, &frame(start)).unwrap();
            assert_eq!(live.position(), i64::from(start) - 50);
        }
        let result = live.finish();
        assert_eq!(result.height, 200);
        for (y, row) in result.rgba.as_chunks::<{ 240 * 4 }>().0.iter().enumerate() {
            assert_eq!(row[120 * 4], 10 + y as u8);
        }
    }
    #[test]
    fn resize_after_scrolling_keeps_the_first_rows_and_only_one_footer() {
        let crop = Crop {
            frame: (100, 120),
            left: 20,
            top: 0,
            width: 40,
            height: 120,
        };
        let frame = |shift: u8| {
            (0..120u8)
                .flat_map(|y| {
                    let row = if (10..110).contains(&y) { y + shift } else { y };
                    (0..100u8).flat_map(move |x| [row, x, 0, 255])
                })
                .collect::<Vec<_>>()
        };
        let mut live = Live::new(crop, &frame(0)).unwrap();
        for step in 1..=6 {
            live.fold(100, 120, &frame(step * 20)).unwrap();
        }
        live.crop.left = 5;
        live.crop.width = 90;
        live.fold(100, 120, &frame(120)).unwrap();
        live.crop.left = 12;
        live.crop.width = 67;
        live.fold(100, 120, &frame(140)).unwrap();
        let image = live.finish();
        assert_eq!((image.width, image.height), (67, 260));
        for (i, p) in image.rgba.as_chunks::<4>().0.iter().enumerate() {
            let y = i / 67;
            let source = if y >= 250 { y - 140 } else { y };
            assert_eq!(*p, [source as u8, (12 + i % 67) as u8, 0, 255]);
        }
    }

    #[test]
    fn unrelated_motion_does_not_extend_or_erase_history() {
        let crop = Crop {
            frame: (50, 60),
            left: 0,
            top: 0,
            width: 50,
            height: 60,
        };
        let mut live = Live::new(crop, &[255; 12000]).unwrap();
        live.fold(50, 60, &[0; 12000]).unwrap();
        assert!(live.unmatched);
        assert!(live.fold(49, 60, &[0; 12000]).is_err());
        assert_eq!(live.finish().rgba, [255; 12000]);
    }
    #[test]
    #[ignore = "requiere fotogramas de tests/scroll_chrome.mjs"]
    fn chrome_resize() {
        let path = std::path::PathBuf::from(std::env::var_os("CAP_CHROME").unwrap());
        let load = |name: &str| {
            image::load_from_memory(&std::fs::read(path.join(name)).unwrap())
                .unwrap()
                .into_rgba8()
        };
        let crop = Crop {
            frame: (960, 720),
            left: 20,
            top: 0,
            width: 480,
            height: 720,
        };
        let mut live = Live::new(crop, &load("0.png")).unwrap();
        for i in 1..=12 {
            if i == 6 {
                live.crop.width = 880;
            }
            let mut shot = load(&format!("{i}.png"));
            // Simular el marco lateral que puede entrar en el monitor compartido.
            for y in 0..720 {
                for x in 501..504 {
                    if i < 6 {
                        shot.put_pixel(x, y, image::Rgba([255, 104, 104, 255]));
                    }
                }
            }
            live.fold(960, 720, &shot).unwrap();
            assert_eq!(live.height(), 720 + 40 * i, "paso {i}");
        }
        live.crop.height = 500;
        let result = live.finish();
        let expected = image::imageops::crop_imm(&load("expected.png"), 20, 0, 880, 980).to_image();
        assert_eq!((result.width, result.height), expected.dimensions());
        assert_eq!(
            result
                .rgba
                .iter()
                .zip(expected.as_raw())
                .filter(|(a, b)| a != b)
                .count(),
            0
        );
    }
}
