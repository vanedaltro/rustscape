//! Searches for the best design, which a build with the feature `analyses` has.
//!
//! The page has one thread, so a search goes on in steps between which the engine
//! answers. How long a step takes is for the page to say, which has a clock.

use rustscape::session::{
    AnswerFormat, DesignQuestion, DesignSearch, DesignStudy, DesignTexts, OptimiseOptions, Options,
    Outcome, SearchStep,
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::editor::Files;
use crate::engine::{Engine, Plan};
use crate::names::names;

/// What the page can ask about designs.
#[derive(Debug, Deserialize)]
#[serde(tag = "act", rename_all = "lowercase", deny_unknown_fields)]
pub enum Action {
    /// What a question about a model can name: its `parameters` with their values,
    /// `inputs` and `variables`. Parameters that are `built` decide the shape of
    /// the model and cannot have a range.
    Names {
        text: String,
        #[serde(default)]
        files: Files,
    },
    /// Looks for mistakes in each line of a question. The answer has the lists
    /// `vary`, `goals`, `limits` and `cases` with a text, or nothing, for each line.
    Check {
        text: String,
        #[serde(default)]
        files: Files,
        problem: Lines,
    },
    /// Begins a search. `problem` is a file as the command line reads it, and the
    /// plan is that of a run.
    Begin {
        plan: Box<Plan>,
        problem: String,
        /// How many runs at the same time, or zero for one on each processor.
        #[serde(default)]
        threads: usize,
    },
    /// Goes on for about so many runs, or to the end. With `finish`, the search
    /// ends with the best design so far.
    Advance {
        runs: usize,
        #[serde(default)]
        finish: bool,
    },
    /// Forgets the search.
    Drop,
}

/// The lines of a question, as in a file.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Lines {
    vary: Vec<Value>,
    goals: Vec<Value>,
    limits: Vec<Value>,
    cases: Vec<Value>,
}

/// A search that was begun.
pub struct Search {
    question: DesignQuestion,
    search: DesignSearch,
}

impl std::fmt::Debug for Search {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Search").field("question", &self.question).finish_non_exhaustive()
    }
}

impl Engine {
    pub(crate) fn design(&mut self, action: Action) -> Outcome<Value> {
        match action {
            Action::Names { text, files } => {
                let (_, model) = self.model(&text, &files, &[], &[])?;
                names(&model)
            }
            Action::Check { text, files, problem } => {
                let (_, model, compiled) = self.compile(&text, &files, &[], &[])?;
                let read = |lines: &[(&str, &[Value])]| -> Outcome<()> {
                    let all: serde_json::Map<String, Value> =
                        lines.iter().map(|(name, own)| ((*name).to_owned(), json!(own))).collect();
                    let mut texts = DesignTexts::default();
                    texts.read(&Value::Object(all).to_string())?;
                    texts.question(&model, &compiled, false).map(drop)
                };
                // A line with a mistake must not hide those of others, but goals and
                // limits need the names of the cases.
                let is_good = |own: &&Value| read(&[("cases", std::slice::from_ref(*own))]).is_ok();
                let cases: Vec<Value> = problem.cases.iter().filter(is_good).cloned().collect();
                let check = |name: &str, lines: &[Value]| -> Value {
                    let one = |own: &Value| {
                        let own = (name, std::slice::from_ref(own));
                        let result = if name == "cases" {
                            read(&[own])
                        } else {
                            read(&[("cases", &cases), own])
                        };
                        result.err().map(|error| error.message().to_owned())
                    };
                    lines.iter().map(one).collect()
                };
                Ok(json!({
                    "ok": true,
                    "vary": check("vary", &problem.vary),
                    "goals": check("goals", &problem.goals),
                    "limits": check("limits", &problem.limits),
                    "cases": check("cases", &problem.cases)
                }))
            }
            Action::Begin { plan, problem, threads } => self.begin_search(&plan, &problem, threads),
            Action::Advance { runs, finish } => {
                let Some(own) = &mut self.search else {
                    let text = "no search was begun yet";
                    return Err(rustscape::Diagnostic::error("invalid-request", text).into());
                };
                if finish {
                    own.search.finish();
                }
                Ok(match own.search.advance(runs)? {
                    SearchStep::Paused(progress) => {
                        let design = progress.design.iter().enumerate();
                        let design = design.map(|(k, value)| own.question.parameter(k, *value));
                        json!({
                            "ok": true,
                            "done": false,
                            "runs": progress.runs,
                            "failed": progress.failed,
                            "goal": progress.goal.map(|goal| own.question.goal(0, goal)),
                            "kept": progress.kept,
                            "design": design.collect::<Vec<_>>()
                        })
                    }
                    SearchStep::Done(found) => {
                        let answer = own.question.write(&found, AnswerFormat::Json);
                        // Its memory is needed for others.
                        self.search = None;
                        json!({"ok": true, "done": true, "answer": answer})
                    }
                })
            }
            Action::Drop => {
                self.search = None;
                Ok(json!({"ok": true}))
            }
        }
    }

    fn begin_search(&mut self, plan: &Plan, problem: &str, threads: usize) -> Outcome<Value> {
        self.search = None;
        let mut texts = DesignTexts::default();
        texts.read(problem)?;
        let (project, model, compiled) =
            self.compile(&plan.text, &plan.files, &plan.parameters, &[])?;
        let question = texts.question(&model, &compiled, false)?;
        let study = DesignStudy {
            component: Some(model.name().to_owned()),
            overrides: plan.parameters.clone(),
            run: Options { energy: false, ..plan.options()? },
            problem: question.problem().clone(),
            search: OptimiseOptions { threads, ..OptimiseOptions::default() },
            ..DesignStudy::default()
        };
        let search = project.search(study)?;
        let [parameters, goals, limits] = question.units();
        let units = json!({"parameters": parameters, "goals": goals, "limits": limits});
        self.search = Some(Search { question, search });
        Ok(json!({"ok": true, "name": model.name(), "units": units}))
    }
}
