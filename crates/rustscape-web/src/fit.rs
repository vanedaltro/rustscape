//! Fits of parameters to measurements, which a build with the feature `fit` has.
//!
//! The question is the file that `rustscape fit` reads, and its tables are files that the
//! page has given to the engine. A fit goes on in steps, between which the page hears
//! somebody who wants to end it. The answer is that of the command line.

use std::collections::BTreeMap;

use rustscape::Diagnostic;
use rustscape::analysis::FitOptions;
use rustscape::session::{
    AnswerFormat, CompileOptions, FitQuestion, FitSearch, FitTexts, FittedSeries, MeasuredTable,
    Options, Outcome,
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::engine::{Engine, Plan};
use crate::names::names;
use crate::reply;

/// The most measured values of a question. A page has one thread and little memory.
const MOST: usize = 100_000;

/// What the page can do with a question.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Act {
    /// What a question can name, as for one about designs.
    Names,
    /// Says how the tables of the question are understood, in the form of
    /// `rustscape fit --preview --format json`. Each column also has a `key`, which names
    /// it in a question. Needs no model.
    Tables,
    /// Looks for mistakes in each line. The answer has a list `vary`, and for each trial
    /// its `columns` and what is wrong with the rest, as texts or nothing.
    Check,
    /// Begins a fit. The answer has the measured values and what the model computes with
    /// the values of its text. If it fails with them, `failed` says why.
    Begin,
    /// Computes all runs once more. The answer has the field `done`.
    Advance,
    /// Ends the fit with the best parameters so far. The answer has them as `values` in the
    /// units that the text has.
    Finish,
    /// Forgets the fit.
    Drop,
}

/// A request about a fit. As that of a question about a run, it is no enum with fields.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Action {
    act: Act,
    /// The plan of a run, which has the model.
    plan: Option<Box<Plan>>,
    /// The file with the question.
    #[serde(default)]
    question: String,
}

/// A fit that was begun.
#[derive(Debug)]
pub struct Fitting {
    question: FitQuestion,
    search: FitSearch,
    /// The units that the text has for parameters of its parts, by their full names.
    /// Answers have those of the declarations.
    written: BTreeMap<String, String>,
}

fn invalid(text: &str) -> rustscape::session::Error {
    Diagnostic::error("invalid-request", text).into()
}

/// What is wrong, with what helps.
fn said(own: &rustscape::session::Error) -> String {
    let help = own.messages().iter().find_map(|own| own.help.as_deref());
    help.map_or_else(|| own.message().to_owned(), |help| format!("{}; {help}", own.message()))
}

impl Engine {
    pub(crate) fn fit(&mut self, action: Action) -> Outcome<Value> {
        let Action { act, plan, question } = action;
        let mut texts = FitTexts::default();
        if matches!(act, Act::Tables | Act::Check | Act::Begin) {
            texts.read(&question)?;
        }
        match (act, plan) {
            (Act::Tables, _) => {
                let tables = texts.trials.iter().map(|own| {
                    let bytes = self.table_of(&own.file)?;
                    let table = MeasuredTable::read(&own.file, &bytes, &own.reading)?;
                    let mut answer = table.to_json();
                    for (k, column) in table.columns.iter().enumerate() {
                        let is_it = table.column(&column.name).is_ok_and(|own| own == k);
                        let key =
                            if is_it { column.name.clone() } else { format!("column {}", k + 1) };
                        answer["columns"][k]["key"] = key.into();
                    }
                    Ok(answer)
                });
                let tables = tables.map(|own: Outcome<Value>| {
                    own.unwrap_or_else(|error| json!({"trouble": said(&error)}))
                });
                Ok(json!({"ok": true, "tables": tables.collect::<Vec<_>>()}))
            }
            (Act::Names, Some(plan)) => {
                let (_, model) = self.model(&plan.text, &plan.files, &[], &[])?;
                names(&model)
            }
            (Act::Check, Some(plan)) => {
                let (_, model) = self.model(&plan.text, &plan.files, &plan.parameters, &[])?;
                let run = Options { energy: false, ..plan.options()? };
                let mut load = |file: &str| self.table_of(file);
                let found = texts.check(&model, &CompileOptions::default(), &run, &mut load)?;
                let list = |all: &[Option<rustscape::session::Error>]| -> Value {
                    all.iter().map(|own| own.as_ref().map(said)).collect()
                };
                let trials = found.trials.iter().map(|own| {
                    json!({"columns": list(&own.columns), "rest": own.rest.as_ref().map(said)})
                });
                Ok(json!({
                    "ok": true,
                    "vary": list(&found.vary),
                    "trials": trials.collect::<Vec<_>>()
                }))
            }
            (Act::Begin, Some(plan)) => self.begin_fit(&plan, &texts),
            (Act::Advance, _) => self.advance_fit(false),
            (Act::Finish, _) => self.advance_fit(true),
            (Act::Drop, _) => {
                self.fitting = None;
                Ok(json!({"ok": true}))
            }
            _ => Err(invalid("a fit needs the plan of a run")),
        }
    }

    /// The bytes of a table that the page has given.
    fn table_of(&self, file: &str) -> Outcome<Vec<u8>> {
        let own = self.files.iter().find(|own| own.0 == file).map(|own| own.1.to_vec());
        own.ok_or_else(|| {
            let text = format!("the table `{file}` is not open");
            Diagnostic::error("invalid-request", text).into()
        })
    }

    fn begin_fit(&mut self, plan: &Plan, texts: &FitTexts) -> Outcome<Value> {
        self.fitting = None;
        let (_, model) = self.model(&plan.text, &plan.files, &plan.parameters, &[])?;
        let written = self.written_units(&plan.text, &plan.files, model.name());
        let run = Options { energy: false, ..plan.options()? };
        let mut load = |file: &str| self.table_of(file);
        let question =
            texts.question(&model, &CompileOptions::default(), &run, false, &mut load)?;
        let all = question.trials().iter().flat_map(|own| &own.series);
        let count: usize = all.map(|own| own.points.len()).sum();
        if count > MOST {
            let text = format!("these are {count} measured values, and a page takes {MOST}");
            let help = "save the question, and use `rustscape fit MODEL --problem FILE`, which has \
                        no such limit, or measure less often";
            return Err(Diagnostic::error("too-large", text).help(help).into());
        }
        let search = question.search(&FitOptions::default())?;
        let mut failed = None;
        let series = question.trials().iter().enumerate().flat_map(|(k, trial)| {
            // This is the model as it is, wherever the search starts.
            let computed = question.compute(k, &[]).unwrap_or_else(|error| {
                failed.get_or_insert_with(|| format!("`{}`: {}", trial.name, said(&error)));
                Vec::new()
            });
            let mut computed = computed.into_iter();
            let all = trial.series.iter().map(move |own| {
                let points = own.points.iter();
                let times: Vec<f64> = points.clone().map(|own| own.time).collect();
                let measured: Vec<f64> =
                    points.clone().map(|point| own.show(point.measured)).collect();
                json!({
                    "trial": trial.name,
                    "name": own.variable,
                    "unit": own.unit(),
                    "times": times,
                    "measured": measured,
                    "used": points.map(|own| &own.used.name()[..1]).collect::<String>(),
                    "before": computed.next().map(|found| shown(own, &found))
                })
            });
            all.collect::<Vec<_>>()
        });
        let series: Vec<Value> = series.collect();
        let answer =
            json!({"ok": true, "units": question.units(), "series": series, "failed": failed});
        self.fitting = Some(Fitting { question, search, written });
        Ok(answer)
    }

    fn advance_fit(&mut self, finish: bool) -> Outcome<Value> {
        // After an error or the end, its memory is needed for others.
        let mut own = self.fitting.take().ok_or_else(|| invalid("no fit was begun yet"))?;
        if !finish && own.search.advance()? {
            let progress = own.search.progress();
            let values = progress.values.iter().enumerate();
            let values: Vec<f64> =
                values.map(|(k, value)| own.question.parameter(k, *value)).collect();
            self.fitting = Some(own);
            return Ok(json!({
                "ok": true,
                "done": false,
                "evaluations": progress.evaluations,
                "sum": progress.sum_of_squares,
                "now": values
            }));
        }
        let Fitting { question, search, written } = own;
        let options = FitOptions::default();
        let found = question.found(search.finish()?, options.confidence);
        let after = question.trials().iter().zip(&found.trials).flat_map(|(trial, found)| {
            let all = trial.series.iter().enumerate();
            all.map(|(k, own)| found.get(k).map(|found| shown(own, found))).collect::<Vec<_>>()
        });
        let series = question.trials().iter().zip(&found.trials);
        let patterns = series.flat_map(|(trial, found)| {
            (0..trial.series.len()).map(|k| found.get(k).is_some_and(|own| own.pattern.is_some()))
        });
        let patterns: Vec<bool> = patterns.collect();
        let units = question.units();
        let values = found.fit.parameters.iter().zip(&units).enumerate().map(|(k, (own, unit))| {
            let there = written.get(&own.name).and_then(|unit| {
                let value = question.parameter_in(k, own.value, unit).ok()?;
                Some((value, unit))
            });
            let (value, unit) = there.unwrap_or((question.parameter(k, own.value), unit));
            json!({"name": own.name, "value": value, "unit": unit})
        });
        Ok(json!({
            "ok": true,
            "done": true,
            "values": values.collect::<Vec<_>>(),
            "patterns": patterns,
            "after": after.collect::<Vec<_>>(),
            "text": question.write(&found, AnswerFormat::Text),
            "answer": question.write(&found, AnswerFormat::Json),
            "messages": reply::messages(&found.notes)
        }))
    }
}

/// The computed values in the unit of the answer.
fn shown(series: &rustscape::session::FitSeries, found: &FittedSeries) -> Vec<Option<f64>> {
    found.computed.iter().map(|own| own.map(|own| series.show(own))).collect()
}
