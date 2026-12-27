//! Texts OBS shows. The panel has its own.

use std::ffi::CStr;
use std::sync::atomic::{AtomicBool, Ordering};

static CZECH: AtomicBool = AtomicBool::new(false);

pub fn set_locale(locale: &CStr) {
    CZECH.store(locale.to_bytes().starts_with(b"cs"), Ordering::Relaxed);
}

pub fn is_czech() -> bool {
    CZECH.load(Ordering::Relaxed)
}

pub fn pick(english: &'static CStr, czech: &'static CStr) -> &'static CStr {
    if is_czech() { czech } else { english }
}
