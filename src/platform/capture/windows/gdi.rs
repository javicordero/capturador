//! Objetos GDI propietarios y prestados de la captura.
//!
//! Un recurso, un `Drop`, un módulo: cada guard posee exactamente un handle y lo
//! libera aquí. Los newtypes prestados no tienen `Drop` y nunca liberan nada.

use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDCW, CreateDIBSection,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, HBITMAP, HDC, HGDIOBJ, RGBQUAD, SelectObject,
};

use super::super::{os_error, wide};

/// A borrowed `HDC` owned by someone else. No `Drop`: it never releases it.
pub(crate) struct BorrowedHdc(HDC);

impl BorrowedHdc {
    pub(crate) fn new(dc: HDC) -> Self {
        Self(dc)
    }

    pub(crate) fn raw(&self) -> HDC {
        self.0
    }
}

/// A borrowed `HGDIOBJ` owned by someone else. No `Drop`: it never deletes it.
pub(crate) struct BorrowedGdiObj(HGDIOBJ);

impl BorrowedGdiObj {
    pub(crate) fn new(object: HGDIOBJ) -> Self {
        Self(object)
    }

    pub(crate) fn raw(&self) -> HGDIOBJ {
        self.0
    }
}

pub(crate) fn bitmap_info(width: i32, height_signed: i32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: height_signed, // negative = top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        },
        bmiColors: [RGBQUAD {
            rgbBlue: 0,
            rgbGreen: 0,
            rgbRed: 0,
            rgbReserved: 0,
        }; 1],
    }
}

pub(crate) const GDI_ERROR_SENTINEL: isize = -1;

pub(crate) fn gdi_obj_ok(o: HGDIOBJ) -> bool {
    !o.is_null() && o as isize != GDI_ERROR_SENTINEL
}

// ---------------------------------------------------------------------------
// RAII GDI guards
// ---------------------------------------------------------------------------

/// Screen DC created with `CreateDCW("DISPLAY", ...)`; `DeleteDC` on drop.
pub(crate) struct ScreenDC {
    dc: HDC,
}

impl ScreenDC {
    pub(crate) fn new() -> Result<Self, String> {
        let driver = wide("DISPLAY");
        // SAFETY: `driver` is a NUL-terminated UTF-16 string alive for the call;
        // device/port/pdm are NULL per docs for the whole-display DC.
        let dc = unsafe { CreateDCW(driver.as_ptr(), null(), null(), null()) };
        if dc.is_null() {
            return Err(os_error("CreateDCW(DISPLAY) failed"));
        }
        Ok(Self { dc })
    }
}

impl ScreenDC {
    pub(crate) fn dc(&self) -> HDC {
        self.dc
    }
}

impl Drop for ScreenDC {
    fn drop(&mut self) {
        if !self.dc.is_null() {
            // SAFETY: `dc` came from `CreateDCW`, not shared; `DeleteDC` is safe.
            unsafe { DeleteDC(self.dc) };
        }
    }
}

/// 32-bpp top-down DIB section + memory DC, original object restored on drop.
pub(crate) struct Dib {
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bits: *mut c_void,
    width: u32,
    height: u32,
}

impl Dib {
    /// Blank `width × height` top-down BGRX DIB section + compatible DC.
    pub(crate) fn new_blank(ref_dc: HDC, width: u32, height: u32) -> Result<Self, String> {
        if width == 0 || height == 0 {
            return Err("DIB: zero extent".to_string());
        }
        let width_i32 = i32::try_from(width).map_err(|_| "DIB: width > i32::MAX".to_string())?;
        let height_i32 = i32::try_from(height).map_err(|_| "DIB: height > i32::MAX".to_string())?;
        let needed = (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(4))
            .ok_or_else(|| "DIB: size overflows usize".to_string())?;

        // SAFETY: `CreateCompatibleDC(NULL)`/`(ref_dc)` yields a memory DC; we
        // check for NULL. `CreateDIBSection` receives a valid BITMAPINFO, a
        // valid `*mut *mut c_void`, NULL section handle, offset 0; on success
        // `bits` points to `needed` writable bytes owned by the DIB.
        unsafe {
            let dc = CreateCompatibleDC(ref_dc);
            if dc.is_null() {
                return Err(os_error("CreateCompatibleDC failed"));
            }
            let mut result = Self {
                dc,
                bmp: null_mut(),
                old: null_mut(),
                bits: null_mut(),
                width,
                height,
            };
            let _ = needed;

            let bmi = bitmap_info(width_i32, -height_i32);
            let mut bits: *mut c_void = null_mut();
            let bmp = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bmp.is_null() {
                return Err(os_error("CreateDIBSection failed (no bitmap)"));
            } // `result` Drop will DeleteDC.
            result.bmp = bmp; // `result` Drop will DeleteObject on error.
            if bits.is_null() {
                return Err(os_error("CreateDIBSection failed (no bits)"));
            }
            result.bits = bits;

            let old = SelectObject(dc, bmp);
            if !gdi_obj_ok(old) {
                // `result` Drop will restore nothing; delete bmp; DeleteDC.
                return Err(os_error("SelectObject(DIB) failed"));
            }
            result.old = old;
            Ok(result)
        }
    }
}

impl Dib {
    pub(crate) fn dc(&self) -> HDC {
        self.dc
    }

    pub(crate) fn bits(&self) -> *mut c_void {
        self.bits
    }

    pub(crate) fn width(&self) -> u32 {
        self.width
    }

    pub(crate) fn height(&self) -> u32 {
        self.height
    }
}

impl Drop for Dib {
    fn drop(&mut self) {
        // SAFETY: all handles originated from successful GDI creation in
        // `new_blank`; restoring `old`, deleting `bmp`, deleting `dc`; order
        // matters. Failed partial construction leaves nulls; every call skipped.
        unsafe {
            if !self.dc.is_null() {
                if !self.old.is_null() {
                    SelectObject(self.dc, self.old);
                }
                if !self.bmp.is_null() {
                    DeleteObject(self.bmp);
                }
                DeleteDC(self.dc);
            } else if !self.bmp.is_null() {
                DeleteObject(self.bmp);
            }
        }
    }
}

/// Area slack kept before the paint buffer shrinks: the bitmap is reused while
/// it retains at most this many times the requested region, so a drag that
/// grows gradually does not reallocate on every `WM_PAINT`.
const PAINT_SHRINK_SLACK: usize = 4;

/// Growth factor per dimension when (re)allocating. A 2×2 region reserves 4×
/// the area, exactly the shrink slack, so a stable or slowly growing dirty
/// region keeps reusing the same bitmap.
const PAINT_GROW_FACTOR: i32 = 2;

/// What [`PaintBuffer::ensure`] should do with the current bitmap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PaintBufferPlan {
    /// The current bitmap covers the region and stays within budget.
    Reuse,
    /// (Re)create a bitmap of exactly this size.
    Allocate { width: i32, height: i32 },
    /// The region cannot be buffered within the budget: paint directly.
    TooLarge,
}

/// Pure sizing policy of [`PaintBuffer`].
///
/// `current` is the live bitmap size (`None` when empty) and `max_bytes` the
/// aggregate budget left for this buffer (see `overlay_paint_budget`). The
/// buffer never exceeds `max_bytes` (`TooLarge` degrades to direct painting,
/// which produces the same pixels), grows with [`PAINT_GROW_FACTOR`] slack when
/// the budget allows, and is reused while it covers the request and retains at
/// most [`PAINT_SHRINK_SLACK`] times the requested bytes.
pub(crate) fn plan_paint_buffer(
    current: Option<(i32, i32)>,
    width: i32,
    height: i32,
    max_bytes: usize,
) -> PaintBufferPlan {
    if width <= 0 || height <= 0 {
        return PaintBufferPlan::TooLarge;
    }
    let Some(needed) = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
    else {
        return PaintBufferPlan::TooLarge;
    };
    if needed > max_bytes {
        return PaintBufferPlan::TooLarge;
    }
    if let Some((current_w, current_h)) = current {
        let current_bytes = (current_w as usize)
            .checked_mul(current_h as usize)
            .and_then(|n| n.checked_mul(4));
        let covers = current_w >= width && current_h >= height;
        let within_budget = current_bytes
            .is_some_and(|b| b <= max_bytes && b <= needed.saturating_mul(PAINT_SHRINK_SLACK));
        if covers && within_budget {
            return PaintBufferPlan::Reuse;
        }
    }
    let grown_w = width.saturating_mul(PAINT_GROW_FACTOR);
    let grown_h = height.saturating_mul(PAINT_GROW_FACTOR);
    let grown_bytes = (grown_w as usize)
        .checked_mul(grown_h as usize)
        .and_then(|n| n.checked_mul(4));
    if grown_bytes.is_some_and(|b| b <= max_bytes) {
        return PaintBufferPlan::Allocate {
            width: grown_w,
            height: grown_h,
        };
    }
    PaintBufferPlan::Allocate { width, height }
}

/// Offscreen paint target reused across `WM_PAINT`s.
///
/// A paint composes the whole dirty region here and blits it to the window in
/// one operation. Painting straight to the window DC lets DWM compose
/// intermediate GDI steps (dimmed frame without the selection, border without
/// the label), which is the flicker seen while the mouse moves. The buffer is
/// sized to the dirty region with slack (see [`plan_paint_buffer`]), shrinks
/// when the region gets much smaller, is capped by the aggregate budget, and
/// can be released between phases (`release`) instead of retaining a full frame
/// for the whole modal loop.
pub(crate) struct PaintBuffer {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    width: i32,
    height: i32,
}

impl PaintBuffer {
    pub(crate) fn empty() -> Self {
        Self {
            dc: null_mut(),
            bitmap: null_mut(),
            previous: null_mut(),
            width: 0,
            height: 0,
        }
    }

    /// Returns a DC with a bitmap covering `width × height` within
    /// `max_bytes`, growing with slack and shrinking when the region is much
    /// smaller than the retained bitmap. `None` means "fall back to direct
    /// painting" (region over budget or GDI failure); pixels are identical.
    pub(crate) unsafe fn ensure(
        &mut self,
        width: i32,
        height: i32,
        max_bytes: usize,
    ) -> Option<HDC> {
        let current = if self.bitmap.is_null() {
            None
        } else {
            Some((self.width, self.height))
        };
        let (width, height) = match plan_paint_buffer(current, width, height, max_bytes) {
            PaintBufferPlan::Reuse => return Some(self.dc),
            PaintBufferPlan::TooLarge => return None,
            PaintBufferPlan::Allocate { width, height } => (width, height),
        };
        // SAFETY: `dc` is either null or our own memory DC; no aliasing.
        unsafe {
            if self.dc.is_null() {
                let dc = CreateCompatibleDC(null_mut());
                if dc.is_null() {
                    return None;
                }
                self.dc = dc;
            }

            let info = bitmap_info(width, -height); // negative = top-down
            let mut bits: *mut c_void = null_mut();
            let bitmap = CreateDIBSection(self.dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bitmap.is_null() {
                return None;
            }
            if !self.previous.is_null() {
                SelectObject(self.dc, self.previous);
                self.previous = null_mut();
            }
            if !self.bitmap.is_null() {
                DeleteObject(self.bitmap);
            }
            self.bitmap = bitmap;
            self.width = width;
            self.height = height;
            let previous = SelectObject(self.dc, bitmap);
            if !gdi_obj_ok(previous) {
                DeleteObject(bitmap);
                self.bitmap = null_mut();
                self.width = 0;
                self.height = 0;
                return None;
            }
            self.previous = previous;
            Some(self.dc)
        }
    }

    /// Frees the bitmap bytes while keeping the memory DC for later reuse.
    ///
    /// The overlay calls this once the first full-frame paints are done: the
    /// modal loop only repaints small dirty regions, so retaining a full frame
    /// for the whole selection would be pure waste.
    pub(crate) fn release(&mut self) {
        // SAFETY: handles came from `ensure`; restore the original object
        // before deleting ours; nulls are skipped.
        unsafe {
            if !self.dc.is_null() && !self.previous.is_null() {
                SelectObject(self.dc, self.previous);
            }
            if !self.bitmap.is_null() {
                DeleteObject(self.bitmap);
            }
        }
        self.previous = null_mut();
        self.bitmap = null_mut();
        self.width = 0;
        self.height = 0;
    }

    #[cfg(test)]
    pub(crate) fn size(&self) -> (i32, i32) {
        (self.width, self.height)
    }
}

impl Drop for PaintBuffer {
    fn drop(&mut self) {
        self.release();
        // SAFETY: `dc` came from `CreateCompatibleDC` in `ensure`; after
        // `release` no bitmap of ours is selected; null is skipped.
        unsafe {
            if !self.dc.is_null() {
                DeleteDC(self.dc);
            }
        }
    }
}

/// Owned GDI object (brush / font / pen); `DeleteObject` on drop.
pub(crate) struct GdiObject(HGDIOBJ);

impl GdiObject {
    pub(crate) fn new(object: HGDIOBJ) -> Self {
        Self(object)
    }

    pub(crate) fn raw(&self) -> HGDIOBJ {
        self.0
    }
}

impl Drop for GdiObject {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` came from `CreateSolidBrush` / `CreateFontW`;
            // nothing else owns it; `DeleteObject` on a valid object.
            unsafe { DeleteObject(self.0) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::needs_drop;
    use windows_sys::Win32::Graphics::Gdi::CreateSolidBrush;
    use windows_sys::Win32::System::Threading::{
        GR_GDIOBJECTS, GetCurrentProcess, GetGuiResources,
    };

    fn gdi_objects() -> u32 {
        // SAFETY: `GetCurrentProcess` returns a pseudo-handle that must not be
        // closed; `GetGuiResources` only reads a counter.
        unsafe { GetGuiResources(GetCurrentProcess(), GR_GDIOBJECTS) }
    }

    #[test]
    fn only_owners_need_drop() {
        assert!(!needs_drop::<BorrowedHdc>());
        assert!(!needs_drop::<BorrowedGdiObj>());
        assert!(needs_drop::<ScreenDC>());
        assert!(needs_drop::<Dib>());
        assert!(needs_drop::<PaintBuffer>());
        assert!(needs_drop::<GdiObject>());
    }

    #[test]
    fn gdi_obj_ok_rejects_both_sentinels() {
        assert!(!gdi_obj_ok(std::ptr::null_mut()));
        assert!(!gdi_obj_ok(GDI_ERROR_SENTINEL as HGDIOBJ));
        assert!(gdi_obj_ok(1 as HGDIOBJ));
    }

    #[test]
    fn gdi_owners_do_not_leak_handles() {
        // GDI object counts are process-wide: other tests running in parallel
        // would make a zero-tolerance check flaky. Re-run this one test in an
        // isolated child process (single test, one thread) and measure there.
        if std::env::var_os("CAPTURADOR_GDI_LEAK_CHILD").is_some() {
            measure_gdi_owners();
            return;
        }
        let exe = std::env::current_exe().expect("test executable");
        let output = std::process::Command::new(exe)
            .args([
                "--exact",
                "platform::capture::windows::gdi::tests::gdi_owners_do_not_leak_handles",
                "--test-threads=1",
            ])
            .env("CAPTURADOR_GDI_LEAK_CHILD", "1")
            .output()
            .expect("spawn isolated GDI probe");
        assert!(
            output.status.success(),
            "isolated GDI probe failed:\n{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[test]
    fn paint_buffer_plan_grows_with_slack_shrinks_and_respects_budget() {
        use PaintBufferPlan::{Allocate, Reuse, TooLarge};
        let big = usize::MAX;
        // Empty: allocate with 2x slack per dimension (4x area).
        assert_eq!(
            plan_paint_buffer(None, 100, 50, big),
            Allocate {
                width: 200,
                height: 100
            }
        );
        // Covers and retains exactly 4x the request: reuse (slack boundary).
        assert_eq!(plan_paint_buffer(Some((200, 100)), 100, 50, big), Reuse);
        // Much smaller request: shrink instead of retaining the old bitmap.
        assert_eq!(
            plan_paint_buffer(Some((200, 100)), 50, 25, big),
            Allocate {
                width: 100,
                height: 50
            }
        );
        // Does not cover: grow.
        assert_eq!(
            plan_paint_buffer(Some((200, 100)), 300, 10, big),
            Allocate {
                width: 600,
                height: 20
            }
        );
        // A covering bitmap over the aggregate budget is never reused.
        assert_eq!(
            plan_paint_buffer(Some((200, 100)), 100, 50, 60_000),
            Allocate {
                width: 100,
                height: 50
            }
        );
        // Region over budget: direct painting.
        assert_eq!(plan_paint_buffer(None, 100, 151, 60_000), TooLarge);
        // Invalid or absurd extents never allocate with a real budget.
        assert_eq!(plan_paint_buffer(None, 0, 10, big), TooLarge);
        assert_eq!(plan_paint_buffer(None, -1, 10, big), TooLarge);
        let real = 128 * 1024 * 1024;
        assert_eq!(plan_paint_buffer(None, i32::MAX, i32::MAX, real), TooLarge);
        assert_eq!(plan_paint_buffer(None, 100_000, 100_000, real), TooLarge);
    }

    #[test]
    fn paint_buffer_release_and_shrink_keep_gdi_handles_balanced() {
        let mut buffer = PaintBuffer::empty();
        // SAFETY: fresh buffer with no aliases; positive extents; no budget.
        assert!(unsafe { buffer.ensure(8, 8, usize::MAX) }.is_some());
        assert_eq!(buffer.size(), (16, 16)); // 2x slack per dimension
        // SAFETY: same buffer; a much smaller region must shrink the bitmap.
        assert!(unsafe { buffer.ensure(2, 2, usize::MAX) }.is_some());
        assert_eq!(buffer.size(), (4, 4));
        // Covers and within 4x: reused, size unchanged.
        // SAFETY: same buffer; 3x3 fits in the 4x4 bitmap.
        assert!(unsafe { buffer.ensure(3, 3, usize::MAX) }.is_some());
        assert_eq!(buffer.size(), (4, 4));
        // Over budget: direct painting, existing bitmap untouched.
        // SAFETY: same buffer; 100x100 does not fit in the tiny budget.
        assert!(unsafe { buffer.ensure(100, 100, 1_000) }.is_none());
        assert_eq!(buffer.size(), (4, 4));
        buffer.release();
        assert_eq!(buffer.size(), (0, 0));
        // The retained memory DC is reusable after release.
        // SAFETY: same buffer; positive extents; no budget.
        assert!(unsafe { buffer.ensure(5, 5, usize::MAX) }.is_some());
        assert_eq!(buffer.size(), (10, 10));
    }

    fn measure_gdi_owners() {
        // Warm-up: the first GDI use of the process may create one-time
        // bookkeeping objects. Measure the delta after that.
        {
            let dib = Dib::new_blank(std::ptr::null_mut(), 4, 3).expect("DIB");
            // SAFETY: `CreateSolidBrush` returns an owned GDI object or NULL,
            // which `GdiObject::drop` skips.
            let brush = GdiObject::new(unsafe { CreateSolidBrush(0) });
            let mut buffer = PaintBuffer::empty();
            // SAFETY: fresh buffer with no aliases; positive extents.
            assert!(unsafe { buffer.ensure(8, 8, usize::MAX) }.is_some());
            drop((dib, brush, buffer));
        }
        let baseline = gdi_objects();
        for _ in 0..64 {
            let dib = Dib::new_blank(std::ptr::null_mut(), 4, 3).expect("DIB");
            // SAFETY: same as the warm-up brush.
            let brush = GdiObject::new(unsafe { CreateSolidBrush(0) });
            drop(dib);
            drop(brush);
            let mut buffer = PaintBuffer::empty();
            // SAFETY: fresh buffer with no aliases; positive extents.
            assert!(unsafe { buffer.ensure(8, 8, usize::MAX) }.is_some());
            drop(buffer);
        }
        let after = gdi_objects();
        assert_eq!(
            after, baseline,
            "GDI objects {after} != baseline {baseline}: leak"
        );
    }
}
