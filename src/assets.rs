//! Icons, embedded as SVG strings.

use gpui::{AssetSource, SharedString};
use std::borrow::Cow;

macro_rules! icon {
    ($body:literal) => {
        concat!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">"##,
            $body,
            "</svg>"
        )
    };
}

const ICONS: &[(&str, &str)] = &[
    ("close", icon!(r#"<path d="M6 6l12 12M18 6L6 18"/>"#)),
    ("plus", icon!(r#"<path d="M12 5v14M5 12h14"/>"#)),
    ("back", icon!(r#"<path d="M15 5l-7 7 7 7"/>"#)),
    ("forward", icon!(r#"<path d="M9 5l7 7-7 7"/>"#)),
    ("check", icon!(r#"<path d="M5 12.5l4.5 4.5L19 7.5"/>"#)),
    ("play", icon!(r#"<path d="M8 5.5v13l10.5-6.5z"/>"#)),
    ("stop", icon!(r#"<rect x="7" y="7" width="10" height="10" rx="1.5"/>"#)),
    ("chevrons", icon!(r#"<path d="M6 6l6 6-6 6M13 6l6 6-6 6"/>"#)),
    (
        "trash",
        icon!(r#"<path d="M4 7h16M10 11v6M14 11v6M6 7l1 12a1 1 0 0 0 1 1h8a1 1 0 0 0 1-1l1-12M9 7V4h6v3"/>"#),
    ),
    (
        "bell",
        icon!(r#"<path d="M6 9a6 6 0 1 1 12 0c0 6 2.5 7.5 2.5 7.5h-17S6 15 6 9M10 20a2.2 2.2 0 0 0 4 0"/>"#),
    ),
    (
        "timer",
        icon!(r#"<circle cx="12" cy="13.5" r="7.5"/><path d="M12 13.5V9.5M9.5 3h5"/>"#),
    ),
];

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        Ok(ICONS
            .iter()
            .find(|(name, _)| *name == path)
            .map(|(_, svg)| Cow::Borrowed(svg.as_bytes())))
    }

    fn list(&self, _path: &str) -> anyhow::Result<Vec<SharedString>> {
        Ok(ICONS.iter().map(|(name, _)| SharedString::from(*name)).collect())
    }
}
