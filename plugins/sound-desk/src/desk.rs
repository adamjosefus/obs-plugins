//! Connects the panel server to OBS.

use crate::filters::{comp, eq, id_of, name_of};
use crate::source::Source;
use crate::text::is_czech;
use obs_sys::*;
use sound_desk_dsp::{COMP, EQ, Param};
use sound_desk_server::{Desk, Filter, Kind, Meters, State};
use std::ffi::CString;
use std::ptr;
use std::sync::atomic::Ordering::Relaxed;

pub struct ObsDesk;

impl Desk for ObsDesk {
    fn state(&self, source: &str) -> String {
        let mut sources: Vec<(Source, String)> =
            Source::all_with_sound().into_iter().map(|s| { let name = s.name(); (s, name) }).collect();
        sources.sort_by_cached_key(|(_, name)| name.to_lowercase());

        // The wanted source, else one that already uses us, else any.
        let ours = |s: &Source| s.filter(Kind::Eq).is_some() || s.filter(Kind::Comp).is_some();
        let chosen = sources
            .iter()
            .find(|(s, _)| s.id() == source)
            .or_else(|| sources.iter().find(|(s, _)| ours(s)))
            .or(sources.first())
            .map(|(s, _)| s);

        let eq_filter = chosen.and_then(|s| s.filter(Kind::Eq));
        let comp_filter = chosen.and_then(|s| s.filter(Kind::Comp));
        let eq_data = eq_filter.as_ref().and_then(|f| Some((f, eq(f)?)));
        let comp_data = comp_filter.as_ref().and_then(|f| Some((f, comp(f)?)));
        State {
            czech: is_czech(),
            rate: eq_data.map_or(48_000.0, |(_, data)| data.rate),
            source: chosen.map(Source::id).unwrap_or_default(),
            eq: eq_data.map(|(f, data)| Filter { on: f.enabled(), values: data.values.get() }),
            comp: comp_data.map(|(f, data)| Filter { on: f.enabled(), values: data.values.get() }),
            sources: sources.iter().map(|(s, name)| (s.id(), name.clone())).collect(),
        }
        .to_json()
    }

    fn meters(&self, source: &str) -> String {
        let Some(source) = Source::by_id(source) else { return Meters::default().to_json() };
        let eq_filter = source.filter(Kind::Eq);
        let comp_filter = source.filter(Kind::Comp);
        Meters {
            spectrum: eq_filter
                .as_ref()
                .and_then(eq)
                .filter(|data| data.pulse.alive(data.tap.written()))
                .map(|data| data.tap.analyze(data.rate)),
            comp: comp_filter
                .as_ref()
                .and_then(comp)
                .filter(|data| data.pulse.alive(data.blocks.load(Relaxed)))
                .map(|data| data.meters()),
        }
        .to_json()
    }

    fn set(&self, source: &str, kind: Kind, values: &[(String, f32)]) -> bool {
        let Some(filter) = Source::by_id(source).and_then(|s| s.filter(kind)) else { return false };
        let params: &[Param] = match kind {
            Kind::Eq => &EQ,
            Kind::Comp => &COMP,
        };
        unsafe {
            let settings = obs_data_create();
            for (name, value) in values {
                let param = params.iter().find(|p| p.key == name);
                if let (Some(param), Ok(key)) = (param, CString::new(name.as_str())) {
                    obs_data_set_double(settings, key.as_ptr(), f64::from(param.sanitize(*value)));
                }
            }
            // Goes through OBS, so the change is saved with the scene collection.
            obs_source_update(filter.as_ptr(), settings);
            obs_data_release(settings);
        }
        true
    }

    fn enable(&self, source: &str, kind: Kind, on: bool) -> bool {
        let filter = Source::by_id(source).and_then(|s| s.filter(kind));
        if let Some(filter) = &filter {
            unsafe { obs_source_set_enabled(filter.as_ptr(), on) };
        }
        filter.is_some()
    }

    fn add(&self, source: &str, kind: Kind) -> bool {
        let Some(source) = Source::by_id(source) else { return false };
        if source.filter(kind).is_some() {
            return true;
        }
        unsafe {
            let (id, name) = (id_of(kind).as_ptr(), name_of(kind).as_ptr());
            let filter = Source::from_owned(obs_source_create(id, name, ptr::null_mut(), ptr::null_mut()));
            if let Some(filter) = &filter {
                obs_source_filter_add(source.as_ptr(), filter.as_ptr());
            }
            filter.is_some()
        }
    }
}
