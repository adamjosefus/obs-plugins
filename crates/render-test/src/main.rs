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
    fn obs_source_filter_remove(source: *mut obs_source_t, filter: *mut obs_source_t);
    fn obs_source_update(source: *mut obs_source_t, settings: *mut obs_data_t);
    fn obs_source_video_render(source: *mut obs_source_t);
    fn obs_source_properties(source: *const obs_source_t) -> *mut obs_properties_t;
    fn obs_properties_destroy(p: *mut obs_properties_t);
    fn obs_data_create() -> *mut obs_data_t;
    fn obs_data_release(data: *mut obs_data_t);
    fn obs_data_set_int(data: *mut obs_data_t, name: *const c_char, value: c_longlong);
    fn obs_data_set_double(data: *mut obs_data_t, name: *const c_char, value: f64);
    fn obs_get_total_frames() -> u32;
    fn obs_scene_create_private(name: *const c_char) -> *mut c_void;
    fn obs_scene_add(scene: *mut c_void, source: *mut obs_source_t) -> *mut c_void;
    fn obs_scene_get_source(scene: *const c_void) -> *mut obs_source_t;
    fn obs_sceneitem_set_pos(item: *mut c_void, position: *const vec2);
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
/// Its brightness in percent, as stored in the picture.
static BRIGHTNESS: AtomicU32 = AtomicU32::new(100);

unsafe extern "C" fn card_name(_: *mut c_void) -> *const c_char {
    c"Test card".as_ptr()
}
unsafe extern "C" fn card_create(_: *mut obs_data_t, source: *mut obs_source_t) -> *mut c_void {
    source.cast()
}
unsafe extern "C" fn card_destroy(_: *mut c_void) {}
/// Size the test source reports.
static CARD: AtomicU32 = AtomicU32::new(SIZE);
unsafe extern "C" fn card_size(_: *mut c_void) -> u32 {
    CARD.load(Ordering::Relaxed)
}
unsafe extern "C" fn card_render(_: *mut c_void, _: *mut gs_effect_t) {
    const OBS_EFFECT_SOLID: c_int = 3;
    unsafe {
        let solid = obs_get_base_effect(OBS_EFFECT_SOLID);
        let v = BRIGHTNESS.load(Ordering::Relaxed) as f32 / 100.0;
        let color = vec4 { x: v, y: v, z: v, w: 1.0 };
        gs_effect_set_vec4(gs_effect_get_param_by_name(solid, c"color".as_ptr()), &color);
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

#[derive(Clone, Copy)]
struct Blur {
    algorithm: i64,
    quality: i64,
    radius: f64,
    direction: i64,
    edges: i64,
}

struct Rig {
    source: *mut obs_source_t,
    /// A scene with the source in the middle of the picture.
    scene: *mut obs_source_t,
    filter: *mut obs_source_t,
    target: *mut gs_texrender_t,
    stage: *mut gs_stagesurf_t,
}

impl Rig {
    unsafe fn render(&self, picture: *mut obs_source_t, white: (u32, u32), blur: Blur, linear: bool) -> Vec<[f32; 4]> {
        unsafe {
            let settings = obs_data_create();
            obs_data_set_int(settings, c"algorithm".as_ptr(), blur.algorithm);
            obs_data_set_int(settings, c"quality".as_ptr(), blur.quality);
            obs_data_set_double(settings, c"radius".as_ptr(), blur.radius);
            obs_data_set_int(settings, c"direction".as_ptr(), blur.direction);
            obs_data_set_int(settings, c"edges".as_ptr(), blur.edges);
            obs_source_update(self.filter, settings);
            obs_data_release(settings);
            WHITE_W.store(white.0, Ordering::Relaxed);
            WHITE_H.store(white.1, Ordering::Relaxed);
            // OBS hands new settings to the filter at the start of a frame.
            // Count real frames: software rendering on CI can be slow.
            let start = obs_get_total_frames();
            while obs_get_total_frames().wrapping_sub(start) < 4 {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }

            obs_enter_graphics();
            let previous = gs_set_linear_srgb(linear);
            gs_texrender_reset(self.target);
            check(gs_texrender_begin_with_color_space(self.target, SIZE, SIZE, GS_CS_SRGB_16F), "render target");
            let clear = vec4 { x: 0.0, y: 0.0, z: 0.0, w: 0.0 };
            gs_clear(GS_CLEAR_COLOR, &clear, 0.0, 0);
            gs_ortho(0.0, SIZE as f32, 0.0, SIZE as f32, -100.0, 100.0);
            obs_source_video_render(picture);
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

        let scene = obs_scene_create_private(c"scene".as_ptr());
        let item = obs_scene_add(scene, source);
        check(!item.is_null(), "add to scene");
        let quarter = SIZE as f32 / 4.0;
        obs_sceneitem_set_pos(item, &vec2 { x: quarter, y: quarter });
        let scene = obs_scene_get_source(scene);

        obs_enter_graphics();
        let target = gs_texrender_create(GS_RGBA16F, GS_ZS_NONE);
        let stage = gs_stagesurface_create(SIZE, SIZE, GS_RGBA16F);
        obs_leave_graphics();
        // The first frames are slow while the driver compiles shaders.
        std::thread::sleep(std::time::Duration::from_secs(2));
        Rig { source, scene, filter, target, stage }
    };

    let half = SIZE / 2;
    let mut failures = 0;
    let mut report = |ok: bool, line: String| {
        failures += u32::from(!ok);
        println!("{} {line}", if ok { "ok  " } else { "FAIL" });
    };

    let sharp = unsafe { rig.render(rig.source, (half, SIZE), Blur { algorithm: 0, quality: 1, radius: 0.0, direction: 0, edges: 0 }, true) };
    let edge = (sharp[N * 512 + 511][3], sharp[N * 512 + 512][3]);
    report(edge == (1.0, 0.0), format!("radius 0 leaves the picture alone: {edge:?}"));

    let algorithms = [(0, "gaussian"), (1, "box"), (2, "kawase")];
    let qualities = [(0, "fast"), (1, "balanced"), (2, "high")];
    for (algorithm, name) in algorithms {
        for (quality, quality_name) in qualities {
            if algorithm == 2 && quality != 1 {
                continue;
            }
            // Blurs this weak are the same at every quality.
            let weak: &[f64] = if quality == 1 { &[0.5, 1.0, 2.0] } else { &[] };
            for &radius in weak.iter().chain(&[3.0, 6.0, 10.0, 20.0, 35.0, 60.0, 100.0, 150.0]) {
                let label = format!("{name:8} {quality_name:8} radius {radius:5}");
                let blur = Blur { algorithm, quality, radius, direction: 0, edges: 0 };
                let linear = radius != 20.0; // cover both color paths

                let flat = unsafe { rig.render(rig.source, (SIZE, SIZE), blur, linear) };
                let error = flat.iter().flatten().map(|v| (v - 1.0).abs()).fold(0.0, f32::max);
                let finite = flat.iter().flatten().all(|v| v.is_finite());
                report(finite && error < 0.01, format!("{label} keeps brightness, max error {error:.4}"));

                for (axis, edge) in [("x", half), ("y", half + 11)] {
                    // One edge on the grid of the downsampled textures, one off it.
                    let white = if axis == "x" { (edge, SIZE) } else { (SIZE, edge) };
                    let picture = unsafe { rig.render(rig.source, white, blur, linear) };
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

    // White and transparent look the same in every color space. Gray does not.
    BRIGHTNESS.store(50, Ordering::Relaxed);
    for (algorithm, name) in algorithms {
        for (linear, expected) in [(true, 0.2140), (false, 0.5)] {
            for edges in [0, 1] {
                let blur = Blur { algorithm, quality: 1, radius: 40.0, direction: 0, edges };
                let gray = unsafe { rig.render(rig.source, (SIZE, SIZE), blur, linear) }[N * 512 + 512];
                let ok = gray[..3].iter().all(|v| (v - expected).abs() < 0.005) && (gray[3] - 1.0).abs() < 0.005;
                report(ok, format!("{name:8} keeps gray, linear {linear}, edges {edges}: {gray:?}"));
            }
        }
    }
    BRIGHTNESS.store(100, Ordering::Relaxed);

    // Edges and direction, measured on a source that sits inside a scene.
    CARD.store(half, Ordering::Relaxed);
    let (first, last) = (N / 4, N * 3 / 4);
    for (algorithm, name) in algorithms {
        for (direction, direction_name) in [(0, "both"), (1, "horizontal"), (2, "vertical")] {
            for (edges, edges_name) in [(0, "repeat"), (1, "transparent")] {
                let radius = 40.0;
                let blur = Blur { algorithm, quality: 1, radius, direction, edges };
                let picture = unsafe { rig.render(rig.scene, (half, half), blur, true) };
                let row: Vec<f32> = (0..N).map(|x| picture[N * 512 + x][3]).collect();
                let column: Vec<f32> = (0..N).map(|y| picture[N * y + 512][3]).collect();
                for (axis, profile, blurred) in [("x", row, direction != 2), ("y", column, direction != 1)] {
                    let soft = edges == 1 && blurred;
                    let (right, right_sigma) = measure_edge(&profile[512..]);
                    let left: Vec<f32> = profile[..512].iter().rev().copied().collect();
                    let (left, left_sigma) = measure_edge(&left);
                    let (left, right) = (512.0 - left, 512.0 + right);
                    let placed = (left - first as f64).abs() < 0.6 && (right - last as f64).abs() < 0.6;
                    let shape = [left_sigma, right_sigma].into_iter().all(|sigma| {
                        if soft { (sigma / (radius / 2.0) - 1.0).abs() < 0.08 } else { sigma < 0.05 }
                    });
                    report(
                        placed && shape,
                        format!(
                            "{name:8} {direction_name:10} {edges_name:11} {axis}: \
                             edges at {left:.2} and {right:.2}, sigma {left_sigma:.2} and {right_sigma:.2}"
                        ),
                    );
                }
            }
        }
    }

    // The filter on a scene whose content reaches past the canvas.
    CARD.store(SIZE, Ordering::Relaxed);
    let canvas = unsafe {
        obs_source_filter_remove(rig.source, rig.filter);
        obs_source_filter_add(rig.scene, rig.filter);
        obs_source_get_base_width(rig.scene) as usize
    };
    check(canvas > 512 && canvas < N - 100, &format!("scene is {canvas} px wide"));
    for (algorithm, name) in algorithms {
        for (edges, edges_name) in [(0, "repeat"), (1, "transparent")] {
            let radius = 40.0;
            let blur = Blur { algorithm, quality: 1, radius, direction: 1, edges };
            let picture = unsafe { rig.render(rig.scene, (SIZE, SIZE), blur, true) };
            let profile: Vec<f32> = (450..N).map(|x| picture[N * 300 + x][3]).collect();
            let (position, sigma) = measure_edge(&profile);
            let position = position + 450.0;
            // Rounding far from the edge spoils sigma, so compare a sharp edge pixel by pixel.
            let sharp = |(i, v): (usize, &f32)| (v - if i + 450 < canvas { 1.0 } else { 0.0 }).abs();
            let error = profile.iter().enumerate().map(sharp).fold(0.0, f32::max);
            let shape = if edges == 1 { (sigma / (radius / 2.0) - 1.0).abs() < 0.08 } else { error < 0.01 };
            report(
                shape && (position - canvas as f64).abs() < 0.6,
                format!("{name:8} {edges_name:11} hides what is outside the scene: edge at {position:.2}, sigma {sigma:.2}, off a sharp edge by {error:.4}"),
            );
        }
    }
    failures
}
