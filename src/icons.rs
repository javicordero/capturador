//! The chrome's monochrome icon set: a Lucide/Feather-flavoured catalog for the 16-22 px
//! controls of every Capturador window.
//!
//! Each entry is a [`rune::Icon`]: a small SVG fragment drawn on a square 24-unit grid
//! (`view: 24.0`), stroked at 1.75-2.0 units with round caps and joins, and sized at draw
//! time (`rune::icon(&icons::SAVE, 16.0)`). Coordinates stay inside the 24-unit box with
//! roughly a one-unit margin so the round caps of a full-bleed path are never cut off.
//!
//! # Colour: the element sets it, the body never does
//!
//! Icon bodies name no colour. They paint `currentColor`, the same placeholder `rune-kit`'s
//! glyph catalog (`crates/rune-kit/src/tokens/glyphs.rs`) uses. Rune's icon renderer is not a
//! CSS engine: it only checks whether `stroke`/`fill` is `none`, builds one greyscale coverage
//! mask, and the **element** tints that mask. So the colour comes from the caller:
//!
//! ```ignore
//! rune::icon(&icons::SETTINGS, 16.0).color(theme.text)
//! ```
//!
//! `.color(...)` is what finally sets the pixels; one cached mask serves the dark theme, the
//! light theme and every accent without re-rasterizing.
//!
//! # How Rune rasterizes these icons
//!
//! `rune::icon` builds a square `El` carrying `(icon, Color::WHITE)`. When the text system
//! first draws it, `rune-text`'s icon renderer (`crates/rune-text/src/icon.rs`,
//! [`icon_coverage`](rune::text::icon_coverage)) fits the 24-unit viewBox into the requested
//! device-pixel canvas, walks the supported SVG subset (`path`, `rect`, `circle`, `ellipse`,
//! `line`, `polyline`, `polygon`; `<g>` with inherited paint attributes, `transform` and
//! `opacity`; no CSS, `<style>` or external references), strokes with Skia-compatible steps
//! and accumulates one greyscale coverage mask. `Atlas::put_bordered` then packs that mask
//! into a glyph-atlas page (up to 2048 px a side) under an `IconKey` of icon address, canvas
//! size and quantized stroke scale, and later frames of any colour reuse it. Nothing is read
//! from disk or the network: the SVG text lives in the binary and is parsed on first use.
//!
//! Because the mask is rasterized at the forced pixel size, keep `body` inside the viewBox
//! and keep details at least ~1.5 units apart, or they merge at 16 px. Every body here was
//! checked against the real rasterizer at 16, 20 and 22 px (non-empty ink, at least 4x4 px
//! of coverage), and the tests below pin the naming, view, colour and stroke conventions.
//!
//! # Adding an icon
//!
//! Declare a `pub static` here with a unique `cap-` name and `view: 24.0`, add it to
//! [`CATALOG`], bump [`COUNT`], and keep the stroke at 1.75-2.0 with
//! `stroke-linecap="round" stroke-linejoin="round"`. Fill only dots or indicator shapes and
//! always with `fill="currentColor"`; never a literal colour.

#![cfg_attr(
    not(test),
    expect(dead_code, reason = "catálogo de iconos; no todos se usan")
)]
// A catalog: a window draws the entries it needs, and `cargo check` would otherwise flag the rest.

use rune::Icon;

/// Number of icons in [`CATALOG`]; keep in sync when adding one.
#[cfg(test)]
pub const COUNT: usize = 32;

// --- Capture sources -------------------------------------------------------------------

/// A camera: capture a region of the screen.
pub static CAMERA: Icon = Icon {
    name: "cap-camera",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><path d="M14.5 4.5h-5L7.5 8H4a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2v-8a2 2 0 0 0-2-2h-3.5z"/><circle cx="12" cy="14" r="3.25"/></g>"#,
};

/// An application window: capture one window.
pub static WINDOW: Icon = Icon {
    name: "cap-window",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="4.5" width="18" height="15" rx="2"/><path d="M3 9.25h18"/><path d="M6.5 7h1.5M10 7h1.5"/></g>"#,
};

/// A single monitor: capture one monitor.
pub static MONITOR: Icon = Icon {
    name: "cap-monitor",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><rect x="2.5" y="3.5" width="19" height="13" rx="2"/><path d="M8.5 20.5h7M12 16.5v4"/></g>"#,
};

/// A monitor with a check mark: the principal display.
pub static DISPLAY: Icon = Icon {
    name: "cap-display",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><rect x="2.5" y="3.5" width="19" height="13" rx="2"/><path d="M8.5 20.5h7M12 16.5v4"/><path d="m9.5 10.25 1.9 1.9 3.6-3.6"/></g>"#,
};

/// A monitor on a desk line: capture the whole desktop.
pub static DESKTOP: Icon = Icon {
    name: "cap-desktop",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><rect x="2.5" y="3.5" width="19" height="11.5" rx="2"/><path d="M9 15v3.5M15 15v3.5M2.5 21h19"/></g>"#,
};

/// Four panes: a grid layout.
pub static GRID: Icon = Icon {
    name: "cap-grid",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="7" height="7" rx="1.5"/><rect x="14" y="3" width="7" height="7" rx="1.5"/><rect x="3" y="14" width="7" height="7" rx="1.5"/><rect x="14" y="14" width="7" height="7" rx="1.5"/></g>"#,
};

// --- Document and capture actions ------------------------------------------------------

/// Two offset sheets: copy to the clipboard.
pub static COPY: Icon = Icon {
    name: "cap-copy",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><rect x="9" y="9" width="12" height="12" rx="2"/><path d="M5.5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1.5"/></g>"#,
};

/// Two offset sheets with a prompt chevron: copy the capture's file path.
pub static COPY_PATH: Icon = Icon {
    name: "cap-copy-path",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><rect x="9" y="9" width="12" height="12" rx="2"/><path d="M5.5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1.5"/><path d="m12 12.5 3 3-3 3"/></g>"#,
};

/// An arrow leaving a square: open the capture in its default application.
pub static OPEN: Icon = Icon {
    name: "cap-open",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><path d="M15 3h6v6"/><path d="M10 14 21 3"/><path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"/></g>"#,
};

/// A floppy disk: save the document.
pub static SAVE: Icon = Icon {
    name: "cap-save",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><path d="M19 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11l5 5v11a2 2 0 0 1-2 2z"/><path d="M17 21v-8H7v8"/><path d="M7 3v5h8"/></g>"#,
};

/// A clock turning back: the capture history.
pub static HISTORY: Icon = Icon {
    name: "cap-history",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><path d="M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"/><path d="M3 3v5h5"/><path d="M12 7v5l4 2"/></g>"#,
};

/// A pencil: annotate the capture.
pub static EDIT: Icon = Icon {
    name: "cap-edit",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><path d="M17 3a2.828 2.828 0 1 1 4 4L7.5 20.5 2 22l1.5-5.5L17 3z"/></g>"#,
};

/// A pushpin: pin the capture on top.
pub static PIN: Icon = Icon {
    name: "cap-pin",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><path d="M12 17v5"/><path d="M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z"/></g>"#,
};

/// Stacked sheets: combine captures.
pub static COMBINE: Icon = Icon {
    name: "cap-combine",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><path d="m12.83 2.18a2 2 0 0 0-1.66 0L2.6 6.08a1 1 0 0 0 0 1.83l8.58 3.91a2 2 0 0 0 1.66 0l8.58-3.9a1 1 0 0 0 0-1.83Z"/><path d="m22 17.65-9.17 4.16a2 2 0 0 1-1.66 0L2 17.65"/><path d="m22 12.65-9.17 4.16a2 2 0 0 1-1.66 0L2 12.65"/></g>"#,
};

/// A waste bin: discard the capture.
pub static TRASH: Icon = Icon {
    name: "cap-trash",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><path d="M3 6h18"/><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6"/><path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/><path d="M10 11v6M14 11v6"/></g>"#,
};

/// A filled square: stop the current capture or recording.
pub static STOP: Icon = Icon {
    name: "cap-stop",
    view: 24.0,
    body: r#"<rect x="6" y="6" width="12" height="12" rx="2.5" fill="currentColor"/>"#,
};

// --- Chrome and navigation -------------------------------------------------------------

/// A gear: open the settings window.
pub static SETTINGS: Icon = Icon {
    name: "cap-settings",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><path d="M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z"/><circle cx="12" cy="12" r="3"/></g>"#,
};

/// An X: dismiss a window or panel.
pub static CLOSE: Icon = Icon {
    name: "cap-close",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M18 6 6 18"/><path d="m6 6 12 12"/></g>"#,
};

/// A crossed-out eye: hide the panel or overlay.
pub static HIDE: Icon = Icon {
    name: "cap-hide",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><path d="M10.733 5.076a10.744 10.744 0 0 1 11.205 6.575 1 1 0 0 1 0 .696 10.747 10.747 0 0 1-1.444 2.49"/><path d="M14.084 14.158a3 3 0 0 1-4.242-4.242"/><path d="M17.479 17.499a10.75 10.75 0 0 1-15.417-5.151 1 1 0 0 1 0-.696 10.75 10.75 0 0 1 4.446-5.143"/><path d="m2 2 20 20"/></g>"#,
};

/// A downward chevron: expand a disclosure.
pub static CHEVRON_DOWN: Icon = Icon {
    name: "cap-chevron-down",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m6 9 6 6 6-6"/></g>"#,
};

/// A rightward chevron: open a submenu or a collapsed section.
pub static CHEVRON_RIGHT: Icon = Icon {
    name: "cap-chevron-right",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m9 6 6 6-6 6"/></g>"#,
};

/// A closed folder: choose an output folder.
pub static FOLDER: Icon = Icon {
    name: "cap-folder",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/></g>"#,
};

// --- Feedback and generic controls -----------------------------------------------------

/// A check mark: confirm or success.
pub static CHECK: Icon = Icon {
    name: "cap-check",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M20 6 9 17l-5-5"/></g>"#,
};

/// A plus sign: add something.
pub static PLUS: Icon = Icon {
    name: "cap-plus",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M12 5v14M5 12h14"/></g>"#,
};

/// A magnifier: search.
pub static SEARCH: Icon = Icon {
    name: "cap-search",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><circle cx="11" cy="11" r="7"/><path d="m21 21-4.2-4.2"/></g>"#,
};

/// An open arc: a working spinner (rotate the element, Rune keeps icons still).
pub static SPINNER: Icon = Icon {
    name: "cap-spinner",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M21 12a9 9 0 1 1-6.219-8.56"/></g>"#,
};

/// A warning triangle with an exclamation mark.
pub static WARNING: Icon = Icon {
    name: "cap-warning",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><path d="M10.29 3.86 1.82 18a2 2 0 0 0 1.71 3h16.94a2 2 0 0 0 1.71-3L13.71 3.86a2 2 0 0 0-3.42 0z"/><path d="M12 9.5v4M12 16.5v.5"/></g>"#,
};

/// A circled i: information.
pub static INFO: Icon = Icon {
    name: "cap-info",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><path d="M12 16.5v-5M12 8v.5"/></g>"#,
};

/// Six dots: a drag handle.
pub static DRAG: Icon = Icon {
    name: "cap-drag",
    view: 24.0,
    body: r#"<circle cx="9" cy="6" r="1.5" fill="currentColor"/><circle cx="15" cy="6" r="1.5" fill="currentColor"/><circle cx="9" cy="12" r="1.5" fill="currentColor"/><circle cx="15" cy="12" r="1.5" fill="currentColor"/><circle cx="9" cy="18" r="1.5" fill="currentColor"/><circle cx="15" cy="18" r="1.5" fill="currentColor"/>"#,
};

/// A dot radiating waves: the active capture session.
pub static SESSION: Icon = Icon {
    name: "cap-session",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round"><path d="M8.5 8.5a5.5 5.5 0 0 0 0 7"/><path d="M15.5 8.5a5.5 5.5 0 0 1 0 7"/><path d="M5.4 5.4a10 10 0 0 0 0 13.2"/><path d="M18.6 5.4a10 10 0 0 1 0 13.2"/></g><circle cx="12" cy="12" r="2.5" fill="currentColor"/>"#,
};

pub static GLOBE: Icon = Icon {
    name: "cap-globe",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><ellipse cx="12" cy="12" rx="4" ry="9"/><path d="M3 12h18"/></g>"#,
};
pub static SOUND: Icon = Icon {
    name: "cap-sound",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><path d="M3 9h4l5-4v14l-5-4H3zM16 9a5 5 0 0 1 0 6M19 6a9 9 0 0 1 0 12"/></g>"#,
};

/// Every icon, in catalog order: the source for [`all`] and [`named`].
#[cfg(test)]
pub static CATALOG: [&Icon; COUNT] = [
    &GLOBE,
    &SOUND,
    &CAMERA,
    &WINDOW,
    &MONITOR,
    &DISPLAY,
    &DESKTOP,
    &GRID,
    &COPY,
    &COPY_PATH,
    &OPEN,
    &SAVE,
    &HISTORY,
    &EDIT,
    &PIN,
    &COMBINE,
    &TRASH,
    &STOP,
    &SETTINGS,
    &CLOSE,
    &HIDE,
    &CHEVRON_DOWN,
    &CHEVRON_RIGHT,
    &FOLDER,
    &CHECK,
    &PLUS,
    &SEARCH,
    &SPINNER,
    &WARNING,
    &INFO,
    &DRAG,
    &SESSION,
];

/// Every icon in catalog order.
#[cfg(test)]
pub fn all() -> &'static [&'static Icon] {
    &CATALOG
}

/// The icon called `name`, or `None` for an unknown name (linear scan over [`all`]).
#[cfg(test)]
pub fn named(name: &str) -> Option<&'static Icon> {
    all().iter().copied().find(|icon| icon.name == name)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn names_are_unique_and_non_empty() {
        let mut seen = HashSet::new();
        for icon in all() {
            assert!(!icon.name.is_empty(), "an icon has an empty name");
            assert!(
                icon.name
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'),
                "{} is not a lowercase kebab-case name",
                icon.name
            );
            assert!(seen.insert(icon.name), "duplicate icon name: {}", icon.name);
        }
    }

    #[test]
    fn view_is_positive() {
        for icon in all() {
            assert!(
                icon.view.is_finite() && icon.view > 0.0,
                "{} has an unusable view",
                icon.name
            );
        }
    }

    #[test]
    fn body_is_an_svg_fragment_in_current_color() {
        for icon in all() {
            assert!(
                icon.body.contains('<') && icon.body.contains('>'),
                "{} has no SVG elements",
                icon.name
            );
            assert!(
                icon.body.contains("currentColor"),
                "{} does not paint currentColor",
                icon.name
            );
            assert!(
                icon.body.is_ascii(),
                "{} contains non-ASCII characters",
                icon.name
            );
            assert!(
                !icon.body.contains("url("),
                "{} references external paint",
                icon.name
            );
        }
    }

    #[test]
    fn bodies_name_no_fixed_color() {
        for icon in all() {
            for bad in ["#", "rgb(", "rgba(", "hsl(", "hsla("] {
                assert!(
                    !icon.body.contains(bad),
                    "{} names a fixed colour via {bad}",
                    icon.name
                );
            }
        }
    }

    #[test]
    fn strokes_are_balanced_and_capped() {
        for icon in all() {
            let mut widths = 0usize;
            let mut rest = icon.body;
            while let Some(at) = rest.find("stroke-width=\"") {
                rest = &rest[at + "stroke-width=\"".len()..];
                let end = rest.find('"').expect("unterminated stroke-width");
                let width: f32 = rest[..end]
                    .parse()
                    .expect("stroke-width must be a plain number");
                assert!(
                    (1.75..=2.0).contains(&width),
                    "{} uses stroke-width {width}",
                    icon.name
                );
                widths += 1;
                rest = &rest[end..];
            }
            if icon.body.contains("stroke=") {
                assert!(widths > 0, "{} strokes without a stroke-width", icon.name);
                assert!(
                    icon.body.contains("stroke-linecap"),
                    "{} strokes without round caps",
                    icon.name
                );
            }
        }
    }

    #[test]
    fn named_finds_every_icon() {
        for icon in all() {
            let found =
                named(icon.name).unwrap_or_else(|| panic!("named({:?}) found nothing", icon.name));
            assert!(
                std::ptr::eq(found, *icon),
                "named({:?}) found another icon",
                icon.name
            );
        }
    }

    #[test]
    fn named_is_none_for_unknown() {
        assert!(named("").is_none());
        assert!(named("camera").is_none());
        assert!(named("cap-does-not-exist").is_none());
        assert!(named("CAP-CAMERA").is_none());
    }

    #[test]
    fn all_lists_each_static_once() {
        assert_eq!(all().len(), COUNT);
        assert_eq!(CATALOG.len(), COUNT);
        let mut seen = HashSet::new();
        for icon in all() {
            assert!(
                seen.insert(*icon as *const Icon as usize),
                "{} is listed twice",
                icon.name
            );
        }
        assert_eq!(seen.len(), COUNT);
    }

    /// The real rasterizer must put ink on the atlas at every UI size: a body that parses to
    /// nothing (unsupported element, stray quote, empty path) would draw a blank square.
    #[test]
    fn icons_draw_ink_at_ui_sizes() {
        for px in [16u32, 20, 22] {
            for icon in all() {
                let px = px as usize;
                let cov = rune::text::icon_coverage(icon, px as u32);
                assert_eq!(cov.len(), px * px);
                let ink = cov.iter().filter(|&&c| c >= 32).count();
                assert!(ink > 6, "{} draws no ink at {px} px", icon.name);
                let cols = (0..px)
                    .filter(|&x| (0..px).any(|y| cov[y * px + x] >= 32))
                    .count();
                let rows = (0..px)
                    .filter(|&y| (0..px).any(|x| cov[y * px + x] >= 32))
                    .count();
                assert!(
                    cols >= 4 && rows >= 4,
                    "{} covers only {cols}x{rows} px at {px} px",
                    icon.name
                );
            }
        }
    }
}
