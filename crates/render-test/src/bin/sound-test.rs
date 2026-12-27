//! Loads Sound Desk into a real libobs, controls it the way the panel does and
//! measures a tone that went through the filters.
//!
//! usage: sound-test <plugin binary>

use obs_sys::*;
use std::ffi::{CString, c_char, c_int, c_void};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::process::exit;
use std::ptr;
use std::sync::Mutex;
use std::time::Duration;

#[repr(C)]
struct obs_audio_info {
    samples_per_sec: u32,
    speakers: c_int,
}

#[repr(C)]
struct obs_source_audio {
    data: [*const u8; MAX_AV_PLANES],
    frames: u32,
    speakers: c_int,
    format: c_int,
    samples_per_sec: u32,
    timestamp: u64,
}

type Capture = unsafe extern "C" fn(*mut c_void, *mut obs_source_t, *const obs_audio_data, bool);

#[cfg_attr(windows, link(name = "obs", kind = "raw-dylib"))]
unsafe extern "C" {
    fn obs_startup(locale: *const c_char, config: *const c_char, store: *mut c_void) -> bool;
    fn obs_shutdown();
    fn obs_reset_audio(info: *const obs_audio_info) -> bool;
    fn obs_open_module(module: *mut *mut obs_module_t, path: *const c_char, data: *const c_char) -> c_int;
    fn obs_init_module(module: *mut obs_module_t) -> bool;
    fn obs_source_output_audio(source: *mut obs_source_t, audio: *const obs_source_audio);
    fn obs_source_add_audio_capture_callback(source: *mut obs_source_t, callback: Capture, param: *mut c_void);
    fn obs_source_remove_audio_capture_callback(source: *mut obs_source_t, callback: Capture, param: *mut c_void);
    fn os_gettime_ns() -> u64;
}

#[cfg(target_os = "linux")]
unsafe extern "C" {
    fn obs_set_nix_platform(platform: c_int);
    fn obs_set_nix_platform_display(display: *mut c_void);
    fn XOpenDisplay(name: *const c_char) -> *mut c_void;
}

const RATE: u32 = 48_000;
const BLOCK: usize = 1024;
const PORT: u16 = 47830;

/// Left channel of the last blocks OBS passed on after the filters.
static HEARD: Mutex<Vec<f32>> = Mutex::new(Vec::new());

unsafe extern "C" fn tone_name(_: *mut c_void) -> *const c_char {
    c"Tone".as_ptr()
}
unsafe extern "C" fn tone_create(_: *mut obs_data_t, source: *mut obs_source_t) -> *mut c_void {
    source.cast()
}
unsafe extern "C" fn tone_destroy(_: *mut c_void) {}

unsafe extern "C" fn hear(_: *mut c_void, _: *mut obs_source_t, audio: *const obs_audio_data, _: bool) {
    unsafe {
        let samples = std::slice::from_raw_parts((*audio).data[0].cast::<f32>(), (*audio).frames as usize);
        HEARD.lock().unwrap().extend_from_slice(samples);
    }
}

fn check(ok: bool, what: &str) {
    if !ok {
        eprintln!("FATAL: {what}");
        exit(2);
    }
}

/// Plays a sine for a second and returns the steady level of what came out, in dB.
fn play(source: *mut obs_source_t, frequency: f64, level: f64) -> f64 {
    HEARD.lock().unwrap().clear();
    let amplitude = 10f64.powf(level / 20.0);
    for block in 0..47 {
        let samples: Vec<f32> = (0..BLOCK)
            .map(|i| {
                let time = (block * BLOCK + i) as f64 / f64::from(RATE);
                ((time * frequency * std::f64::consts::TAU).sin() * amplitude) as f32
            })
            .collect();
        let mut data = [ptr::null(); MAX_AV_PLANES];
        (data[0], data[1]) = (samples.as_ptr().cast(), samples.as_ptr().cast());
        let audio = obs_source_audio {
            data,
            frames: BLOCK as u32,
            speakers: 2,
            format: 8, // float, planar
            samples_per_sec: RATE,
            timestamp: unsafe { os_gettime_ns() },
        };
        unsafe { obs_source_output_audio(source, &audio) };
    }
    let heard = HEARD.lock().unwrap();
    let steady = &heard[heard.len().saturating_sub(24_000)..];
    let power = steady.iter().map(|s| f64::from(*s).powi(2)).sum::<f64>() / steady.len().max(1) as f64;
    10.0 * (power * 2.0).max(1e-20).log10()
}

/// Sends a request and reads until the answer ends or contains `until`.
fn ask(method: &str, target: &str, until: &str) -> String {
    let Ok(mut stream) = TcpStream::connect(("127.0.0.1", PORT)) else { return String::new() };
    let request = format!("{method} {target} HTTP/1.1\r\nHost: 127.0.0.1:{PORT}\r\nX-Sound-Desk: 1\r\n\r\n");
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.write_all(request.as_bytes());
    let (mut answer, mut buffer) = (Vec::new(), [0; 4096]);
    while let Ok(count) = stream.read(&mut buffer) {
        answer.extend_from_slice(&buffer[..count]);
        if count == 0 || (!until.is_empty() && String::from_utf8_lossy(&answer).contains(until)) {
            break;
        }
    }
    String::from_utf8_lossy(&answer).into_owned()
}

/// Settings of a source, as the panel sees them.
fn state_of(id: &str) -> String {
    // Meters come right after the state, so by then the state is complete.
    let stream = ask("GET", &format!("/events?source={id}"), "event: meters");
    stream.split("event: state\ndata: ").nth(1).and_then(|s| s.split("\n\n").next()).unwrap_or("").to_owned()
}

fn main() {
    let Some(plugin) = std::env::args().nth(1).and_then(|a| CString::new(a).ok()) else {
        eprintln!("usage: sound-test <plugin binary>");
        exit(2);
    };
    let source = unsafe {
        #[cfg(target_os = "linux")]
        {
            let display = XOpenDisplay(ptr::null());
            check(!display.is_null(), "open X display");
            obs_set_nix_platform(1);
            obs_set_nix_platform_display(display);
        }
        check(obs_startup(c"cs-CZ".as_ptr(), ptr::null(), ptr::null_mut()), "obs_startup");
        check(obs_reset_audio(&obs_audio_info { samples_per_sec: RATE, speakers: 2 }), "obs_reset_audio");
        let tone = obs_source_info {
            id: c"test_tone".as_ptr(),
            kind: OBS_SOURCE_TYPE_INPUT,
            output_flags: OBS_SOURCE_AUDIO,
            get_name: Some(tone_name),
            create: Some(tone_create),
            destroy: Some(tone_destroy),
            ..obs_source_info::zeroed()
        };
        obs_register_source_s(&tone, size_of::<obs_source_info>());
        let mut module = ptr::null_mut();
        let result = obs_open_module(&mut module, plugin.as_ptr(), c"".as_ptr());
        check(result == 0, &format!("obs_open_module returned {result}"));
        check(obs_init_module(module), "obs_init_module");
        let source = obs_source_create(c"test_tone".as_ptr(), c"Mikrofon \"A\"".as_ptr(), ptr::null_mut(), ptr::null_mut());
        check(!source.is_null(), "create source");
        obs_source_add_audio_capture_callback(source, hear, ptr::null_mut());
        source
    };

    let mut failures = 0;
    let mut report = |ok: bool, line: String| {
        failures += u32::from(!ok);
        println!("{} {line}", if ok { "ok  " } else { "FAIL" });
    };
    let near = |a: f64, b: f64| (a - b).abs() < 0.15;

    let page = ask("GET", "/", "");
    report(page.contains(" 200 OK") && page.contains("Sound Desk"), format!("panel is served, {} bytes", page.len()));

    let state = state_of("");
    report(state.contains(r#""name":"Mikrofon \"A\"""#) && state.contains(r#""eq":null"#), "source is listed".into());
    let id = state.split(r#""source":""#).nth(1).and_then(|s| s.split('"').next()).unwrap_or("").to_owned();
    let post = |path: &str, rest: &str| ask("POST", &format!("{path}?source={id}&{rest}"), "").contains(" 204 ");

    let dry = play(source, 1000.0, -10.0);
    report(near(dry, -10.0), format!("no filters: {dry:.2} dB"));

    report(post("/add", "kind=eq"), "equalizer added".into());
    let flat = play(source, 1000.0, -10.0);
    report(near(flat, -10.0), format!("neutral equalizer: {flat:.2} dB"));

    report(post("/set", "kind=eq&f2=1000&g2=-12&q2=1&low_cut=200"), "equalizer set".into());
    let bell = play(source, 1000.0, -10.0);
    // The low cut takes another 0.007 dB here.
    report(near(bell, -22.0), format!("-12 dB at 1 kHz: {bell:.2} dB"));
    report(state_of(&id).contains(r#""g2":{"value":-12"#), "state shows the change".into());
    let cut = play(source, 50.0, -10.0);
    report(near(cut, -34.1), format!("low cut at 200 Hz, tone at 50 Hz: {cut:.2} dB"));

    report(post("/enable", "kind=eq&on=0"), "equalizer off".into());
    let off = play(source, 1000.0, -10.0);
    report(near(off, -10.0), format!("equalizer off: {off:.2} dB"));

    report(post("/add", "kind=comp"), "compressor added".into());
    report(
        post("/set", "kind=comp&threshold=-30&ratio=4&knee=0&attack=1&release=2000&makeup=3"),
        "compressor set".into(),
    );
    let squeezed = play(source, 1000.0, -10.0);
    report((squeezed + 22.0).abs() < 0.3, format!("4:1 above -30 dB, +3 dB makeup: {squeezed:.2} dB"));
    report(!post("/set", "kind=nothing&g1=1"), "nonsense is refused".into());

    unsafe {
        obs_source_remove_audio_capture_callback(source, hear, ptr::null_mut());
        obs_source_release(source);
        obs_shutdown();
    }
    report(TcpStream::connect(("127.0.0.1", PORT)).is_err(), "OBS closed and the panel server with it".into());

    println!("{}", if failures == 0 { "ALL PASSED".into() } else { format!("{failures} FAILED") });
    exit(i32::from(failures != 0));
}
