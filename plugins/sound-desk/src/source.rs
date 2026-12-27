//! Safe handles to OBS sources.

use crate::filters::id_of;
use obs_sys::*;
use sound_desk_server::Kind;
use std::ffi::{CStr, CString, c_char, c_void};

/// Keeps a source alive while we hold it.
pub struct Source(*mut obs_source_t);

impl Drop for Source {
    fn drop(&mut self) {
        // SAFETY: we own one reference.
        unsafe { obs_source_release(self.0) }
    }
}

unsafe fn text(pointer: *const c_char) -> String {
    if pointer.is_null() { String::new() } else { unsafe { CStr::from_ptr(pointer) }.to_string_lossy().into_owned() }
}

impl Source {
    /// Takes over a reference returned by libobs.
    pub unsafe fn from_owned(pointer: *mut obs_source_t) -> Option<Self> {
        (!pointer.is_null()).then_some(Self(pointer))
    }

    pub fn by_id(uuid: &str) -> Option<Self> {
        let uuid = CString::new(uuid).ok()?;
        unsafe { Self::from_owned(obs_get_source_by_uuid(uuid.as_ptr())) }
    }

    /// Everything in OBS that makes sound.
    pub fn all_with_sound() -> Vec<Self> {
        unsafe extern "C" fn collect(list: *mut c_void, source: *mut obs_source_t) -> bool {
            unsafe {
                if obs_source_get_output_flags(source) & OBS_SOURCE_AUDIO != 0 {
                    (*list.cast::<Vec<Source>>()).extend(Source::from_owned(obs_source_get_ref(source)));
                }
            }
            true
        }
        let mut list: Vec<Self> = Vec::new();
        unsafe { obs_enum_sources(collect, (&raw mut list).cast()) };
        list
    }

    /// The first of our filters of this kind on the source.
    pub fn filter(&self, kind: Kind) -> Option<Self> {
        struct Search {
            id: &'static CStr,
            found: Option<Source>,
        }
        unsafe extern "C" fn visit(_: *mut obs_source_t, filter: *mut obs_source_t, search: *mut c_void) {
            unsafe {
                let search = &mut *search.cast::<Search>();
                let id = obs_source_get_unversioned_id(filter);
                if search.found.is_none() && !id.is_null() && CStr::from_ptr(id) == search.id {
                    search.found = Source::from_owned(obs_source_get_ref(filter));
                }
            }
        }
        let mut search = Search { id: id_of(kind), found: None };
        unsafe { obs_source_enum_filters(self.0, visit, (&raw mut search).cast()) };
        search.found
    }

    pub fn id(&self) -> String {
        unsafe { text(obs_source_get_uuid(self.0)) }
    }

    pub fn name(&self) -> String {
        unsafe { text(obs_source_get_name(self.0)) }
    }

    pub fn enabled(&self) -> bool {
        unsafe { obs_source_enabled(self.0) }
    }

    pub fn as_ptr(&self) -> *mut obs_source_t {
        self.0
    }

    /// What `create` of the filter returned. Null if it failed.
    pub fn data(&self) -> *mut c_void {
        unsafe { obs_obj_get_data(self.0.cast()) }
    }
}
