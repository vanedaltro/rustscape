//! What somebody asks about a radio circuit, and the answers of the engine.
//!
//! All fields are as somebody wrote them. The engine reads them and says what is
//! wrong, so there is nothing here that could think otherwise.

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};

use crate::engine::{Message, Model};

/// No model has more waves than this. A link could.
pub const MOST_WAVES: usize = 8;

/// Which of the two questions is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Page {
    #[default]
    Ports,
    Spectrum,
}

/// A wave for an input.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wave<F = String> {
    pub input: String,
    pub mean: F,
    pub peak: F,
    pub frequency: F,
    pub phase: F,
}

/// Both questions, as they are kept with a model.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Question {
    pub page: Page,
    pub from: String,
    pub to: String,
    pub points: String,
    /// Whether the points are those of each decade.
    pub decade: bool,
    pub noise: bool,
    pub tones: [String; 2],
    pub harmonics: String,
    pub order: String,
    pub waves: Vec<Wave>,
    /// The variable whose spectrum is shown.
    pub variable: String,
    /// Whether only the frequencies beside the tones are shown.
    pub near: bool,
}

impl Default for Question {
    fn default() -> Self {
        Self {
            page: Page::Ports,
            from: "1 MHz".into(),
            to: "10 GHz".into(),
            points: "50".into(),
            decade: true,
            noise: false,
            tones: ["1 GHz".into(), String::new()],
            harmonics: String::new(),
            order: String::new(),
            waves: Vec::new(),
            variable: String::new(),
            near: false,
        }
    }
}

impl Question {
    /// Reads what [`Self::text`] made. Anything else is the usual question.
    pub fn read(text: &str) -> Self {
        let mut own: Self = serde_json::from_str(text).unwrap_or_default();
        own.waves.truncate(MOST_WAVES);
        own
    }

    /// The form in which it is kept, which is empty for the usual one.
    #[cfg(any(test, target_family = "wasm"))]
    pub fn text(&self) -> String {
        if *self == Self::default() {
            return String::new();
        }
        serde_json::to_string(self).unwrap_or_default()
    }

    /// The request for S-parameters.
    pub fn sweep(&self, model: &Model) -> Value {
        json!({"act": "sweep", "text": model.text, "files": model.files, "from": self.from,
            "to": self.to, "points": self.points, "decade": self.decade, "noise": self.noise})
    }

    /// The request for a state that repeats.
    pub fn find(&self, model: &Model) -> Value {
        let [first, second] = &self.tones;
        let second = Some(second).filter(|own| !own.trim().is_empty());
        let tones: Vec<&String> = std::iter::once(first).chain(second).collect();
        json!({"act": "find", "text": model.text, "files": model.files, "tones": tones,
            "harmonics": self.harmonics, "order": self.order, "drives": self.waves})
    }

    /// Whether another question has the same answer, however it is shown.
    pub fn is_same(&self, other: &Self, page: Page) -> bool {
        let model = Model::default();
        match page {
            Page::Ports => self.sweep(&model) == other.sweep(&model),
            Page::Spectrum => self.find(&model) == other.find(&model),
        }
    }
}

/// Numbers, of which JSON has only the finite ones.
fn numbers<'d, D: Deserializer<'d>>(from: D) -> Result<Vec<f64>, D::Error> {
    let all = Vec::<Option<f64>>::deserialize(from)?;
    Ok(all.into_iter().map(|own| own.unwrap_or(f64::NAN)).collect())
}

/// The inputs of a model.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Names {
    pub ok: bool,
    pub inputs: Vec<Known>,
    pub messages: Vec<Message>,
}

/// An input, or a variable that has a spectrum.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Known {
    pub name: String,
    pub unit: String,
    pub value: Option<f64>,
}

/// S-parameters.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Network {
    pub ok: bool,
    pub ports: Vec<String>,
    /// The reference impedances with their imaginary parts.
    pub references: Vec<(f64, f64)>,
    pub frequencies: Vec<f64>,
    pub elements: Vec<Element>,
    pub stability: Option<Stability>,
    pub noise: Option<Noise>,
    pub messages: Vec<Message>,
}

/// One of the S-parameters at all frequencies.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Element {
    pub to: usize,
    pub from: usize,
    /// The real parts and the imaginary parts.
    pub values: (Parts, Parts),
}

/// One part of complex numbers.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Parts(#[serde(deserialize_with = "numbers")] pub Vec<f64>);

/// How far a circuit with two ports is from oscillating, and the gains that this
/// allows, in decibels.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Stability {
    #[serde(deserialize_with = "numbers")]
    pub k: Vec<f64>,
    #[serde(deserialize_with = "numbers")]
    pub mu: Vec<f64>,
    #[serde(deserialize_with = "numbers")]
    pub available: Vec<f64>,
    #[serde(deserialize_with = "numbers")]
    pub stable: Vec<f64>,
}

/// Noise figures in decibels.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Noise {
    #[serde(deserialize_with = "numbers")]
    pub figure: Vec<f64>,
    #[serde(deserialize_with = "numbers")]
    pub least: Vec<f64>,
}

/// A state that repeats.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct State {
    pub ok: bool,
    pub tones: Vec<f64>,
    /// How many frequencies it has.
    pub kept: usize,
    pub names: Vec<Known>,
    /// The highest harmonics as a part of the largest amplitude.
    pub highest: Option<f64>,
    pub messages: Vec<Message>,
}

/// The spectrum of a variable in SI units.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Spectrum {
    pub ok: bool,
    pub name: String,
    pub unit: String,
    pub lines: Vec<Line>,
    pub messages: Vec<Message>,
}

/// A frequency `a f1 + b f2` with the real and the imaginary part of its peak.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct Line(pub i32, pub i32, pub f64, pub f64, pub f64);

/// Lines that are smaller than this part of the largest are not shown. They say how
/// well the equations were solved, and nothing about the circuit.
const LEAST: f64 = 1e-8;

impl Spectrum {
    /// Leaves out what is too small to be seen.
    pub fn leave_out(&mut self) {
        let most = self.lines.iter().map(Line::peak).fold(0.0, f64::max);
        self.lines.retain(|own| own.peak() > LEAST * most);
    }

    /// The number of the largest line besides the mean.
    pub fn largest(&self) -> usize {
        let all = self.lines.iter().enumerate().filter(|own| own.1.2 != 0.0);
        all.max_by(|a, b| a.1.peak().total_cmp(&b.1.peak())).map_or(0, |own| own.0)
    }
}

impl Line {
    pub fn peak(&self) -> f64 {
        self.3.hypot(self.4)
    }

    /// The phase in degrees. The mean has none.
    pub fn phase(&self) -> Option<f64> {
        (self.2 != 0.0 && self.peak() > 0.0).then(|| self.4.atan2(self.3).to_degrees())
    }

    /// The product as the command line writes it.
    pub fn product(&self, tones: usize) -> String {
        if tones > 1 { format!("{},{}", self.0, self.1) } else { self.0.to_string() }
    }
}

impl Element {
    /// The usual name, such as `S21`.
    pub fn name(&self, ports: usize) -> String {
        if ports > 9 {
            format!("S{},{}", self.to, self.from)
        } else {
            format!("S{}{}", self.to, self.from)
        }
    }

    /// Whether it is the reflection at a port.
    pub fn is_reflection(&self) -> bool {
        self.to == self.from
    }

    pub fn at(&self, row: usize) -> (f64, f64) {
        let of = |own: &Parts| own.0.get(row).copied().unwrap_or(f64::NAN);
        (of(&self.values.0), of(&self.values.1))
    }

    /// Its size in decibels at each frequency.
    pub fn decibels(&self) -> Vec<f64> {
        let all = self.values.0.0.iter().zip(&self.values.1.0);
        all.map(|(re, im)| decibels(re.hypot(*im))).collect()
    }

    /// Its phase in degrees at each frequency.
    pub fn phases(&self) -> Vec<f64> {
        let all = self.values.0.0.iter().zip(&self.values.1.0);
        all.map(|(re, im)| im.atan2(*re).to_degrees()).collect()
    }
}

impl Network {
    /// The row at which the first port reflects the least.
    pub fn best(&self) -> usize {
        let Some(own) = self.elements.first() else { return 0 };
        let all = own.decibels().into_iter().enumerate().filter(|own| !own.1.is_nan());
        all.min_by(|a, b| a.1.total_cmp(&b.1)).map_or(0, |own| own.0)
    }

    /// Why there is no noise figure, if somebody wanted one.
    pub fn lacks_noise(&self, wanted: bool) -> Option<String> {
        let count = self.ports.len();
        (wanted && self.noise.is_none() && count != 2)
            .then(|| format!("A noise figure needs two ports, and this circuit has {count}."))
    }
}

/// The size of a wave in decibels.
pub fn decibels(size: f64) -> f64 {
    20.0 * size.log10()
}

/// A frequency with the unit that suits it.
pub fn hertz(value: f64) -> String {
    let (size, unit) = scale(value);
    let text = format!("{:.6}", value / size);
    format!("{} {unit}", text.trim_end_matches('0').trim_end_matches('.'))
}

/// A unit for frequencies up to a value, with its size.
pub fn scale(value: f64) -> (f64, &'static str) {
    let all = [(1e12, "THz"), (1e9, "GHz"), (1e6, "MHz"), (1e3, "kHz")];
    all.into_iter().find(|own| value.abs() >= own.0).unwrap_or((1.0, "Hz"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_another_question_is_kept() {
        assert_eq!(Question::default().text(), "");
        assert_eq!(Question::read(""), Question::default());
        assert_eq!(Question::read("[1, 2]"), Question::default());
        let mut own = Question { from: "2 GHz".into(), ..Question::default() };
        own.waves = vec![Wave { input: "u".into(), peak: "1".into(), ..Wave::default() }; 3];
        assert_eq!(Question::read(&own.text()), own);
        own.waves.resize(100, Wave::default());
        assert_eq!(Question::read(&own.text()).waves.len(), MOST_WAVES);
        // What only one of them asks does not change the other one.
        let other = Question { harmonics: "3".into(), ..own.clone() };
        assert!(own.is_same(&other, Page::Ports) && !own.is_same(&other, Page::Spectrum));
    }

    #[test]
    fn frequencies_are_written_as_people_say_them() {
        let cases = [(2.4e9, "2.4 GHz"), (0.0, "0 Hz"), (137_832_220.0, "137.83222 MHz")];
        for (value, text) in cases {
            assert_eq!(hertz(value), text);
        }
        assert_eq!(hertz(1000.0), "1 kHz");
        assert_eq!(hertz(1e10), "10 GHz");
    }

    #[test]
    fn numbers_that_json_lacks_are_none() {
        let text = r#"{"ok": true, "stability": {"k": [null, 1], "mu": [1, 2],
            "available": [null, 0], "stable": [3, 4]}, "noise": null}"#;
        let own: Network = serde_json::from_str(text).unwrap();
        let own = own.stability.unwrap();
        assert!(own.k[0].is_nan() && own.k[1] == 1.0 && own.available[0].is_nan());
    }

    #[test]
    fn a_noise_figure_that_is_missing_has_a_reason() {
        let ports = |count: usize| Network { ports: vec!["p".into(); count], ..Network::default() };
        let said = "A noise figure needs two ports, and this circuit has 1.";
        assert_eq!(ports(1).lacks_noise(true).as_deref(), Some(said));
        assert_eq!((ports(4).lacks_noise(false), ports(2).lacks_noise(true)), (None, None));
    }
}
