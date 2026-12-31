//! What the engine says about tests, read by hand: derived readers would take more room in
//! the program for the page than all of the view.

use serde_json::Value;

use crate::engine::Message;

/// How a test ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Passed,
    Failed,
    Broken,
}

impl Status {
    fn read(own: &Value) -> Self {
        match own.as_str() {
            Some("passed") => Self::Passed,
            Some("failed") => Self::Failed,
            _ => Self::Broken,
        }
    }

    /// The word for it.
    pub fn said(self) -> &'static str {
        match self {
            Self::Passed => "passed",
            Self::Failed => "failed",
            Self::Broken => "could not run",
        }
    }
}

/// A place in a file with tests.
pub type Spot = (u32, u32);

/// One run of a test, with its case if it has several.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Test {
    pub path: String,
    /// Its name and that of the case, as in the report.
    pub title: String,
    pub spot: Spot,
    /// The number of the test in its file.
    pub number: u64,
    pub case: Option<u64>,
    /// The file with its stored curves, if it has some.
    pub stored: Option<String>,
}

/// A file with tests.
#[derive(Clone, Debug, Default)]
pub struct Listed {
    pub path: String,
    pub tests: Vec<Test>,
    /// Why it cannot be read.
    pub messages: Vec<Message>,
    /// The lines of the report that belong to no test.
    pub text: String,
}

/// Something that a test looked at.
#[derive(Clone, Debug, Default)]
pub struct Check {
    pub spot: Spot,
    pub is_good: bool,
    /// Whether it is about a curve that can be shown.
    pub has_curve: bool,
    /// Whether that is compared with a stored one.
    pub is_stored: bool,
    pub message: String,
}

/// What came out of a test.
#[derive(Clone, Debug)]
pub struct Answer {
    pub status: Status,
    pub checks: Vec<Check>,
    pub messages: Vec<Message>,
    pub text: String,
}

/// A curve as times and values. What is not finite is none.
pub type Line = (Vec<f64>, Vec<f64>);

/// The curve of a check.
#[derive(Clone, Debug, Default)]
pub struct Curve {
    pub name: String,
    pub unit: String,
    /// Whether the limits are times, and not values.
    pub is_time: bool,
    pub level: Option<f64>,
    pub limits: [Option<f64>; 2],
    /// The time and the value that were measured.
    pub point: Option<(f64, f64)>,
    pub is_good: bool,
    pub run: Line,
    pub stored: Option<Line>,
    /// How far a value and a time may be from the stored curve.
    pub near: (f64, f64),
    /// Where the difference was first too large, and where it was the largest: the time,
    /// the stored value and the other one.
    pub first: Option<[f64; 3]>,
    pub largest: Option<[f64; 3]>,
}

fn text(own: &Value) -> String {
    own.as_str().unwrap_or_default().to_owned()
}

fn list(own: &Value) -> &[Value] {
    own.as_array().map_or(&[], Vec::as_slice)
}

fn number(own: &Value) -> u32 {
    own.as_u64().and_then(|own| u32::try_from(own).ok()).unwrap_or(1)
}

fn spot(own: &Value) -> Spot {
    (number(&own["line"]), number(&own["column"]))
}

pub fn messages(own: &Value) -> Vec<Message> {
    serde_json::from_value(own["messages"].clone()).unwrap_or_default()
}

/// The files of the answer to `open`.
pub fn files(answer: &Value) -> Vec<Listed> {
    let mut files = Vec::new();
    for own in list(&answer["files"]) {
        let path = text(&own["path"]);
        let mut tests = Vec::new();
        for (number, own) in (0..).zip(list(&own["tests"])) {
            let mut add = |mut title: String, case: Option<u64>, stored: &Value| {
                // `a / b` can be a test, or the case `b` of the test `a`.
                if tests.iter().any(|own: &Test| own.title == title) {
                    title = format!("{title} (line {})", spot(own).0);
                }
                let stored = stored.as_str().map(str::to_owned);
                tests.push(Test {
                    path: path.clone(),
                    title,
                    spot: spot(own),
                    number,
                    case,
                    stored,
                });
            };
            let (name, cases) = (text(&own["name"]), list(&own["cases"]));
            for (at, case) in (0..).zip(cases) {
                let title = format!("{name} / {}", text(&case["name"]));
                add(title, Some(at), &case["stored"]);
            }
            if cases.is_empty() {
                add(name, None, &own["stored"]);
            }
        }
        files.push(Listed { path, tests, messages: messages(own), text: text(&own["text"]) });
    }
    files
}

impl Answer {
    pub fn read(own: &Value) -> Self {
        let mut checks = Vec::new();
        for own in list(&own["checks"]) {
            let kind = own["kind"].as_str();
            checks.push(Check {
                spot: spot(own),
                is_good: own["status"] == "passed",
                has_curve: kind != Some("error"),
                is_stored: kind == Some("curve"),
                message: text(&own["message"]),
            });
        }
        let status = Status::read(&own["status"]);
        Self { status, checks, messages: messages(own), text: text(&own["text"]) }
    }

    /// That of a test in which the engine ended.
    pub fn broken(test: &Test, why: &str) -> Self {
        let lines = format!("ERROR {}:{}: {}\n      {why}\n", test.path, test.spot.0, test.title);
        Self { status: Status::Broken, checks: Vec::new(), messages: Vec::new(), text: lines }
    }
}

impl Curve {
    pub fn read(own: &Value) -> Self {
        let values = |own: &Value| -> Vec<f64> {
            list(own).iter().map(|own| own.as_f64().unwrap_or(f64::NAN)).collect()
        };
        let line = |own: &Value| (values(&own["times"]), values(&own["values"]));
        let pair = |own: &Value| own[0].as_f64().zip(own[1].as_f64());
        let three = |own: &Value| values(own).try_into().ok();
        Self {
            name: text(&own["check"]["text"]),
            unit: text(&own["unit"]),
            is_time: own["axis"] == "time",
            level: own["level"].as_f64(),
            limits: [own["limits"][0].as_f64(), own["limits"][1].as_f64()],
            point: pair(&own["point"]),
            is_good: own["check"]["status"] == "passed",
            run: line(&own["run"]),
            stored: own["stored"].is_object().then(|| line(&own["stored"])),
            near: pair(&own["near"]).unwrap_or_default(),
            first: three(&own["first"]),
            largest: three(&own["largest"]),
        }
    }
}
