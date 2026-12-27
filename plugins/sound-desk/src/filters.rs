//! The two OBS filters.

use crate::source::Source;
use crate::text::pick;
use obs_sys::*;
use sound_desk_dsp::*;
use sound_desk_server::Kind;
use std::cell::UnsafeCell;
use std::ffi::{CStr, CString, c_char, c_void};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

pub fn id_of(kind: Kind) -> &'static CStr {
    match kind {
        Kind::Eq => c"sound_desk_eq",
        Kind::Comp => c"sound_desk_compressor",
    }
}

pub fn name_of(kind: Kind) -> &'static CStr {
    match kind {
        Kind::Eq => pick(c"Sound Desk: Equalizer", c"Sound Desk: Ekvalizér"),
        Kind::Comp => pick(c"Sound Desk: Compressor", c"Sound Desk: Kompresor"),
    }
}

/// Settings shared by the audio, window and panel threads without locking.
pub struct Shared<const N: usize>([AtomicU32; N]);

impl<const N: usize> Shared<N> {
    fn new(values: [f32; N]) -> Self {
        Self(values.map(|v| AtomicU32::new(v.to_bits())))
    }

    pub fn get(&self) -> [f32; N] {
        std::array::from_fn(|i| f32::from_bits(self.0[i].load(Relaxed)))
    }

    fn set(&self, values: [f32; N]) {
        self.0.iter().zip(values).for_each(|(slot, v)| slot.store(v.to_bits(), Relaxed));
    }
}

/// OBS stops calling a filter whose source is hidden or silent. Tells whether
/// a counter still moves, so meters do not freeze at the last value.
pub struct Pulse(Mutex<(usize, Instant)>);

impl Pulse {
    fn new() -> Self {
        Self(Mutex::new((0, Instant::now())))
    }

    pub fn alive(&self, count: usize) -> bool {
        let mut last = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if last.0 != count {
            *last = (count, Instant::now());
        }
        count > 0 && last.1.elapsed() < Duration::from_millis(250)
    }
}

pub struct EqFilter {
    pub rate: f32,
    pub values: Shared<{ EQ.len() }>,
    pub tap: Tap,
    pub pulse: Pulse,
    /// Only `filter_audio` touches this, and OBS never runs it twice at once.
    dsp: UnsafeCell<Eq>,
}

pub struct CompFilter {
    pub rate: f32,
    pub values: Shared<{ COMP.len() }>,
    pub meters: Shared<3>,
    pub blocks: AtomicUsize,
    pub pulse: Pulse,
    dsp: UnsafeCell<Compressor>,
}

impl CompFilter {
    pub fn meters(&self) -> CompMeters {
        let [input, output, reduction] = self.meters.get();
        CompMeters { input, output, reduction }
    }
}

/// Our data inside a filter that `source` keeps alive.
pub fn eq(source: &Source) -> Option<&EqFilter> {
    // SAFETY: `Source::filter(Kind::Eq)` matched the id, so the data is ours.
    unsafe { source.data().cast::<EqFilter>().as_ref() }
}

pub fn comp(source: &Source) -> Option<&CompFilter> {
    // SAFETY: as above.
    unsafe { source.data().cast::<CompFilter>().as_ref() }
}

pub unsafe fn register() {
    let base = || obs_source_info {
        kind: OBS_SOURCE_TYPE_FILTER,
        output_flags: OBS_SOURCE_AUDIO,
        ..obs_source_info::zeroed()
    };
    let eq = obs_source_info {
        id: id_of(Kind::Eq).as_ptr(),
        get_name: Some(eq_name),
        create: Some(eq_create),
        destroy: Some(eq_destroy),
        get_defaults: Some(eq_defaults),
        get_properties: Some(eq_properties),
        update: Some(eq_update),
        filter_audio: Some(eq_audio),
        ..base()
    };
    let comp = obs_source_info {
        id: id_of(Kind::Comp).as_ptr(),
        get_name: Some(comp_name),
        create: Some(comp_create),
        destroy: Some(comp_destroy),
        get_defaults: Some(comp_defaults),
        get_properties: Some(comp_properties),
        update: Some(comp_update),
        filter_audio: Some(comp_audio),
        ..base()
    };
    unsafe {
        obs_register_source_s(&eq, size_of::<obs_source_info>());
        obs_register_source_s(&comp, size_of::<obs_source_info>());
    }
}

fn key(param: &Param) -> CString {
    CString::new(param.key).unwrap_or_default()
}

unsafe fn read<const N: usize>(params: &[Param; N], data: *mut obs_data_t) -> [f32; N] {
    params.map(|p| p.sanitize(unsafe { obs_data_get_double(data, key(&p).as_ptr()) } as f32))
}

unsafe fn write_defaults(params: &[Param], data: *mut obs_data_t) {
    for p in params {
        unsafe { obs_data_set_default_double(data, key(p).as_ptr(), f64::from(p.default)) };
    }
}

fn sample_rate() -> f32 {
    unsafe {
        let audio = obs_get_audio();
        if audio.is_null() { 48_000.0 } else { audio_output_get_sample_rate(audio) as f32 }
    }
}

/// Runs `body` on the channels of an OBS audio block.
unsafe fn with_channels<T>(audio: *mut obs_audio_data, body: impl FnOnce(&mut [&mut [f32]]) -> T) -> T {
    unsafe {
        let frames = (*audio).frames as usize;
        let mut channels: [&mut [f32]; MAX_AV_PLANES] = (*audio).data.map(|plane| {
            if plane.is_null() {
                &mut [][..]
            } else {
                std::slice::from_raw_parts_mut(plane.cast::<f32>(), frames)
            }
        });
        body(&mut channels)
    }
}

unsafe extern "C" fn eq_name(_: *mut c_void) -> *const c_char {
    name_of(Kind::Eq).as_ptr()
}

unsafe extern "C" fn eq_defaults(data: *mut obs_data_t) {
    unsafe { write_defaults(&EQ, data) }
}

unsafe extern "C" fn eq_create(data: *mut obs_data_t, _: *mut obs_source_t) -> *mut c_void {
    let (rate, values) = (sample_rate(), unsafe { read(&EQ, data) });
    Box::into_raw(Box::new(EqFilter {
        rate,
        values: Shared::new(values),
        tap: Tap::default(),
        pulse: Pulse::new(),
        dsp: UnsafeCell::new(Eq::new(rate, values)),
    }))
    .cast()
}

unsafe extern "C" fn eq_destroy(data: *mut c_void) {
    drop(unsafe { Box::from_raw(data.cast::<EqFilter>()) });
}

unsafe extern "C" fn eq_update(data: *mut c_void, settings: *mut obs_data_t) {
    unsafe { (*data.cast::<EqFilter>()).values.set(read(&EQ, settings)) }
}

unsafe extern "C" fn eq_audio(data: *mut c_void, audio: *mut obs_audio_data) -> *mut obs_audio_data {
    unsafe {
        let filter = &*data.cast::<EqFilter>();
        with_channels(audio, |channels| {
            (*filter.dsp.get()).process(channels, filter.values.get());
            filter.tap.write(channels);
        });
    }
    audio
}

unsafe extern "C" fn eq_properties(_: *mut c_void) -> *mut obs_properties_t {
    const LABELS: [(&CStr, &CStr, &CStr); EQ.len()] = [
        (c"Low cut", c"Ořez hloubek", c" Hz"),
        (c"High cut", c"Ořez výšek", c" Hz"),
        (c"Band 1: frequency", c"Pásmo 1: frekvence", c" Hz"),
        (c"Band 1: gain", c"Pásmo 1: zesílení", c" dB"),
        (c"Band 1: width (Q)", c"Pásmo 1: šířka (Q)", c""),
        (c"Band 2: frequency", c"Pásmo 2: frekvence", c" Hz"),
        (c"Band 2: gain", c"Pásmo 2: zesílení", c" dB"),
        (c"Band 2: width (Q)", c"Pásmo 2: šířka (Q)", c""),
        (c"Band 3: frequency", c"Pásmo 3: frekvence", c" Hz"),
        (c"Band 3: gain", c"Pásmo 3: zesílení", c" dB"),
        (c"Band 3: width (Q)", c"Pásmo 3: šířka (Q)", c""),
    ];
    unsafe { properties(&EQ, &LABELS) }
}

unsafe extern "C" fn comp_name(_: *mut c_void) -> *const c_char {
    name_of(Kind::Comp).as_ptr()
}

unsafe extern "C" fn comp_defaults(data: *mut obs_data_t) {
    unsafe { write_defaults(&COMP, data) }
}

unsafe extern "C" fn comp_create(data: *mut obs_data_t, _: *mut obs_source_t) -> *mut c_void {
    let (rate, values) = (sample_rate(), unsafe { read(&COMP, data) });
    Box::into_raw(Box::new(CompFilter {
        rate,
        values: Shared::new(values),
        meters: Shared::new([-120.0, -120.0, 0.0]),
        blocks: AtomicUsize::new(0),
        pulse: Pulse::new(),
        dsp: UnsafeCell::new(Compressor::new(rate, values)),
    }))
    .cast()
}

unsafe extern "C" fn comp_destroy(data: *mut c_void) {
    drop(unsafe { Box::from_raw(data.cast::<CompFilter>()) });
}

unsafe extern "C" fn comp_update(data: *mut c_void, settings: *mut obs_data_t) {
    unsafe { (*data.cast::<CompFilter>()).values.set(read(&COMP, settings)) }
}

unsafe extern "C" fn comp_audio(data: *mut c_void, audio: *mut obs_audio_data) -> *mut obs_audio_data {
    unsafe {
        let filter = &*data.cast::<CompFilter>();
        let now = with_channels(audio, |channels| (*filter.dsp.get()).process(channels, filter.values.get()));
        // The panel reads less often than blocks arrive: let peaks fall slowly.
        let fall = 40.0 * (*audio).frames as f32 / filter.rate;
        let last = filter.meters();
        filter.meters.set([now.input.max(last.input - fall), now.output.max(last.output - fall), now.reduction]);
        filter.blocks.fetch_add(1, Relaxed);
    }
    audio
}

unsafe extern "C" fn comp_properties(_: *mut c_void) -> *mut obs_properties_t {
    const LABELS: [(&CStr, &CStr, &CStr); COMP.len()] = [
        (c"Threshold", c"Práh", c" dB"),
        (c"Ratio (steepness)", c"Strmost (poměr)", c" : 1"),
        (c"Knee (smoothness)", c"Hladkost (koleno)", c" dB"),
        (c"Attack", c"Náběh", c" ms"),
        (c"Release", c"Doběh", c" ms"),
        (c"Makeup gain", c"Dorovnání", c" dB"),
    ];
    unsafe { properties(&COMP, &LABELS) }
}

/// The usual OBS window: a link to the panel and a plain slider per setting.
unsafe fn properties<const N: usize>(params: &[Param; N], labels: &[(&'static CStr, &'static CStr, &CStr); N]) -> *mut obs_properties_t {
    unsafe {
        let props = obs_properties_create();
        if let Some(url) = crate::panel_url().and_then(|url| CString::new(url).ok()) {
            let label = pick(c"Open the panel", c"Otevřít panel");
            let button = obs_properties_add_button2(props, c"panel".as_ptr(), label.as_ptr(), None, std::ptr::null_mut());
            obs_property_button_set_type(button, OBS_BUTTON_URL);
            obs_property_button_set_url(button, url.as_ptr());
        }
        for (param, (english, czech, unit)) in params.iter().zip(labels) {
            let step = if param.max - param.min > 200.0 { 1.0 } else { 0.1 };
            let slider = obs_properties_add_float_slider(
                props,
                key(param).as_ptr(),
                pick(english, czech).as_ptr(),
                f64::from(param.min),
                f64::from(param.max),
                step,
            );
            obs_property_float_set_suffix(slider, unit.as_ptr());
        }
        props
    }
}
