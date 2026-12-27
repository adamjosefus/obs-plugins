//! The panel without OBS: real processing, made-up sound.
//!
//! cargo run -p sound-desk-server --example demo -- [path to index.html]

use sound_desk_dsp::*;
use sound_desk_server::{Desk, Filter, Kind, Meters, Server, State};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const RATE: f32 = 48_000.0;
const BLOCK: usize = 480;

struct Demo {
    eq: Mutex<Filter<EqValues>>,
    /// The guest starts without a compressor, to show the empty state.
    comp: Mutex<[Option<Filter<CompValues>>; 2]>,
    tap: Tap,
    meters: Mutex<CompMeters>,
}

fn index(source: &str) -> usize {
    usize::from(source == "guest")
}

impl Desk for Demo {
    fn state(&self, source: &str) -> String {
        let eq = self.eq.lock().unwrap();
        let comp = self.comp.lock().unwrap();
        State {
            czech: true,
            rate: RATE,
            sources: vec![("mic".into(), "Mikrofon".into()), ("guest".into(), "Host".into())],
            source: ["mic", "guest"][index(source)].into(),
            eq: Some(Filter { on: eq.on, values: eq.values }),
            comp: comp[index(source)].as_ref().map(|c| Filter { on: c.on, values: c.values }),
        }
        .to_json()
    }

    fn meters(&self, source: &str) -> String {
        let comp = self.comp.lock().unwrap()[index(source)].is_some();
        Meters { spectrum: Some(self.tap.analyze(RATE)), comp: comp.then(|| *self.meters.lock().unwrap()) }.to_json()
    }

    fn set(&self, source: &str, kind: Kind, values: &[(String, f32)]) -> bool {
        fn apply(params: &[Param], target: &mut [f32], values: &[(String, f32)]) {
            for (key, value) in values {
                if let Some(i) = params.iter().position(|p| p.key == key) {
                    target[i] = params[i].sanitize(*value);
                }
            }
        }
        match kind {
            Kind::Eq => apply(&EQ, &mut self.eq.lock().unwrap().values, values),
            Kind::Comp => match &mut self.comp.lock().unwrap()[index(source)] {
                Some(comp) => apply(&COMP, &mut comp.values, values),
                None => return false,
            },
        }
        true
    }

    fn enable(&self, source: &str, kind: Kind, on: bool) -> bool {
        match kind {
            Kind::Eq => self.eq.lock().unwrap().on = on,
            Kind::Comp => {
                if let Some(comp) = &mut self.comp.lock().unwrap()[index(source)] {
                    comp.on = on;
                }
            }
        }
        true
    }

    fn add(&self, source: &str, _: Kind) -> bool {
        self.comp.lock().unwrap()[index(source)] = Some(Filter { on: true, values: defaults(&COMP) });
        true
    }
}

fn main() {
    let page = std::env::args().nth(1).map_or("<p>no panel given</p>".into(), |path| {
        std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path}: {error}"))
    });
    let demo = Arc::new(Demo {
        eq: Mutex::new(Filter { on: true, values: [80.0, 14_000.0, 170.0, 3.0, 0.9, 850.0, -4.5, 1.4, 5_200.0, 4.0, 0.8] }),
        comp: Mutex::new([Some(Filter { on: true, values: [-26.0, 4.0, 12.0, 10.0, 180.0, 6.0] }), None]),
        tap: Tap::default(),
        meters: Mutex::new(CompMeters { input: -120.0, output: -120.0, reduction: 0.0 }),
    });
    let server = Server::start(demo.clone(), page.leak()).expect("no free port");
    println!("http://127.0.0.1:{}", server.port());

    let mut eq = Eq::new(RATE, demo.eq.lock().unwrap().values);
    let mut comp = Compressor::new(RATE, defaults(&COMP));
    let (mut noise, mut seed, mut time) = (0f32, 1u32, 0f32);
    loop {
        let mut sound: Vec<f32> = (0..BLOCK)
            .map(|_| {
                time += 1.0 / RATE;
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                noise = 0.93 * noise + 0.07 * (seed as f32 / u32::MAX as f32 * 2.0 - 1.0);
                let voice: f32 = (1..24)
                    .map(|n| (time * 825.0 * n as f32 + (time * 5.0).sin()).sin() / (n as f32).powf(1.3))
                    .sum();
                let loudness = (time * 1.9).sin().abs().powf(1.5) * (0.7 + 0.3 * (time * 13.0).sin());
                (voice * 0.18 + noise * 0.9) * loudness
            })
            .collect();
        let (on, values) = { let eq = demo.eq.lock().unwrap(); (eq.on, eq.values) };
        if on {
            eq.process(&mut [&mut sound], values);
        }
        demo.tap.write(&[&mut sound]);
        let settings = demo.comp.lock().unwrap()[0].as_ref().filter(|c| c.on).map(|c| c.values);
        if let Some(values) = settings {
            *demo.meters.lock().unwrap() = comp.process(&mut [&mut sound], values);
        }
        std::thread::sleep(Duration::from_secs_f32(BLOCK as f32 / RATE));
    }
}
