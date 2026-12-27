//! What the panel gets to see, written as JSON.

use sound_desk_dsp::{BANDS, COMP, CompMeters, CompValues, EQ, EqValues, Param, Scale};

pub struct Filter<Values> {
    pub on: bool,
    pub values: Values,
}

pub struct State {
    pub czech: bool,
    pub rate: f32,
    /// Id and name.
    pub sources: Vec<(String, String)>,
    /// Id of the source the filters below belong to. Empty when there is none.
    pub source: String,
    pub eq: Option<Filter<EqValues>>,
    pub comp: Option<Filter<CompValues>>,
}

impl State {
    pub fn to_json(&self) -> String {
        let sources: Vec<String> = self
            .sources
            .iter()
            .map(|(id, name)| format!("{{\"id\":{},\"name\":{}}}", json_string(id), json_string(name)))
            .collect();
        format!(
            "{{\"czech\":{},\"rate\":{},\"sources\":[{}],\"source\":{},\"eq\":{},\"comp\":{}}}",
            self.czech,
            self.rate,
            sources.join(","),
            json_string(&self.source),
            filter_json(&EQ, self.eq.as_ref().map(|f| (f.on, &f.values[..]))),
            filter_json(&COMP, self.comp.as_ref().map(|f| (f.on, &f.values[..]))),
        )
    }
}

fn filter_json(params: &[Param], filter: Option<(bool, &[f32])>) -> String {
    let Some((on, values)) = filter else { return "null".into() };
    let params: Vec<String> = params
        .iter()
        .zip(values)
        .map(|(p, value)| {
            let log = p.scale == Scale::Log;
            format!("\"{}\":{{\"value\":{value},\"min\":{},\"max\":{},\"log\":{log}}}", p.key, p.min, p.max)
        })
        .collect();
    format!("{{\"on\":{on},\"params\":{{{}}}}}", params.join(","))
}

#[derive(Default)]
pub struct Meters {
    pub spectrum: Option<[f32; BANDS]>,
    pub comp: Option<CompMeters>,
}

impl Meters {
    pub fn to_json(&self) -> String {
        let spectrum = self.spectrum.map_or("null".into(), |bands| {
            let bands: Vec<String> = bands.iter().map(|b| format!("{b:.1}")).collect();
            format!("[{}]", bands.join(","))
        });
        let comp = self.comp.map_or("null".into(), |m| {
            format!("{{\"input\":{:.1},\"output\":{:.1},\"reduction\":{:.2}}}", m.input, m.output, m.reduction)
        });
        format!("{{\"spectrum\":{spectrum},\"comp\":{comp}}}")
    }
}

pub fn json_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
