//! Sound Desk: an equalizer and a compressor for OBS Studio, controlled from
//! a graphical panel.
//!
//! This file holds the functions OBS looks up by name when it loads a plugin.

mod desk;
mod filters;
mod source;
mod text;

use obs_sys::*;
use sound_desk_server::Server;
use std::ffi::{CStr, c_char};
use std::sync::{Arc, Mutex, PoisonError};

const PAGE: &str = include_str!("../panel/dist/index.html");

static SERVER: Mutex<Option<Server>> = Mutex::new(None);

fn server() -> std::sync::MutexGuard<'static, Option<Server>> {
    SERVER.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Address of the panel, if it runs.
fn panel_url() -> Option<String> {
    server().as_ref().map(|s| format!("http://127.0.0.1:{}", s.port()))
}

#[unsafe(no_mangle)]
pub extern "C" fn obs_module_ver() -> u32 {
    LIBOBS_API_VER
}

#[unsafe(no_mangle)]
pub extern "C" fn obs_module_set_pointer(_module: *mut obs_module_t) {}

#[unsafe(no_mangle)]
pub extern "C" fn obs_module_load() -> bool {
    unsafe { filters::register() };
    // Without the panel the filters still work from the usual OBS window.
    match Server::start(Arc::new(desk::ObsDesk), PAGE) {
        Ok(started) => {
            let port = i32::from(started.port());
            unsafe { blog(LOG_INFO, c"[sound-desk] panel at http://127.0.0.1:%d".as_ptr(), port) };
            *server() = Some(started);
        }
        Err(_) => unsafe { blog(LOG_ERROR, c"[sound-desk] the panel could not start: no free port".as_ptr()) },
    }
    true
}

/// OBS calls this before it frees its sources, so the server never sees them gone.
#[unsafe(no_mangle)]
pub extern "C" fn obs_module_unload() {
    let running = server().take();
    drop(running);
}

#[unsafe(no_mangle)]
pub extern "C" fn obs_module_name() -> *const c_char {
    c"Sound Desk".as_ptr()
}

#[unsafe(no_mangle)]
pub extern "C" fn obs_module_description() -> *const c_char {
    c"Equalizer and compressor with a graphical panel".as_ptr()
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
