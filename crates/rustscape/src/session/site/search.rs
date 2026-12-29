//! The settings with the most energy in a year.

use super::{Plan, SeaShape, SiteStudy, SiteYield, as_float, unusable};
use crate::Diagnostic;
use crate::analysis::{self, Experiment, Measure, MeasureKind, Workshop};
use crate::session::optimise::{Varied, Workbench, explained, texts};
use crate::session::{
    CompileOptions, DesignCase, DesignQuestion, DesignStudy, DesignTexts, Goal, OptimiseOptions,
    Optimum, Outcome, Over, Project, Simulation,
};

/// Which settings to search for a site.
#[derive(Clone, Default)]
pub struct SiteSearch {
    /// What can be chosen, and limits, which hold in every run from its start on. Goals and
    /// cases come from the site.
    pub texts: DesignTexts,
    /// Whether the goal is the energy absorbed, also if that delivered is known.
    pub absorbed: bool,
    /// How to search. The number of threads is that of the study.
    pub search: OptimiseOptions,
}

/// The best settings for a site.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct SiteBest {
    /// The question, which writes the design with its units.
    pub question: DesignQuestion,
    /// The design. Its goal is the mean power over the hours of the site.
    pub found: Optimum,
    /// The variable with the power whose energy is the goal.
    pub goal: String,
    /// The year with the values that the model has.
    pub before: SiteYield,
    /// The year with the best design, on the same seas.
    pub best: SiteYield,
    /// The year with the best design on other seas, which the search has not seen. None in
    /// regular waves.
    pub fresh: Option<SiteYield>,
}

type Nothing = fn(&mut Simulation) -> Outcome<()>;

/// Runs of a design in all seas of a site, each with a model of its own.
struct Seas<'a> {
    parts: Vec<Varied<'a, Nothing>>,
    hours: Vec<f64>,
    threads: usize,
}

impl Workshop for Seas<'_> {
    fn built(&self) -> &[usize] {
        self.parts[0].built()
    }

    fn unit(&self, name: &str) -> Option<String> {
        self.parts[0].unit(name)
    }

    fn experiment(&self, choice: &[usize]) -> Result<Experiment, Vec<Diagnostic>> {
        self.parts[0].experiment(choice)
    }

    fn experiment_in(&self, choice: &[usize], case: usize) -> Result<Experiment, Vec<Diagnostic>> {
        self.parts[case].experiment(choice)
    }

    fn weight(&self, case: usize) -> f64 {
        self.hours[case]
    }

    fn cases_at_once(&self) -> usize {
        self.threads
    }
}

impl Project {
    /// Finds the settings of a device, such as those of its power take-off, with which it
    /// gives the most energy in a year at a site.
    ///
    /// The search is that of [`optimise`](Self::optimise), and all designs meet the same
    /// seas. Since the best one may owe something to these seas, its year is computed
    /// again with others.
    ///
    /// # Errors
    ///
    /// Fails like [`site_yield`](Self::site_yield) and [`optimise`](Self::optimise), and if
    /// a state fails already with the values that the model has.
    pub fn site_optimise(&self, study: &SiteStudy, search: &SiteSearch) -> Outcome<SiteBest> {
        let plan = Plan::new(self, study)?;
        let goal = plan.delivered.as_ref().filter(|_| !search.absorbed);
        let Some(goal) = goal.or(plan.absorbed.as_ref()).cloned() else {
            return Err(unusable("the model has no power absorbed that could be the goal").into());
        };
        if search.texts.has_goals_or_cases() {
            let text = "the goal and the cases of a search for a site come from its table";
            return Err(Diagnostic::error("invalid-question", text).into());
        }
        if plan.jobs.is_empty() {
            return Err(unusable("no state of the site has hours").into());
        }
        let question = search.texts.question(&plan.model, &plan.compiled, false)?;
        let mut problem = question.problem().clone();
        if problem.limits.iter().any(|own| matches!(own.measure.kind, MeasureKind::Reaches { .. }))
        {
            let text = "a limit for a time has no meaning in a sea";
            return Err(Diagnostic::error("invalid-question", text).into());
        }
        let own = Goal::large(Measure::mean_from(&goal, plan.skip)).over(Over::Mean);
        problem.goals = vec![own];
        for job in &plan.jobs {
            let name = match job.seed {
                Some(seed) => format!("state {} with seed {seed}", job.state + 1),
                None => format!("state {}", job.state + 1),
            };
            problem.cases.push(DesignCase::new(&name, &[]));
        }
        let title = format!("largest mean({goal}) over the hours");
        let question = question.with_goal(problem.clone(), title, &goal, &plan.compiled)?;

        let before = plan.run(&[])?;
        if let Some((k, own)) = before.failed().next() {
            let mut errors = own.errors.clone();
            if let Some(first) = errors.first_mut() {
                first.message = format!("state {}: {}", k + 1, first.message);
            }
            return Err(errors.into());
        }

        let found = plan.search(&problem, search)?;
        let more = chosen(&plan, &question, &found);
        let best = plan.run(&more)?;
        let fresh = match study.shape {
            SeaShape::Regular => None,
            SeaShape::Irregular(_) => {
                let used = (study.states.len() * study.seeds) as u64;
                let other = SiteStudy { seed: study.seed.wrapping_add(used), ..study.clone() };
                Some(Plan::new(self, &other)?.run(&more)?)
            }
        };
        Ok(SiteBest { question, found, goal, before, best, fresh })
    }
}

/// The best design as values of parameters.
fn chosen(plan: &Plan, question: &DesignQuestion, found: &Optimum) -> Vec<(String, String)> {
    let known = plan.model.parameters();
    let unit =
        |name: &str| known.iter().find(|own| own.name == name).map(|own| own.si_unit.clone());
    let chosen = found.best().parameters.iter().zip(&question.problem().parameters);
    chosen.flat_map(|(own, parameter)| texts(parameter, own.value, unit)).collect()
}

impl Plan<'_> {
    fn search(&self, problem: &analysis::DesignProblem, search: &SiteSearch) -> Outcome<Optimum> {
        let mut studies = Vec::new();
        for job in &self.jobs {
            let mut overrides = self.study.overrides.clone();
            overrides.extend(job.sea.clone()?);
            studies.push(DesignStudy {
                component: self.study.component.clone(),
                overrides,
                compile: CompileOptions::clone(&self.study.compile),
                run: self.options(job),
                problem: problem.clone(),
                ..DesignStudy::default()
            });
        }
        // What can change in a model does not depend on the sea.
        let first = self.project.workbench(&studies[0])?;
        let others = (1..studies.len()).map(|_| first.another(studies.len()));
        let others: Vec<Workbench> = others.collect();
        let benches = std::iter::once(&first).chain(&others);
        let prepare: Nothing = |_| Ok(());
        let parts = studies.iter().zip(benches);
        let parts =
            parts.map(|(study, bench)| Varied { project: self.project, study, bench, prepare });
        let seeds = |state: usize| self.jobs.iter().filter(|own| own.state == state).count();
        let hours =
            |own: &super::Job| self.study.states[own.state].hours / as_float(seeds(own.state));
        // Never more runs at the same time than allowed.
        let available = || std::thread::available_parallelism().map_or(1, usize::from);
        let allowed = match self.study.sweep.threads {
            0 => available(),
            threads => threads,
        };
        let threads = allowed.min(self.jobs.len());
        let seas =
            Seas { parts: parts.collect(), hours: self.jobs.iter().map(hours).collect(), threads };
        let options = OptimiseOptions {
            threads: allowed / threads,
            stop: self.study.sweep.stop.clone(),
            ..search.search.clone()
        };
        let source = self.compiled.source();
        let found = analysis::optimise(&seas, problem, &options);
        let found = found.map_err(|errors| source.explain(errors))?;
        Ok(explained(found, |errors| source.explain(errors)))
    }
}
