//! UI texts. Compiled in, so the plugin is a single file.

use std::ffi::CStr;
use std::sync::atomic::{AtomicBool, Ordering};

pub struct Text {
    pub name: &'static CStr,
    pub algorithm: &'static CStr,
    pub gaussian: &'static CStr,
    pub box_blur: &'static CStr,
    pub kawase: &'static CStr,
    pub radius: &'static CStr,
    pub quality: &'static CStr,
    pub fast: &'static CStr,
    pub balanced: &'static CStr,
    pub high: &'static CStr,
}

static EN: Text = Text {
    name: c"Fast Blur",
    algorithm: c"Algorithm",
    gaussian: c"Gaussian (smoothest)",
    box_blur: c"Box (simple)",
    kawase: c"Dual Kawase (fastest)",
    radius: c"Radius",
    quality: c"Quality",
    fast: c"Fast",
    balanced: c"Balanced",
    high: c"High",
};

static CS: Text = Text {
    name: c"Rychlé rozmazání",
    algorithm: c"Algoritmus",
    gaussian: c"Gaussian (nejhladší)",
    box_blur: c"Box (jednoduchý)",
    kawase: c"Dual Kawase (nejrychlejší)",
    radius: c"Míra rozmazání",
    quality: c"Kvalita",
    fast: c"Rychlá",
    balanced: c"Vyvážená",
    high: c"Vysoká",
};

static CZECH: AtomicBool = AtomicBool::new(false);

pub fn set_locale(locale: &CStr) {
    CZECH.store(locale.to_bytes().starts_with(b"cs"), Ordering::Relaxed);
}

pub fn text() -> &'static Text {
    if CZECH.load(Ordering::Relaxed) { &CS } else { &EN }
}
