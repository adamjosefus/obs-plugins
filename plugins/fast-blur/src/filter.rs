//! The OBS filter: connects OBS callbacks to settings and the GPU.

use crate::gpu::Gpu;
use crate::settings;
use crate::text::text;
use fast_blur_plan::Settings;
use obs_sys::*;
use std::ffi::{c_char, c_void};
use std::ptr;
use std::sync::{Mutex, MutexGuard, PoisonError};

const SPACES: [gs_color_space; 3] = [GS_CS_SRGB, GS_CS_SRGB_16F, GS_CS_709_EXTENDED];

struct Filter {
    source: *mut obs_source_t,
    /// Written by the UI thread, read by the graphics thread.
    settings: Mutex<Settings>,
    gpu: Mutex<Gpu>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub unsafe fn register() {
    let info = obs_source_info {
        id: c"fast_blur_filter".as_ptr(),
        kind: OBS_SOURCE_TYPE_FILTER,
        output_flags: OBS_SOURCE_VIDEO | OBS_SOURCE_CUSTOM_DRAW | OBS_SOURCE_SRGB,
        get_name: Some(get_name),
        create: Some(create),
        destroy: Some(destroy),
        get_defaults: Some(settings::defaults),
        get_properties: Some(get_properties),
        update: Some(update),
        video_tick: Some(video_tick),
        video_render: Some(video_render),
        video_get_color_space: Some(get_color_space),
        ..obs_source_info::zeroed()
    };
    unsafe { obs_register_source_s(&info, size_of::<obs_source_info>()) }
}

unsafe extern "C" fn get_name(_type_data: *mut c_void) -> *const c_char {
    text().name.as_ptr()
}

unsafe extern "C" fn create(data: *mut obs_data_t, source: *mut obs_source_t) -> *mut c_void {
    unsafe {
        obs_enter_graphics();
        let gpu = Gpu::new();
        obs_leave_graphics();
        match gpu {
            Some(gpu) => {
                let settings = Mutex::new(settings::read(data));
                Box::into_raw(Box::new(Filter { source, settings, gpu: Mutex::new(gpu) })).cast()
            }
            None => ptr::null_mut(),
        }
    }
}

unsafe extern "C" fn destroy(data: *mut c_void) {
    unsafe {
        let filter = Box::from_raw(data.cast::<Filter>());
        obs_enter_graphics();
        drop(filter);
        obs_leave_graphics();
    }
}

unsafe extern "C" fn get_properties(_data: *mut c_void) -> *mut obs_properties_t {
    unsafe { settings::properties() }
}

unsafe extern "C" fn update(data: *mut c_void, new: *mut obs_data_t) {
    unsafe {
        let filter = &*data.cast::<Filter>();
        *lock(&filter.settings) = settings::read(new);
    }
}

unsafe extern "C" fn video_tick(data: *mut c_void, _seconds: f32) {
    let filter = unsafe { &*data.cast::<Filter>() };
    lock(&filter.gpu).next_frame();
}

unsafe extern "C" fn video_render(data: *mut c_void, _effect: *mut gs_effect_t) {
    unsafe {
        let filter = &*data.cast::<Filter>();
        let target = obs_filter_get_target(filter.source);
        if target.is_null() || obs_filter_get_parent(filter.source).is_null() {
            return;
        }
        let size = (obs_source_get_base_width(target), obs_source_get_base_height(target));
        let settings = *lock(&filter.settings);
        let space = color_space(target);
        // Rendering calls back into OBS. If that ever loops back here, show the
        // picture unblurred instead of deadlocking.
        let drawn = match filter.gpu.try_lock() {
            Ok(mut gpu) => gpu.render(filter.source, settings, size, space),
            Err(_) => false,
        };
        if !drawn {
            obs_source_skip_video_filter(filter.source);
        }
    }
}

unsafe extern "C" fn get_color_space(
    data: *mut c_void,
    _count: usize,
    _preferred: *const gs_color_space,
) -> gs_color_space {
    unsafe { color_space(obs_filter_get_target((*data.cast::<Filter>()).source)) }
}

unsafe fn color_space(target: *mut obs_source_t) -> gs_color_space {
    unsafe { obs_source_get_color_space(target, SPACES.len(), SPACES.as_ptr()) }
}
