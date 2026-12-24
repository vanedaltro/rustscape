//! Values that the user gives for members of parts, such as `store.c` or
//! `stage(2).valve.x.priority`.

use std::collections::BTreeMap;

use rustscape_ir::{Diagnostic, Origin};
use rustscape_units::Unit;

use super::attributes::External;
use super::elaborate::Elaborator;
use super::overrides::origin;
use super::parts::Setting;
use super::report::{Outcome, Reported};
use super::scope::{Binding, Compiled};
use super::session::{Given, Outline};
use super::term::{Term, sizes};
use crate::spelling::closest;
use crate::syntax::Span;
use crate::syntax::ast::{MemberClass, Name};

/// A value for a member of a part, or of a part of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Inside {
    /// The name as the user wrote it.
    pub name: String,
    /// What is left of it, from a member of this component on.
    pub path: Vec<String>,
    /// The value as the user wrote it.
    pub text: String,
}

/// Splits `stage(1, 2).valve.x` at the points, without spaces.
pub(super) fn split(name: &str) -> Vec<String> {
    let name: String = name.chars().filter(|c| !c.is_whitespace()).collect();
    name.split('.').map(str::to_owned).collect()
}

/// The name of an array without the index of an element.
pub(super) fn array_of(part: &str) -> &str {
    part.split_once('(').map_or(part, |(array, _)| array)
}

/// What the user says about one member of a part.
pub(super) struct Wish {
    member: String,
    origin: Origin,
}

impl Elaborator<'_, '_> {
    /// The values for a part, those for a whole array before those for one of
    /// its elements, so that the latter win.
    pub fn inside_part(&mut self, part: &str) -> Vec<Inside> {
        let mut found = Vec::new();
        let given = self.given;
        for whole in [true, false] {
            for value in &given.inside {
                let first = value.path[0].as_str();
                let array = first != part && first == array_of(part);
                if (whole && array) || (!whole && first == part) {
                    self.reached.insert(value.name.clone());
                    found.push(Inside { path: value.path[1..].to_vec(), ..value.clone() });
                }
            }
        }
        found
    }

    /// Checks that the user may change something about a part.
    pub fn check_part(&mut self, part: &str, inside: &[Inside]) -> Outcome {
        let Some(first) = inside.first() else { return Ok(()) };
        let id = self.outward(array_of(part)).ok_or(Reported)?;
        self.check_external(id, &first.name, &origin(&first.name))
    }

    /// Reads the values that belong to direct members of a part, and hands the
    /// others on to its own parts.
    pub fn read_inside(
        &mut self,
        (file, span): (usize, Span),
        inside: Vec<Inside>,
        given: &mut Given,
        settings: &mut BTreeMap<String, Setting>,
    ) -> Outcome<Vec<Wish>> {
        let outline = self.session.outline(file);
        let mut wishes = Vec::new();
        let mut seen: Vec<(Vec<String>, String, bool)> = Vec::new();
        let mut failed = false;
        let outer = self.session.index.files[file].outer.is_some();
        for value in inside {
            if outer && value.path.len() > 1 {
                // Its own front end knows its parts.
                given.inside.push(value);
                continue;
            }
            let at = origin(&value.name);
            let Some(member) = value.path.first().cloned() else { return Err(Reported) };
            let class = outline.get(array_of(&member)).map(|member| member.class);
            let part = value.path.get(1).map(String::as_str);
            let priority = match (class, part, value.path.len()) {
                (Some(MemberClass::Components), Some(_), _) => {
                    given.inside.push(value);
                    continue;
                }
                (Some(MemberClass::Parameters), None, _)
                | (Some(MemberClass::Variables), None | Some("value"), ..=2) => false,
                (Some(MemberClass::Variables), Some("priority"), 2) => true,
                _ => {
                    failed = true;
                    self.unknown_inside(file, &outline, &value);
                    continue;
                }
            };
            // `store.vc` and `store.vc.value` are the same.
            let mut route = split(&value.name);
            route.truncate(route.len() - value.path.len());
            let key = (route, member.clone(), priority);
            if seen.contains(&key) {
                failed = true;
                self.session.twice(&value.name);
            }
            seen.push(key);
            let setting = settings.entry(member.clone()).or_default();
            setting.name = Some(Name { text: member.clone(), span });
            let result = if priority {
                self.session.target_priority(&value.name, &value.text).map(|priority| {
                    setting.priority = Some(priority);
                })
            } else {
                self.session.constant(file, &value.name, &value.text).map(|(value, _)| {
                    setting.value = Some((Term::constant(value), span));
                    setting.given = Some(at.clone());
                })
            };
            failed |= result.is_err();
            wishes.push(Wish { member, origin: at });
        }
        if failed { Err(Reported) } else { Ok(wishes) }
    }

    fn unknown_inside(&mut self, file: usize, outline: &Outline<'_>, value: &Inside) {
        let owner = &self.session.index.files[file].name;
        let member = &value.path[0];
        let message = match outline.get(array_of(member)) {
            Some(_) => format!("`{}` cannot be set", value.name),
            None => format!("component `{owner}` has no member `{member}`"),
        };
        let error = Diagnostic::error("unknown-name", message)
            .at(&origin(&value.name), "is no parameter or variable");
        let near = closest(member, outline.keys().copied()).filter(|near| near != member);
        self.report(match near {
            Some(near) => error.help(format!("did you mean `{near}`?")),
            None => error.help("set a parameter, or `value` or `priority` of a variable"),
        });
    }

    /// Checks what the user sets in a part that is compiled now. What parents
    /// may set is checked later, but the place would not be that of the value.
    pub fn check_wishes(
        &mut self,
        compiled: &Compiled,
        wishes: &[Wish],
        settings: &BTreeMap<String, Setting>,
    ) -> Outcome {
        for Wish { member: name, origin } in wishes {
            // A member may exist only for other parameter values.
            let Some(member) = compiled.members.get(name) else {
                let message = format!("`{name}` does not exist with these parameters");
                let error = Diagnostic::error("unknown-name", message);
                return Err(self.report(error.at(origin, "is set here")));
            };
            if member.external != External::Modify {
                let message = format!("`{name}` cannot be modified from outside");
                let error = Diagnostic::error("access", message).at(origin, "is set here");
                return Err(self.report(error.at(&member.origin, "declared here")));
            }
            let given = settings.get(name).filter(|setting| setting.given.is_some());
            let given = given.and_then(|setting| setting.value.as_ref()?.0.known.as_ref());
            let (Some(given), MemberClass::Variables, Binding::Value(declared)) =
                (given, member.class, &member.binding)
            else {
                continue;
            };
            let unit = declared.run.as_ref().and_then(|run| run.unit.clone());
            let unit = unit.unwrap_or_else(Unit::one);
            let found = given.as_quantity().map_or_else(Unit::one, |q| q.measure.unit().clone());
            if given.dims() != declared.dims() || !found.is_commensurate(&unit) {
                let describe =
                    |dims: &[usize], unit| format!("has size {} and unit {unit}", sizes(dims));
                let message = format!("`{name}` cannot start with this value");
                let error = Diagnostic::error("unit-mismatch", message)
                    .at(origin, describe(given.dims(), &found))
                    .at(&member.origin, describe(declared.dims(), &unit));
                return Err(self.report(error));
            }
        }
        Ok(())
    }

    /// Reports values for parts that do not exist.
    pub fn check_reached(&mut self) {
        // After a mistake it is not certain what exists.
        if self.failed {
            return;
        }
        for value in &self.given.inside {
            if self.reached.contains(&value.name) {
                continue;
            }
            let part = &value.path[0];
            let error = Diagnostic::error("unknown-name", format!("there is no part `{part}`"))
                .at(&origin(&value.name), "is not known");
            self.failed = true;
            self.report(error);
        }
    }
}
