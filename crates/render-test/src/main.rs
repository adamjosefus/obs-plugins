//! Loads the built plugin into a real libobs, renders test pictures through the
//! filter and measures the blur.
//!
//! usage: render-test <plugin binary> <graphics module>

use obs_sys::*;
use std::ffi::{CStr, CString, c_char, c_int, c_longlong, c_void};
use std::process::exit;
use std::ptr;
use std::sync::atomic::{AtomicU32, Ordering};

#[repr(C)]
struct obs_video_info {
    graphics_module: *const c_char,
    fps_num: u32,
    fps_den: u32,
    base_width: u32,
    base_height: u32,
    output_width: u32,
    output_height: u32,
    output_format: c_int,
    adapter: u32,
    gpu_conversion: bool,
    colorspace: c_int,
    range: c_int,
    scale_type: c_int,
}

#[allow(non_camel_case_types)]
#[repr(C)]
struct gs_stagesurf_t {
    _private: [u8; 0],
}

#[cfg_attr(windows, link(name = "obs", kind = "raw-dylib"))]
unsafe extern "C" {
    fn obs_startup(locale: *const c_char, config: *const c_char, store: *mut c_void) -> bool;
    fn obs_reset_video(info: *mut obs_video_info) -> c_int;
    fn obs_open_module(module: *mut *mut obs_module_t, path: *const c_char, data: *const c_char) -> c_int;
    fn obs_init_module(module: *mut obs_module_t) -> bool;
    fn obs_source_create_private(id: *const c_char, name: *const c_char, s: *mut obs_data_t) -> *mut obs_source_t;
    fn obs_source_filter_add(source: *mut obs_source_t, filter: *mut obs_source_t);
    fn obs_source_update(source: *mut obs_source_t, settings: *mut obs_data_t);
    fn obs_source_video_render(source: *mut obs_source_t);
    fn obs_source_properties(source: *const obs_source_t) -> *mut obs_properties_t;
    fn obs_properties_destroy(p: *mut obs_properties_t);
    fn obs_data_create() -> *mut obs_data_t;
    fn obs_data_release(data: *mut obs_data_t);
    fn obs_data_set_int(data: *mut obs_data_t, name: *const c_char, value: c_longlong);
    fn obs_data_set_double(data: *mut obs_data_t, name: *const c_char, value: f64);
    fn obs_get_base_effect(effect: c_int) -> *mut gs_effect_t;
    fn gs_stagesurface_create(w: u32, h: u32, format: gs_color_format) -> *mut gs_stagesurf_t;
    fn gs_stage_texture(dst: *mut gs_stagesurf_t, src: *mut gs_texture_t);
    fn gs_stagesurface_map(s: *mut gs_stagesurf_t, data: *mut *mut u8, linesize: *mut u32) -> bool;
    fn gs_stagesurface_unmap(s: *mut gs_stagesurf_t);
}

#[cfg(target_os = "linux")]
unsafe extern "C" {
    fn obs_set_nix_platform(platform: c_int);
    fn obs_set_nix_platform_display(display: *mut c_void);
    fn XOpenDisplay(name: *const c_char) -> *mut c_void;
}

const SIZE: u32 = 1024;
const N: usize = SIZE as usize;

/// Size of the white rectangle the test source draws on transparency.
static WHITE_W: AtomicU32 = AtomicU32::new(SIZE);
static WHITE_H: AtomicU32 = AtomicU32::new(SIZE);

unsafe extern "C" fn card_name(_: *mut c_void) -> *const c_char {
    c"Test card".as_ptr()
}
unsafe extern "C" fn card_create(_: *mut obs_data_t, source: *mut obs_source_t) -> *mut c_void {
    source.cast()
}
unsafe extern "C" fn card_destroy(_: *mut c_void) {}
unsafe extern "C" fn card_size(_: *mut c_void) -> u32 {
    SIZE
}
unsafe extern "C" fn card_render(_: *mut c_void, _: *mut gs_effect_t) {
    const OBS_EFFECT_SOLID: c_int = 3;
    unsafe {
        let solid = obs_get_base_effect(OBS_EFFECT_SOLID);
        let white = vec4 { x: 1.0, y: 1.0, z: 1.0, w: 1.0 };
        gs_effect_set_vec4(gs_effect_get_param_by_name(solid, c"color".as_ptr()), &white);
        while gs_effect_loop(solid, c"Solid".as_ptr()) {
            gs_draw_sprite(ptr::null_mut(), 0, WHITE_W.load(Ordering::Relaxed), WHITE_H.load(Ordering::Relaxed));
        }
    }
}

fn check(ok: bool, what: &str) {
    if !ok {
        eprintln!("FATAL: {what}");
        exit(2);
    }
}

fn half_to_f32(h: u16) -> f32 {
    let sign = if h >> 15 == 1 { -1.0 } else { 1.0 };
    let (exp, frac) = ((h >> 10 & 31) as i32, (h & 1023) as f32);
    sign * match exp {
        0 => frac * 2f32.powi(-24),
        31 => f32::NAN,
        _ => (1.0 + frac / 1024.0) * 2f32.powi(exp - 15),
    }
}

struct Rig {
    source: *mut obs_source_t,
    filter: *mut obs_source_t,
    target: *mut gs_texrender_t,
    stage: *mut gs_stagesurf_t,
}

impl Rig {
    unsafe fn render(&self, white: (u32, u32), algorithm: i64, quality: i64, radius: f64, linear: bool) -> Vec<[f32; 4]> {
        unsafe {
            let settings = obs_data_create();
            obs_data_set_int(settings, c"algorithm".as_ptr(), algorithm);
            obs_data_set_int(settings, c"quality".as_ptr(), quality);
            obs_data_set_double(settings, c"radius".as_ptr(), radius);
            obs_source_update(self.filter, settings);
            obs_data_release(settings);
            WHITE_W.store(white.0, Ordering::Relaxed);
            WHITE_H.store(white.1, Ordering::Relaxed);
            // The filter reuses its result within a frame, so let a few pass.
            // Video filters are updated on the next tick, too.
            std::thread::sleep(std::time::Duration::from_millis(120));

            obs_enter_graphics();
            let previous = gs_set_linear_srgb(linear);
            gs_texrender_reset(self.target);
            check(gs_texrender_begin_with_color_space(self.target, SIZE, SIZE, GS_CS_SRGB_16F), "render target");
            let clear = vec4 { x: 0.0, y: 0.0, z: 0.0, w: 0.0 };
            gs_clear(GS_CLEAR_COLOR, &clear, 0.0, 0);
            gs_ortho(0.0, SIZE as f32, 0.0, SIZE as f32, -100.0, 100.0);
            obs_source_video_render(self.source);
            gs_texrender_end(self.target);
            gs_set_linear_srgb(previous);

            gs_stage_texture(self.stage, gs_texrender_get_texture(self.target));
            let (mut data, mut linesize) = (ptr::null_mut::<u8>(), 0u32);
            check(gs_stagesurface_map(self.stage, &mut data, &mut linesize), "map result");
            let pixels = (0..N * N)
                .map(|i| {
                    let p = data.add(i / N * linesize as usize + i % N * 8).cast::<[u16; 4]>().read_unaligned();
                    p.map(half_to_f32)
                })
                .collect();
            gs_stagesurface_unmap(self.stage);
            obs_leave_graphics();
            pixels
        }
    }
}

/// Position and standard deviation of a blurred white-to-transparent edge.
fn measure_edge(profile: &[f32]) -> (f64, f64) {
    let steps: Vec<(f64, f64)> =
        profile.windows(2).enumerate().map(|(i, w)| (i as f64 + 1.0, (w[0] - w[1]) as f64)).collect();
    let total: f64 = steps.iter().map(|(_, d)| d).sum();
    let mean = steps.iter().map(|(x, d)| x * d).sum::<f64>() / total;
    let variance = steps.iter().map(|(x, d)| (x - mean).powi(2) * d).sum::<f64>() / total;
    (mean, variance.max(0.0).sqrt())
}

fn main() {
    let args: Vec<CString> = std::env::args().skip(1).map(|a| CString::new(a).unwrap()).collect();
    let [plugin, graphics] = args.as_slice() else {
        eprintln!("usage: render-test <plugin binary> <graphics module>");
        exit(2);
    };
    let failures = unsafe { run(plugin, graphics) };
    println!("{}", if failures == 0 { "ALL PASSED".into() } else { format!("{failures} FAILED") });
    // Skip obs_shutdown: tearing libobs down is not what we test.
    exit(if failures == 0 { 0 } else { 1 });
}

unsafe fn run(plugin: &CStr, graphics: &CStr) -> u32 {
    let rig = unsafe {
        #[cfg(target_os = "linux")]
        {
            let display = XOpenDisplay(ptr::null());
            check(!display.is_null(), "open X display");
            obs_set_nix_platform(1); // X11 through EGL
            obs_set_nix_platform_display(display);
        }
        check(obs_startup(c"cs-CZ".as_ptr(), ptr::null(), ptr::null_mut()), "obs_startup");
        let mut info = obs_video_info {
            graphics_module: graphics.as_ptr(),
            fps_num: 60,
            fps_den: 1,
            base_width: 640,
            base_height: 360,
            output_width: 640,
            output_height: 360,
            output_format: 2, // NV12
            adapter: 0,
            gpu_conversion: true,
            colorspace: 2, // 709
            range: 1,
            scale_type: 2,
        };
        let result = obs_reset_video(&mut info);
        check(result == 0, &format!("obs_reset_video returned {result}"));

        let card = obs_source_info {
            id: c"test_card".as_ptr(),
            kind: OBS_SOURCE_TYPE_INPUT,
            output_flags: OBS_SOURCE_VIDEO | OBS_SOURCE_CUSTOM_DRAW | OBS_SOURCE_SRGB,
            get_name: Some(card_name),
            create: Some(card_create),
            destroy: Some(card_destroy),
            get_width: Some(card_size),
            get_height: Some(card_size),
            video_render: Some(card_render),
            ..obs_source_info::zeroed()
        };
        obs_register_source_s(&card, size_of::<obs_source_info>());

        let mut module = ptr::null_mut();
        let result = obs_open_module(&mut module, plugin.as_ptr(), c"".as_ptr());
        check(result == 0, &format!("obs_open_module returned {result}"));
        check(obs_init_module(module), "obs_init_module");

        let source = obs_source_create_private(c"test_card".as_ptr(), c"card".as_ptr(), ptr::null_mut());
        let filter = obs_source_create_private(c"fast_blur_filter".as_ptr(), c"blur".as_ptr(), ptr::null_mut());
        check(!source.is_null() && !filter.is_null(), "create sources");
        obs_source_filter_add(source, filter);
        let properties = obs_source_properties(filter);
        check(!properties.is_null(), "properties");
        obs_properties_destroy(properties);

        obs_enter_graphics();
        let target = gs_texrender_create(GS_RGBA16F, GS_ZS_NONE);
        let stage = gs_stagesurface_create(SIZE, SIZE, GS_RGBA16F);
        obs_leave_graphics();
        // The first frames are slow while the driver compiles shaders.
        std::thread::sleep(std::time::Duration::from_secs(2));
        Rig { source, filter, target, stage }
    };

    let half = SIZE / 2;
    let mut failures = 0;
    let mut report = |ok: bool, line: String| {
        failures += u32::from(!ok);
        println!("{} {line}", if ok { "ok  " } else { "FAIL" });
    };

    let sharp = unsafe { rig.render((half, SIZE), 0, 1, 0.0, true) };
    let edge = (sharp[N * 512 + 511][3], sharp[N * 512 + 512][3]);
    report(edge == (1.0, 0.0), format!("radius 0 leaves the picture alone: {edge:?}"));

    let algorithms = [(0, "gaussian"), (1, "box"), (2, "kawase")];
    let qualities = [(0, "fast"), (1, "balanced"), (2, "high")];
    for (algorithm, name) in algorithms {
        for (quality, quality_name) in qualities {
            if algorithm == 2 && quality != 1 {
                continue;
            }
            for radius in [3.0, 6.0, 10.0, 20.0, 35.0, 60.0, 100.0, 150.0] {
                let label = format!("{name:8} {quality_name:8} radius {radius:5}");
                let linear = radius != 20.0; // cover both color paths

                let flat = unsafe { rig.render((SIZE, SIZE), algorithm, quality, radius, linear) };
                let error = flat.iter().flatten().map(|v| (v - 1.0).abs()).fold(0.0, f32::max);
                report(error < 0.01, format!("{label} keeps brightness, max error {error:.4}"));

                for (axis, edge) in [("x", half), ("y", half + 11)] {
                    // One edge on the grid of the downsampled textures, one off it.
                    let white = if axis == "x" { (edge, SIZE) } else { (SIZE, edge) };
                    let picture = unsafe { rig.render(white, algorithm, quality, radius, linear) };
                    let at = |i: usize| picture[if axis == "x" { N * 512 + i } else { N * i + 512 }];
                    let profile: Vec<f32> = (0..N).map(|i| at(i)[3]).collect();
                    let (position, sigma) = measure_edge(&profile);
                    let ratio = sigma / (radius / 2.0);
                    let premultiplied = picture.iter().all(|p| (p[0] - p[3]).abs() < 0.01);
                    let ok = (ratio - 1.0).abs() < 0.08
                        && (position - f64::from(edge)).abs() < 0.6
                        && premultiplied;
                    report(
                        ok,
                        format!("{label} {axis}: strength x{ratio:.3}, edge at {position:.2}, alpha ok {premultiplied}"),
                    );
                }
            }
        }
    }
    failures
}
