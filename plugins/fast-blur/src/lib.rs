//! Fast Blur: a GPU blur filter for OBS Studio.
//!
//! This file holds the functions OBS looks up by name when it loads a plugin.

mod filter;
mod gpu;
mod settings;
mod text;

use obs_sys::*;
use std::ffi::{CStr, c_char};

#[unsafe(no_mangle)]
pub extern "C" fn obs_module_ver() -> u32 {
    LIBOBS_API_VER
}

#[unsafe(no_mangle)]
pub extern "C" fn obs_module_set_pointer(_module: *mut obs_module_t) {}

#[unsafe(no_mangle)]
pub extern "C" fn obs_module_load() -> bool {
    unsafe {
        filter::register();
        blog(LOG_INFO, c"[fast-blur] loaded version %s".as_ptr(), concat!(env!("CARGO_PKG_VERSION"), "\0").as_ptr());
    }
    true
}

#[unsafe(no_mangle)]
pub extern "C" fn obs_module_name() -> *const c_char {
    c"Fast Blur".as_ptr()
}

#[unsafe(no_mangle)]
pub extern "C" fn obs_module_description() -> *const c_char {
    c"Fast GPU blur filter".as_ptr()
}

/// # Safety
/// `locale` must be null or a valid C string. OBS passes for example `cs-CZ`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn obs_module_set_locale(locale: *const c_char) {
    if !locale.is_null() {
        text::set_locale(unsafe { CStr::from_ptr(locale) });
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn obs_module_free_locale() {}
