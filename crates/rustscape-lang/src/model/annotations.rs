//! Annotations: settings for tools that show a model.
//!
//! They stay in the syntax tree, where tools find them. Only access from
//! outside matters here.

use rustscape_ir::Severity;

use super::attributes::{self, Access, External};
use super::elaborate::Elaborator;
use super::report::Outcome;
use crate::spelling::closest;
use crate::syntax::ast::{Annotation, Attribute};

const ACCESS: &str = "ExternalAccess";
const FAULTS: &str = "Faults";

/// Settings for the look of blocks and dialogs.
const COSMETIC: [&str; 5] = ["Icon", "LoggingUnit", "Side", "UILayout", "UnitDropdown"];

impl<'p> Elaborator<'_, 'p> {
    pub fn annotation(&mut self, annotation: &'p Annotation) -> Outcome {
        let mut result = Ok(());
        let mut members = Vec::with_capacity(annotation.members.len());
        for name in &annotation.members {
            if let Some(id) = self.visible(&name.text) {
                members.push(id);
            } else if !self.exists_sometimes(&name.text) {
                let error = self.unknown_member(name);
                result = Err(self.report(error));
            }
        }
        for setting in &annotation.settings {
            result = self.annotation_setting(setting, &members).and(result);
        }
        result
    }

    /// Whether a member exists for other parameter values.
    pub fn exists_sometimes(&mut self, name: &str) -> bool {
        self.session.outline(self.file_index()).contains_key(name)
    }

    fn annotation_setting(&mut self, setting: &'p Attribute, members: &[usize]) -> Outcome {
        match setting.name.text.as_str() {
            ACCESS => self.external_access(setting, members),
            FAULTS => {
                let help = "the equations run as they are written; `docs/faults.md` says how a \
                            component states a fault";
                let message = "faults from an annotation are not available";
                let mut note = self
                    .error("fault-annotation", setting.span, message, "cannot be triggered")
                    .help(help);
                note.severity = Severity::Note;
                self.report(note);
                Ok(())
            }
            name if COSMETIC.contains(&name) => Ok(()),
            name => {
                let message = format!("there is no annotation `{name}`");
                let error =
                    self.error("unknown-attribute", setting.name.span, message, "is not known");
                let names = || COSMETIC.into_iter().chain([ACCESS, FAULTS]);
                let help = match closest(name, names()) {
                    Some(near) => format!("did you mean `{near}`?"),
                    None => format!("possible: {}", names().collect::<Vec<_>>().join(", ")),
                };
                Err(self.report(error.help(help)))
            }
        }
    }

    fn external_access(&mut self, setting: &'p Attribute, members: &[usize]) -> Outcome {
        let Some(external) = attributes::external_setting(setting) else {
            let message = "`ExternalAccess` must be `modify`, `observe` or `none`";
            return Err(self.fail("invalid-attribute", setting.value.span, message, "here"));
        };
        for id in members {
            let hidden = self.entries[*id].attributes.access != Access::Public;
            if external == External::Modify && hidden {
                let message = "members that are not public cannot be modified from outside";
                let label = "is treated as `observe`";
                let mut warning = self.error("no-effect", setting.span, message, label);
                warning.severity = Severity::Warning;
                self.report(warning);
                self.entries[*id].external = Some(External::Observe);
            } else {
                self.entries[*id].external = Some(external);
            }
        }
        Ok(())
    }
}
