//! Runs a blur plan on the GPU. Everything here needs the OBS graphics context.

use fast_blur_plan::{Axis, Direction, Kernel, Pass, Settings, Size, Taps, box_taps, gaussian_taps, padding, plan};
use obs_sys::*;
use std::ffi::{CStr, c_char};
use std::ptr;

const EFFECT: &CStr = match CStr::from_bytes_with_nul(concat!(include_str!("blur.effect"), "\0").as_bytes()) {
    Ok(source) => source,
    Err(_) => panic!("blur.effect contains a NUL byte"),
};

/// Everything the blurred textures depend on, except the source picture.
/// `size` includes the padding.
#[derive(Clone, Copy, PartialEq)]
struct Key {
    settings: Settings,
    size: Size,
    space: gs_color_space,
    linear: bool,
}

pub struct Gpu {
    effect: Effect,
    capture: Target,
    /// The capture with transparent space around it, for soft edges.
    padded: Target,
    /// One target per pass except the last, which draws straight to the scene.
    targets: Vec<Target>,
    passes: Vec<Pass>,
    planned_for: Option<(Settings, Size)>,
    /// Set while the targets hold this frame. The same source is often drawn
    /// several times per frame (preview, program, projector).
    fresh: Option<Key>,
}

impl Gpu {
    pub unsafe fn new() -> Option<Self> {
        Some(Self {
            effect: unsafe { Effect::new()? },
            capture: Target(ptr::null_mut()),
            padded: Target(ptr::null_mut()),
            targets: Vec::new(),
            passes: Vec::new(),
            planned_for: None,
            fresh: None,
        })
    }

    pub fn next_frame(&mut self) {
        self.fresh = None;
    }

    /// Draws the blurred source. `false` means nothing was drawn.
    pub unsafe fn render(
        &mut self,
        filter: *mut obs_source_t,
        settings: Settings,
        source_size: Size,
        space: gs_color_space,
    ) -> bool {
        let pad = padding(settings);
        let size = (source_size.0 + 2 * pad.0, source_size.1 + 2 * pad.1);
        if self.planned_for != Some((settings, size)) {
            self.passes = plan(settings, size);
            self.targets.truncate(self.passes.len().saturating_sub(1));
            if pad == (0, 0) {
                self.padded = Target(ptr::null_mut());
            }
            self.planned_for = Some((settings, size));
        }
        let Some((&last, offscreen)) = self.passes.split_last() else {
            return false;
        };

        unsafe {
            let linear = gs_get_linear_srgb();
            let key = Key { settings, size, space, linear };

            if self.fresh != Some(key) {
                self.fresh = None;
                let format = gs_get_format_from_space(space);
                // Exactly the size of the source: a scene also draws what lies
                // outside its canvas, and that must stay hidden.
                if !self.capture.draw(format, source_size, space, || capture(filter)) {
                    return false;
                }
                if pad != (0, 0) {
                    let (effect, picture) = (&self.effect, self.capture.texture());
                    if !self.padded.draw(format, size, space, || surround(effect, picture, source_size, pad)) {
                        return false;
                    }
                }
                self.targets.resize_with(offscreen.len(), || Target(ptr::null_mut()));
                for (i, &pass) in offscreen.iter().enumerate() {
                    let (input, input_size) = self.input(i, size);
                    let effect = &self.effect;
                    // Half floats keep dark gradients free of banding.
                    let drawn = self.targets[i].draw(GS_RGBA16F, pass.size, space, || {
                        gs_enable_blending(false);
                        effect.draw(pass, input, input_size, linear);
                    });
                    if !drawn {
                        return false;
                    }
                }
                self.fresh = Some(key);
            }

            let (input, input_size) = self.input(offscreen.len(), size);
            let previous = gs_framebuffer_srgb_enabled();
            gs_enable_framebuffer_srgb(linear);
            gs_blend_state_push();
            // The blurred picture has premultiplied alpha.
            gs_blend_function(GS_BLEND_ONE, GS_BLEND_INVSRCALPHA);
            // Soft edges reach outside the source, so the picture itself stays put.
            gs_matrix_push();
            gs_matrix_translate3f(-(pad.0 as f32), -(pad.1 as f32), 0.0);
            self.effect.draw(last, input, input_size, linear);
            gs_matrix_pop();
            gs_blend_state_pop();
            gs_enable_framebuffer_srgb(previous);
        }
        true
    }

    /// What pass `i` reads: the previous pass, or the captured source.
    unsafe fn input(&self, i: usize, size: Size) -> (*mut gs_texture_t, Size) {
        match i.checked_sub(1) {
            Some(before) => (unsafe { self.targets[before].texture() }, self.passes[before].size),
            None if self.padded.0.is_null() => (unsafe { self.capture.texture() }, size),
            None => (unsafe { self.padded.texture() }, size),
        }
    }
}

unsafe fn clear() {
    unsafe { gs_clear(GS_CLEAR_COLOR, &vec4 { x: 0.0, y: 0.0, z: 0.0, w: 0.0 }, 0.0, 0) }
}

/// Draws the source on transparency.
unsafe fn capture(filter: *mut obs_source_t) {
    unsafe {
        gs_blend_function_separate(GS_BLEND_SRCALPHA, GS_BLEND_INVSRCALPHA, GS_BLEND_ONE, GS_BLEND_INVSRCALPHA);
        clear();
        // Draws whatever is below this filter, for every kind of source.
        obs_source_skip_video_filter(filter);
    }
}

/// Copies the picture unchanged into the middle of a transparent canvas.
unsafe fn surround(effect: &Effect, picture: *mut gs_texture_t, size: Size, pad: (u32, u32)) {
    unsafe {
        let previous = gs_framebuffer_srgb_enabled();
        gs_enable_framebuffer_srgb(false);
        clear();
        gs_enable_blending(false);
        gs_matrix_push();
        gs_matrix_translate3f(pad.0 as f32, pad.1 as f32, 0.0);
        effect.draw(Pass { kernel: Kernel::Copy, size }, picture, size, false);
        gs_matrix_pop();
        gs_enable_framebuffer_srgb(previous);
    }
}

struct Target(*mut gs_texrender_t);

impl Target {
    unsafe fn draw(&mut self, format: gs_color_format, size: Size, space: gs_color_space, body: impl FnOnce()) -> bool {
        unsafe {
            if !self.0.is_null() && gs_texrender_get_format(self.0) != format {
                gs_texrender_destroy(self.0);
                self.0 = ptr::null_mut();
            }
            if self.0.is_null() {
                self.0 = gs_texrender_create(format, GS_ZS_NONE);
            }
            if self.0.is_null() {
                return false;
            }
            gs_texrender_reset(self.0);
            if !gs_texrender_begin_with_color_space(self.0, size.0, size.1, space) {
                return false;
            }
            gs_ortho(0.0, size.0 as f32, 0.0, size.1 as f32, -100.0, 100.0);
            gs_blend_state_push();
            body();
            gs_blend_state_pop();
            gs_texrender_end(self.0);
        }
        true
    }

    unsafe fn texture(&self) -> *mut gs_texture_t {
        unsafe { gs_texrender_get_texture(self.0) }
    }
}

impl Drop for Target {
    fn drop(&mut self) {
        // SAFETY: libobs accepts null; owners are dropped inside the graphics context.
        unsafe { gs_texrender_destroy(self.0) }
    }
}

struct Effect {
    effect: *mut gs_effect_t,
    image: *mut gs_eparam_t,
    texel: *mut gs_eparam_t,
    kernel_params: *mut gs_eparam_t,
    pairs: *mut gs_eparam_t,
}

impl Effect {
    unsafe fn new() -> Option<Self> {
        unsafe {
            let mut error: *mut c_char = ptr::null_mut();
            let effect = gs_effect_create(EFFECT.as_ptr(), c"fast-blur.effect".as_ptr(), &mut error);
            if effect.is_null() {
                let reason = if error.is_null() { c"unknown error".as_ptr() } else { error.cast_const() };
                blog(LOG_ERROR, c"[fast-blur] shader failed to compile: %s".as_ptr(), reason);
            }
            bfree(error.cast());
            if effect.is_null() {
                return None;
            }
            let param = |name: &CStr| gs_effect_get_param_by_name(effect, name.as_ptr());
            Some(Self {
                effect,
                image: param(c"image"),
                texel: param(c"texel"),
                kernel_params: param(c"kernel_params"),
                pairs: param(c"pairs"),
            })
        }
    }

    unsafe fn draw(&self, pass: Pass, input: *mut gs_texture_t, input_size: Size, linear: bool) {
        let (px, py) = (1.0 / input_size.0 as f32, 1.0 / input_size.1 as f32);
        let along = |axis| match axis {
            Axis::X => (px, 0.0),
            Axis::Y => (0.0, py),
        };
        let masked = |direction: Direction, step: f32| {
            let (x, y) = direction.mask();
            (px * step * x as f32, py * step * y as f32)
        };
        let none = Taps { pairs: 0, params: [0.0; 4] };
        let (technique, (x, y), taps) = match pass.kernel {
            Kernel::Copy => (c"Copy", (0.0, 0.0), none),
            Kernel::Down { offset, direction } => (c"Down", masked(direction, offset), none),
            Kernel::Up { offset, direction } => (c"Up", masked(direction, offset * 0.5), none),
            Kernel::Gaussian { axis, sigma } => (c"Gaussian", along(axis), gaussian_taps(sigma)),
            Kernel::Box { axis, radius } => (c"Box", along(axis), box_taps(radius)),
        };
        let [a, b, c, d] = taps.params;
        unsafe {
            if linear {
                gs_effect_set_texture_srgb(self.image, input);
            } else {
                gs_effect_set_texture(self.image, input);
            }
            gs_effect_set_vec2(self.texel, &vec2 { x, y });
            gs_effect_set_vec4(self.kernel_params, &vec4 { x: a, y: b, z: c, w: d });
            gs_effect_set_int(self.pairs, taps.pairs);
            while gs_effect_loop(self.effect, technique.as_ptr()) {
                gs_draw_sprite(input, 0, pass.size.0, pass.size.1);
            }
        }
    }
}

impl Drop for Effect {
    fn drop(&mut self) {
        // SAFETY: owners are dropped inside the graphics context.
        unsafe { gs_effect_destroy(self.effect) }
    }
}
