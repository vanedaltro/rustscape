//! Models that show how a package is used, with results that they must have.
//!
//! Two kinds of lines in the comment below the header of a component say how
//! long it runs and what comes out:
//!
//! ```text
//! % Run: 20 ms
//! % Expect: meter.V = 3.30 V
//! ```

use rustscape_compile::{Options, compile};
use rustscape_ir::{Diagnostic, Origin};
use rustscape_lang::model::{Listing, Project};
use rustscape_lang::syntax::ast::{Comment, Component, Definition};
use rustscape_solve::{Settings, Simulator};
use rustscape_units::{Registry, Temperature, Unit};

const RUN: &str = "Run:";
const EXPECT: &str = "Expect:";

/// A value that a variable must have at the end.
#[derive(Debug, Clone, PartialEq)]
struct Expected {
    variable: String,
    /// The number as it was written. Its last digit says how exact it is.
    number: String,
    unit: String,
    origin: Origin,
}

/// An example and what must come out of it.
#[derive(Debug, Clone)]
pub struct Example<'p> {
    pub name: &'p str,
    pub title: String,
    /// The text of the file without the lines about the run.
    pub text: String,
    pub duration: String,
    seconds: f64,
    origin: Origin,
    expected: Vec<Expected>,
}

fn failed(origin: &Origin, message: impl Into<String>, label: &str) -> Diagnostic {
    Diagnostic::error("failed-example", message).at(origin, label)
}

/// A number and a unit.
fn quantity(text: &str) -> (&str, &str) {
    let (number, unit) = text.trim().split_once(' ').unwrap_or((text.trim(), ""));
    (number, unit.trim())
}

/// Half of one in the last digit of a number as it is written.
fn half_digit(number: &str) -> f64 {
    let (digits, exponent) = number.split_once(['e', 'E']).unwrap_or((number, "0"));
    let decimals = digits.split_once('.').map_or(0, |(_, decimals)| decimals.len());
    let exponent = exponent.parse::<i32>().unwrap_or(0);
    // Results exactly in the middle may be rounded either way.
    0.500_001 * 10.0_f64.powi(exponent.saturating_sub(i32::try_from(decimals).unwrap_or(0)))
}

fn unit(text: &str) -> Result<Unit, String> {
    let text = if text.is_empty() { "1" } else { text };
    Registry::standard().parse(text).map_err(|error| error.to_string())
}

/// A finite number.
fn number(text: &str) -> Result<f64, String> {
    let value = text.parse().ok().filter(|value: &f64| value.is_finite());
    value.ok_or_else(|| format!("`{text}` is not a number"))
}

impl<'p> Example<'p> {
    /// Reads the lines about the run.
    pub fn read(listing: Listing<'p>) -> Result<Self, Diagnostic> {
        let parse = listing.parse;
        let whole = Origin::Source { file: listing.path.into(), line: 1, column: 1 };
        let Some(Definition::Component(component)) = &listing.file.definition else {
            let text = format!("the example `{}` is not a component", listing.name);
            return Err(failed(&whole, text, "in this file"));
        };
        let origin = parse.origin(component.name.span);
        let (mut duration, mut expected) = (None, Vec::new());
        for comment in &component.description {
            let origin = parse.origin(comment.span);
            if let Some(text) = comment.text.strip_prefix(RUN) {
                let (value, own) = quantity(text);
                let seconds = number(value).and_then(|value| {
                    let own = unit(own)?;
                    let second = unit("s")?;
                    if !own.is_commensurate(&second) || value < 0.0 {
                        return Err("the duration must be a time such as `20 ms`".to_owned());
                    }
                    Ok(own.to_si(value, Temperature::Absolute))
                });
                let seconds = seconds.map_err(|why| failed(&origin, why, "in this line"))?;
                duration = Some((text.trim().to_owned(), seconds));
            } else if let Some(text) = comment.text.strip_prefix(EXPECT) {
                expected.push(Self::expected(text, origin)?);
            }
        }
        let needs = |what: &str| {
            let text = format!("the example `{}` does not say {what}", listing.name);
            failed(&origin, text, "the comment below this line should")
                .help("write `% Run: 20 ms` and `% Expect: meter.V = 3.30 V`")
        };
        let (duration, seconds) = duration.ok_or_else(|| needs("how long it runs"))?;
        if expected.is_empty() {
            return Err(needs("what comes out"));
        }
        let title = component.description.iter().find(|comment| !Self::is_about_run(comment));
        let title = title.map_or(&component.name.text, |comment| &comment.text).clone();
        let text = Self::text(listing, component);
        Ok(Self { name: listing.name, title, text, duration, seconds, origin, expected })
    }

    fn is_about_run(comment: &Comment) -> bool {
        [RUN, EXPECT].iter().any(|start| comment.text.starts_with(start))
    }

    fn expected(text: &str, origin: Origin) -> Result<Expected, Diagnostic> {
        let wrong = |why: String| failed(&origin, why, "in this line");
        let (variable, value) = text
            .split_once('=')
            .ok_or_else(|| wrong("a result needs `name = value`, such as `r.v = 3.30 V`".into()))?;
        let (own, own_unit) = quantity(value);
        number(own).map_err(wrong)?;
        unit(own_unit).map_err(wrong)?;
        let (variable, number) = (variable.trim().to_owned(), own.to_owned());
        Ok(Expected { variable, number, unit: own_unit.to_owned(), origin })
    }

    /// The text of the file without the lines about the run.
    fn text(listing: Listing, component: &Component) -> String {
        let text = listing.parse.text(listing.file.span);
        let about: Vec<&Comment> =
            component.description.iter().filter(|comment| Self::is_about_run(comment)).collect();
        let own = |line: &&str| {
            let line = line.trim_start().trim_start_matches(['%', '#']).trim();
            !about.iter().any(|comment| comment.text == line)
        };
        text.lines().filter(own).collect::<Vec<_>>().join("\n")
    }

    /// The results in words.
    pub fn results(&self) -> String {
        let texts = self.expected.iter().map(|expected| {
            let Expected { variable, number, unit, .. } = expected;
            format!("`{variable}` is {number} {unit}").trim_end().to_owned()
        });
        texts.collect::<Vec<_>>().join(" and ")
    }

    /// Builds the model, runs it and compares the results.
    pub fn run(&self, project: &Project) -> Vec<Diagnostic> {
        let run = || -> Result<Simulator, Vec<Diagnostic>> {
            let model = project.model(self.name, &[])?;
            let compiled = compile(&model, &Options::default())?;
            let settings = Settings { relative_tolerance: 1e-7, ..Settings::default() };
            let mut run = Simulator::new(compiled.into(), settings)?;
            run.advance(self.seconds)?;
            Ok(run)
        };
        let run = match run() {
            Ok(run) => run,
            Err(mut errors) => {
                let text = format!("the example `{}` does not run", self.name);
                errors.insert(0, failed(&self.origin, text, "see the next messages"));
                return errors;
            }
        };
        self.expected.iter().filter_map(|expected| self.compare(&run, expected).err()).collect()
    }

    fn compare(&self, run: &Simulator, expected: &Expected) -> Result<(), Diagnostic> {
        let Expected { variable, number: written, unit: own, origin } = expected;
        let wrong = |why: String| failed(origin, why, "expected here");
        let model = run.model().model();
        let found = run.value(variable).ok_or_else(|| {
            wrong(format!("the example `{}` has no variable `{variable}`", self.name))
        })?;
        let unit = unit(own).map_err(wrong)?;
        let declared = model.variable(variable).map(|id| &model.variables[id.index()].unit);
        if let Some(declared) = declared.filter(|declared| !declared.is_commensurate(&unit)) {
            return Err(wrong(format!("`{variable}` is in {declared}, not in {unit}")));
        }
        let zero = unit.to_si(0.0, Temperature::Absolute);
        let scale = unit.to_si(1.0, Temperature::Absolute) - zero;
        let found = (found - zero) / scale;
        let wanted = number(written).map_err(wrong)?;
        // The result must be what the written number is rounded from.
        if (found - wanted).abs() <= half_digit(written) {
            return Ok(());
        }
        let unit = if own.is_empty() { String::new() } else { format!(" {own}") };
        Err(wrong(format!(
            "`{variable}` is {found:.6}{unit} at the end of `{}`, not {written}{unit}",
            self.name
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_digit_says_how_exact_a_number_is() {
        for (number, half) in [("3.30", 0.005), ("12", 0.5), ("-1.5e-3", 5e-5), ("2e3", 500.0)] {
            assert!((half_digit(number) / half - 1.0).abs() < 1e-5, "{number}");
        }
    }
}
