//! Hand-written bindings to the part of `libobs` our plugins use.
//!
//! Nothing is linked at build time: Windows imports from `obs.dll` through
//! `raw-dylib`, macOS and Linux resolve the symbols when OBS loads the plugin.
//! That is why building a plugin needs neither the OBS sources nor an SDK.
#![allow(non_camel_case_types)]

use std::ffi::{c_char, c_int, c_longlong, c_void};

macro_rules! opaque {
    ($($name:ident),* $(,)?) => {$(
        #[repr(C)]
        pub struct $name { _private: [u8; 0] }
    )*};
}

opaque!(
    obs_module_t, obs_source_t, obs_data_t, obs_properties_t, obs_property_t, gs_effect_t,
    gs_eparam_t, gs_texrender_t, gs_texture_t, audio_t,
);

/// Oldest libobs we support. OBS refuses modules built for a newer API than its own.
pub const LIBOBS_API_VER: u32 = 30 << 24;

pub const LOG_ERROR: c_int = 100;
pub const LOG_INFO: c_int = 300;

pub const OBS_SOURCE_TYPE_INPUT: c_int = 0;
pub const OBS_SOURCE_TYPE_FILTER: c_int = 1;
pub const OBS_SOURCE_VIDEO: u32 = 1 << 0;
pub const OBS_SOURCE_AUDIO: u32 = 1 << 1;
pub const OBS_SOURCE_CUSTOM_DRAW: u32 = 1 << 3;
pub const OBS_SOURCE_SRGB: u32 = 1 << 15;

pub const OBS_COMBO_TYPE_LIST: c_int = 2;
pub const OBS_COMBO_FORMAT_INT: c_int = 1;
pub const OBS_BUTTON_URL: c_int = 1;

pub type gs_color_format = c_int;
pub const GS_RGBA: gs_color_format = 3;
pub const GS_RGBA16F: gs_color_format = 9;

pub type gs_color_space = c_int;
pub const GS_CS_SRGB: gs_color_space = 0;
pub const GS_CS_SRGB_16F: gs_color_space = 1;
pub const GS_CS_709_EXTENDED: gs_color_space = 2;

/// Inline in the C headers, so libobs does not export it.
pub const fn gs_get_format_from_space(space: gs_color_space) -> gs_color_format {
    if space == GS_CS_SRGB { GS_RGBA } else { GS_RGBA16F }
}

pub const GS_ZS_NONE: c_int = 0;
pub const GS_CLEAR_COLOR: u32 = 1;
pub const GS_BLEND_ONE: c_int = 1;
pub const GS_BLEND_SRCALPHA: c_int = 4;
pub const GS_BLEND_INVSRCALPHA: c_int = 5;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct vec2 {
    pub x: f32,
    pub y: f32,
}

#[repr(C, align(16))]
#[derive(Clone, Copy)]
pub struct vec4 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

pub const MAX_AV_PLANES: usize = 8;

#[repr(C)]
pub struct obs_audio_data {
    pub data: [*mut u8; MAX_AV_PLANES],
    pub frames: u32,
    pub timestamp: u64,
}

/// A callback we never set.
pub type unused = *const c_void;

/// Prefix of `struct obs_source_info`, up to the last callback we use. libobs
/// takes the struct size on registration and zeroes the rest.
#[repr(C)]
pub struct obs_source_info {
    pub id: *const c_char,
    pub kind: c_int,
    pub output_flags: u32,
    pub get_name: Option<unsafe extern "C" fn(*mut c_void) -> *const c_char>,
    pub create: Option<unsafe extern "C" fn(*mut obs_data_t, *mut obs_source_t) -> *mut c_void>,
    pub destroy: Option<unsafe extern "C" fn(*mut c_void)>,
    pub get_width: Option<unsafe extern "C" fn(*mut c_void) -> u32>,
    pub get_height: Option<unsafe extern "C" fn(*mut c_void) -> u32>,
    pub get_defaults: Option<unsafe extern "C" fn(*mut obs_data_t)>,
    pub get_properties: Option<unsafe extern "C" fn(*mut c_void) -> *mut obs_properties_t>,
    pub update: Option<unsafe extern "C" fn(*mut c_void, *mut obs_data_t)>,
    pub activate: unused,
    pub deactivate: unused,
    pub show: unused,
    pub hide: unused,
    pub video_tick: Option<unsafe extern "C" fn(*mut c_void, f32)>,
    pub video_render: Option<unsafe extern "C" fn(*mut c_void, *mut gs_effect_t)>,
    pub filter_video: unused,
    pub filter_audio: Option<unsafe extern "C" fn(*mut c_void, *mut obs_audio_data) -> *mut obs_audio_data>,
    pub enum_active_sources: unused,
    pub save: unused,
    pub load: unused,
    pub mouse_click: unused,
    pub mouse_move: unused,
    pub mouse_wheel: unused,
    pub focus: unused,
    pub key_click: unused,
    pub filter_remove: unused,
    pub type_data: *mut c_void,
    pub free_type_data: unused,
    pub audio_render: unused,
    pub enum_all_sources: unused,
    pub transition_start: unused,
    pub transition_stop: unused,
    pub get_defaults2: unused,
    pub get_properties2: unused,
    pub audio_mix: unused,
    pub icon_type: c_int,
    pub media_play_pause: unused,
    pub media_restart: unused,
    pub media_stop: unused,
    pub media_next: unused,
    pub media_previous: unused,
    pub media_get_duration: unused,
    pub media_get_time: unused,
    pub media_set_time: unused,
    pub media_get_state: unused,
    pub version: u32,
    pub unversioned_id: *const c_char,
    pub missing_files: unused,
    pub video_get_color_space:
        Option<unsafe extern "C" fn(*mut c_void, usize, *const gs_color_space) -> gs_color_space>,
}

impl obs_source_info {
    /// The C idiom `struct obs_source_info info = {0}`.
    pub const fn zeroed() -> Self {
        // SAFETY: every field is a nullable pointer, an `Option<fn>` or an integer.
        unsafe { std::mem::zeroed() }
    }
}

pub type obs_property_modified_t =
    unsafe extern "C" fn(*mut obs_properties_t, *mut obs_property_t, *mut obs_data_t) -> bool;

pub type obs_property_clicked_t =
    unsafe extern "C" fn(*mut obs_properties_t, *mut obs_property_t, *mut c_void) -> bool;

#[cfg_attr(windows, link(name = "obs", kind = "raw-dylib"))]
unsafe extern "C" {
    pub fn blog(level: c_int, format: *const c_char, ...);
    pub fn bfree(ptr: *mut c_void);

    pub fn obs_register_source_s(info: *const obs_source_info, size: usize);
    pub fn obs_enter_graphics();
    pub fn obs_leave_graphics();

    pub fn obs_data_get_int(data: *mut obs_data_t, name: *const c_char) -> c_longlong;
    pub fn obs_data_get_double(data: *mut obs_data_t, name: *const c_char) -> f64;
    pub fn obs_data_set_default_int(data: *mut obs_data_t, name: *const c_char, value: c_longlong);
    pub fn obs_data_set_default_double(data: *mut obs_data_t, name: *const c_char, value: f64);

    pub fn obs_properties_create() -> *mut obs_properties_t;
    pub fn obs_properties_get(p: *mut obs_properties_t, name: *const c_char) -> *mut obs_property_t;
    pub fn obs_properties_add_list(
        p: *mut obs_properties_t,
        name: *const c_char,
        description: *const c_char,
        combo_type: c_int,
        combo_format: c_int,
    ) -> *mut obs_property_t;
    pub fn obs_properties_add_float_slider(
        p: *mut obs_properties_t,
        name: *const c_char,
        description: *const c_char,
        min: f64,
        max: f64,
        step: f64,
    ) -> *mut obs_property_t;
    pub fn obs_property_list_add_int(p: *mut obs_property_t, name: *const c_char, value: c_longlong) -> usize;
    pub fn obs_property_float_set_suffix(p: *mut obs_property_t, suffix: *const c_char);
    pub fn obs_property_set_visible(p: *mut obs_property_t, visible: bool);
    pub fn obs_property_set_modified_callback(p: *mut obs_property_t, callback: obs_property_modified_t);

    pub fn obs_properties_add_button2(
        p: *mut obs_properties_t,
        name: *const c_char,
        text: *const c_char,
        callback: Option<obs_property_clicked_t>,
        private: *mut c_void,
    ) -> *mut obs_property_t;
    pub fn obs_property_button_set_type(p: *mut obs_property_t, kind: c_int);
    pub fn obs_property_button_set_url(p: *mut obs_property_t, url: *const c_char);

    pub fn obs_data_create() -> *mut obs_data_t;
    pub fn obs_data_release(data: *mut obs_data_t);
    pub fn obs_data_set_int(data: *mut obs_data_t, name: *const c_char, value: c_longlong);
    pub fn obs_data_set_double(data: *mut obs_data_t, name: *const c_char, value: f64);

    pub fn obs_get_audio() -> *mut audio_t;
    pub fn audio_output_get_sample_rate(audio: *const audio_t) -> u32;

    pub fn obs_enum_sources(callback: unsafe extern "C" fn(*mut c_void, *mut obs_source_t) -> bool, param: *mut c_void);
    pub fn obs_get_source_by_uuid(uuid: *const c_char) -> *mut obs_source_t;
    pub fn obs_obj_get_data(object: *mut c_void) -> *mut c_void;
    pub fn obs_source_create(
        id: *const c_char,
        name: *const c_char,
        settings: *mut obs_data_t,
        hotkeys: *mut obs_data_t,
    ) -> *mut obs_source_t;
    pub fn obs_source_get_ref(source: *mut obs_source_t) -> *mut obs_source_t;
    pub fn obs_source_release(source: *mut obs_source_t);
    pub fn obs_source_get_name(source: *const obs_source_t) -> *const c_char;
    pub fn obs_source_get_uuid(source: *const obs_source_t) -> *const c_char;
    pub fn obs_source_get_unversioned_id(source: *const obs_source_t) -> *const c_char;
    pub fn obs_source_get_output_flags(source: *const obs_source_t) -> u32;
    pub fn obs_source_enabled(source: *const obs_source_t) -> bool;
    pub fn obs_source_set_enabled(source: *mut obs_source_t, enabled: bool);
    pub fn obs_source_update(source: *mut obs_source_t, settings: *mut obs_data_t);
    pub fn obs_source_filter_add(source: *mut obs_source_t, filter: *mut obs_source_t);
    pub fn obs_source_enum_filters(
        source: *mut obs_source_t,
        callback: unsafe extern "C" fn(*mut obs_source_t, *mut obs_source_t, *mut c_void),
        param: *mut c_void,
    );

    pub fn obs_filter_get_target(filter: *mut obs_source_t) -> *mut obs_source_t;
    pub fn obs_filter_get_parent(filter: *mut obs_source_t) -> *mut obs_source_t;
    pub fn obs_source_skip_video_filter(filter: *mut obs_source_t);
    pub fn obs_source_get_base_width(source: *mut obs_source_t) -> u32;
    pub fn obs_source_get_base_height(source: *mut obs_source_t) -> u32;
    pub fn obs_source_get_color_space(
        source: *mut obs_source_t,
        count: usize,
        preferred: *const gs_color_space,
    ) -> gs_color_space;

    pub fn gs_effect_create(source: *const c_char, name: *const c_char, error: *mut *mut c_char) -> *mut gs_effect_t;
    pub fn gs_effect_destroy(effect: *mut gs_effect_t);
    pub fn gs_effect_get_param_by_name(effect: *const gs_effect_t, name: *const c_char) -> *mut gs_eparam_t;
    pub fn gs_effect_loop(effect: *mut gs_effect_t, technique: *const c_char) -> bool;
    pub fn gs_effect_set_int(param: *mut gs_eparam_t, value: c_int);
    pub fn gs_effect_set_vec2(param: *mut gs_eparam_t, value: *const vec2);
    pub fn gs_effect_set_vec4(param: *mut gs_eparam_t, value: *const vec4);
    pub fn gs_effect_set_texture(param: *mut gs_eparam_t, value: *mut gs_texture_t);
    pub fn gs_effect_set_texture_srgb(param: *mut gs_eparam_t, value: *mut gs_texture_t);

    pub fn gs_texrender_create(format: gs_color_format, zstencil: c_int) -> *mut gs_texrender_t;
    pub fn gs_texrender_destroy(t: *mut gs_texrender_t);
    pub fn gs_texrender_begin_with_color_space(t: *mut gs_texrender_t, cx: u32, cy: u32, space: gs_color_space) -> bool;
    pub fn gs_texrender_end(t: *mut gs_texrender_t);
    pub fn gs_texrender_reset(t: *mut gs_texrender_t);
    pub fn gs_texrender_get_texture(t: *const gs_texrender_t) -> *mut gs_texture_t;
    pub fn gs_texrender_get_format(t: *const gs_texrender_t) -> gs_color_format;

    pub fn gs_get_linear_srgb() -> bool;
    pub fn gs_set_linear_srgb(enable: bool) -> bool;
    pub fn gs_enable_framebuffer_srgb(enable: bool);
    pub fn gs_framebuffer_srgb_enabled() -> bool;
    pub fn gs_blend_state_push();
    pub fn gs_blend_state_pop();
    pub fn gs_enable_blending(enable: bool);
    pub fn gs_blend_function(src: c_int, dst: c_int);
    pub fn gs_blend_function_separate(src_c: c_int, dst_c: c_int, src_a: c_int, dst_a: c_int);
    pub fn gs_clear(flags: u32, color: *const vec4, depth: f32, stencil: u8);
    pub fn gs_ortho(left: f32, right: f32, top: f32, bottom: f32, znear: f32, zfar: f32);
    pub fn gs_matrix_push();
    pub fn gs_matrix_pop();
    pub fn gs_matrix_translate3f(x: f32, y: f32, z: f32);
    pub fn gs_draw_sprite(tex: *mut gs_texture_t, flip: u32, width: u32, height: u32);
}
