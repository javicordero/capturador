//! El ancho definitivo se conoce al soltar. Guardar solo la franja vertical
//! seleccionada, con todas sus columnas, y recortar en memoria al terminar.
use super::*;
use crate::platform::capture::stitching::DEFAULT_MAX_STITCH_BYTES;

pub(super) struct Live {
    pub crop: Crop,
    rows: Vec<u8>,
    last: Vec<u8>,
    previous: Crop,
    pub unmatched: bool,
}

impl Live {
    pub fn new(crop: Crop, bytes: &[u8]) -> Result<Self> {
        let mut this = Self {
            crop,
            rows: Vec::new(),
            last: Vec::new(),
            previous: crop,
            unmatched: false,
        };
        let strip = this.strip(crop.frame.0, crop.frame.1, bytes)?;
        ensure!(strip.len() <= DEFAULT_MAX_STITCH_BYTES, "Scroll: 256 MiB");
        this.rows.extend_from_slice(strip);
        this.last.extend_from_slice(strip);
        Ok(this)
    }

    fn strip<'a>(&self, w: i32, h: i32, bytes: &'a [u8]) -> Result<&'a [u8]> {
        let c = self.crop;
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
        let c = self.crop;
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
        let Some((dy, seam)) = movement(&self.last, strip, stride, track) else {
            self.unmatched = true;
            return Ok(());
        };
        self.unmatched = false;

        ensure!(
            self.rows.len() + dy * stride <= DEFAULT_MAX_STITCH_BYTES,
            "Scroll: 256 MiB"
        );
        // Cortar dentro del solape evita repetir barras, pies y cabeceras.
        let offset = self.rows.len() - n * stride;
        // Recuperar columnas que antes tapaban los bordes laterales con
        // píxeles de la misma fila de la página en el nuevo fotograma.
        if c.left < prev.left || c.left + c.width > prev.left + prev.width {
            for y in 0..n - dy {
                let src = y * stride;
                let dst = offset + (y + dy) * stride;
                // La cabecera fija ya no coincide con las filas que pasaron
                // por debajo de ella. No copiarla en medio de la página.
                let a = track.left as usize * 4;
                let b = a + track.width as usize * 4;
                if self.rows[dst + a..dst + b] != strip[src + a..src + b] {
                    continue;
                }
                for (a, b) in [
                    (c.left, prev.left.min(c.left + c.width)),
                    ((prev.left + prev.width).max(c.left), c.left + c.width),
                ] {
                    if a < b {
                        let range = a as usize * 4..b as usize * 4;
                        self.rows[dst + range.start..dst + range.end]
                            .copy_from_slice(&strip[src + range.start..src + range.end]);
                    }
                }
            }
        }
        if dy == 0 && c.left == prev.left && c.width == prev.width {
            return Ok(());
        }
        self.previous = c;
        self.last.copy_from_slice(strip);
        if dy == 0 {
            return Ok(());
        }
        self.rows.truncate(offset + (seam + dy) * stride);
        self.rows.extend_from_slice(&strip[seam * stride..]);
        Ok(())
    }

    pub fn finish(mut self) -> Region {
        let c = self.crop;
        let height = self.height();
        let stride = c.frame.0 as usize * 4;
        let width = c.width as usize * 4;
        for y in 0..height {
            let from = y * stride + c.left as usize * 4;
            self.rows.copy_within(from..from + width, y * width);
        }
        self.rows.truncate(height * width);
        self.rows.shrink_to_fit();
        for p in self.rows.as_chunks_mut::<4>().0 {
            p[3] = 255;
        }
        Region {
            width: c.width as u32,
            height: height as u32,
            rgba: self.rows,
        }
    }
}

// Votar por distancia entre filas únicas. Las filas quietas (panel del
// escritorio, herramientas) no votan por un movimiento. Confirmar con los
// píxeles de varias filas a ambos lados de la costura.
fn movement(old: &[u8], new: &[u8], stride: usize, crop: Crop) -> Option<(usize, usize)> {
    let n = old.len() / stride;
    let margin = (crop.width as usize / 8).min(32);
    let x = (crop.left as usize + margin) * 4;
    let end = (crop.left as usize + crop.width as usize - margin) * 4;
    let row = |y: usize| y * stride + x..y * stride + end;
    if (0..n).all(|y| old[row(y)] == new[row(y)]) {
        return Some((0, 0));
    }
    let mut positions = std::collections::HashMap::with_capacity(n);
    for y in 0..n {
        positions
            .entry(crc32fast::hash(&old[row(y)]))
            .and_modify(|v| *v = None)
            .or_insert(Some(y));
    }
    let mut votes = vec![0usize; n];
    let mut hits = Vec::new();
    for y in 0..n {
        if let Some(&Some(j)) = positions.get(&crc32fast::hash(&new[row(y)]))
            && j > y
            && old[row(j)] == new[row(y)]
        {
            votes[j - y] += 1;
            hits.push((j - y, y));
        }
    }
    let (dy, &count) = votes.iter().enumerate().max_by_key(|(_, v)| *v)?;
    if count < 4 || count * 2 <= hits.len() || n - dy < (n / 3).max(4) {
        return None;
    }
    let mut matched = hits.iter().filter_map(|&(d, y)| (d == dy).then_some(y));
    let first = matched.next()?;
    let last = matched.next_back()?;
    if last - first < (n / 10).max(3) {
        return None;
    }
    let changed = (first..=last)
        .filter(|&y| old[row(y + dy)] != new[row(y)])
        .count();
    if changed * 10 > last - first + 1 {
        return None;
    }
    Some((dy, last))
}

#[cfg(test)]
mod tests {
    use super::*;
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
        let result = live.finish();
        let expected =
            image::imageops::crop_imm(&load("expected.png"), 20, 0, 880, 1200).to_image();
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
