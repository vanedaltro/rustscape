//! All mistakes of a question about parameters at once, for programs in which somebody
//! writes one.

use super::trial::Maker;
use super::{FitTexts, TrialTexts};
use crate::analysis::Unknown;
use crate::session::question::Names;
use crate::session::{CompileOptions, Error, MeasuredTable, Model, Options, Outcome};

/// What is wrong with the lines of a [`FitTexts`], or `None` for those that are good.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct FitChecks {
    /// The parameters.
    pub vary: Vec<Option<Error>>,
    /// The trials.
    pub trials: Vec<TrialChecks>,
}

/// What is wrong with a [`TrialTexts`].
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct TrialChecks {
    /// What its columns are.
    pub columns: Vec<Option<Error>>,
    /// The table or everything else, which is looked at if the columns are good.
    pub rest: Option<Error>,
}

impl FitTexts {
    /// Looks for mistakes in each line, also if others have some, while
    /// [`question`](Self::question) stops at the first one.
    ///
    /// # Errors
    ///
    /// Fails if the model cannot be compiled.
    pub fn check(
        &self,
        model: &Model,
        compile: &CompileOptions,
        run: &Options,
        load: &mut dyn FnMut(&str) -> Outcome<Vec<u8>>,
    ) -> Outcome<FitChecks> {
        let compiled = model.compile(&self.compile_options(model, compile))?;
        let names = Names::new(model, &compiled, false);
        let mut found = FitChecks::default();
        let mut unknowns: Vec<Unknown> = Vec::new();
        for text in &self.vary {
            let own = names.unknown(text);
            found.vary.push(own.as_ref().err().cloned().map(Error::from));
            unknowns.extend(own);
        }
        let maker = Maker { names: &names, compiled: &compiled, run, unknowns: &unknowns };
        let trials = self.trials.iter().map(|own| trial(&maker, own, load));
        found.trials = trials.collect();
        Ok(found)
    }
}

fn trial(
    maker: &Maker,
    texts: &TrialTexts,
    load: &mut dyn FnMut(&str) -> Outcome<Vec<u8>>,
) -> TrialChecks {
    let mut found = TrialChecks::default();
    let table = load(&texts.file)
        .and_then(|bytes| MeasuredTable::read(&texts.file, &bytes, &texts.reading));
    match table {
        Ok(table) => {
            found.columns =
                texts.columns.iter().map(|own| maker.check(&table, own).err()).collect();
            if found.columns.iter().all(Option::is_none) {
                found.rest = maker.trial(texts, &table, &mut Vec::new()).err();
            }
        }
        Err(error) => found.rest = Some(error),
    }
    found
}
