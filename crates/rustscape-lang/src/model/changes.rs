//! What a component changes about the members that it inherits, as in
//! `component heater < resistor(R = {50, 'Ohm'})`.

use rustscape_ir::Origin;

use super::attributes::Access;
use super::elaborate::Elaborator;
use super::lowering::Operand;
use super::members::Wanted;
use super::report::Outcome;
use super::term::{Term, Varies};
use crate::spelling::closest;
use crate::syntax::Span;
use crate::syntax::ast::{Base, Expr, ExprKind, MemberClass, Name, Path};
use crate::value::Value;

/// The settings of a member that can be changed.
const PARTS: [&str; 5] = ["value", "priority", "nominal", "imin", "imax"];

/// One changed setting.
#[derive(Debug, Clone, Copy)]
pub(super) struct Change<'p> {
    /// The component of the chain that makes the change.
    layer: usize,
    member: &'p Name,
    /// One of [`PARTS`].
    part: &'static str,
    value: &'p Expr,
    span: Span,
}

impl<'p> Elaborator<'_, 'p> {
    /// Reads the list after the name of the base.
    pub fn collect_changes(&mut self, base: &'p Base) {
        for argument in &base.overrides {
            let Some(path) = &argument.name else {
                let message = "a change to an inherited member needs its name";
                let error = self.error("argument-count", argument.span, message, "has no name");
                self.failed = true;
                self.report(error.help("write `name = value`"));
                continue;
            };
            let result = match (path.names.as_slice(), &argument.value.kind) {
                ([member], ExprKind::Fields(fields)) => {
                    let mut result = Ok(());
                    for field in fields {
                        let name = field.name.as_ref().map_or_default(Path::text);
                        let added = self.add_change(member, &name, &field.value, field.span);
                        result = added.and(result);
                    }
                    result
                }
                ([member], _) => self.add_change(member, "value", &argument.value, argument.span),
                ([member, part], _) => {
                    self.add_change(member, &part.text, &argument.value, argument.span)
                }
                _ => {
                    let message = "only direct members of the base can be changed";
                    Err(self.fail("access", path.span, message, "is inside one of its parts"))
                }
            };
            self.note(result);
        }
    }

    fn add_change(&mut self, member: &'p Name, part: &str, value: &'p Expr, span: Span) -> Outcome {
        if matches!(part, "Access" | "ExternalAccess") {
            let message = format!("the access to the inherited member `{}` is fixed", member.text);
            let error = self.error("access", span, message, "cannot be changed");
            let help = "change it where the member is declared; an annotation can set \
                        `ExternalAccess`";
            return Err(self.report(error.help(help)));
        }
        let Some(part) = PARTS.iter().find(|other| **other == part) else {
            let message = format!("a member has no setting `{part}`");
            let error = self.error("unknown-name", span, message, "is not known");
            return Err(self.report(match closest(part, PARTS) {
                Some(near) => error.help(format!("did you mean `{near}`?")),
                None => error.help(format!("possible settings: {}", PARTS.join(", "))),
            }));
        };
        let layer = self.layer;
        let same = |other: &&Change<'p>| {
            other.layer == layer && other.part == *part && other.member.text == member.text
        };
        if let Some(first) = self.changes.iter().find(same) {
            let first = self.origin(first.span);
            let message = format!("`{}` is changed twice", member.text);
            let error = self.error("duplicate-name", span, message, "changed again here");
            return Err(self.report(error.at(&first, "changed here")));
        }
        self.changes.push(Change { layer, member, part, value, span });
        Ok(())
    }

    /// Checks that there is something to change. What exists only for other
    /// parameter values is skipped.
    pub fn check_changes(&mut self) {
        for change in self.changes.clone() {
            let result = self.within(change.layer, None, |this| this.check_change(&change));
            self.note(result);
        }
    }

    fn check_change(&mut self, change: &Change<'p>) -> Outcome {
        let name = &change.member.text;
        let ids = self.names.get(name.as_str()).cloned().unwrap_or_default();
        let inherited = ids.into_iter().filter(|id| self.entries[*id].layer < change.layer);
        let found = inherited
            .max_by_key(|id| (self.entries[*id].attributes.access != Access::Private, *id));
        let span = change.member.span;
        let Some(id) = found else {
            let base = self.layers[change.layer - 1];
            if self.session.outline(base).contains_key(name.as_str()) {
                return Ok(());
            }
            let owner = &self.session.index.files[base].name;
            let message = format!("component `{owner}` has no member `{name}`");
            let error = self.error("unknown-name", span, message, "is not known");
            let inherited = self.entries.iter().filter(|entry| {
                entry.layer < change.layer && entry.attributes.access != Access::Private
            });
            return Err(self.report(match closest(name, inherited.map(|entry| entry.name)) {
                Some(near) => error.help(format!("did you mean `{near}`?")),
                None => error,
            }));
        };
        let declared = self.declared_at(id);
        let (class, access) = (self.entries[id].class, self.entries[id].attributes.access);
        let (message, label) = if access == Access::Private {
            (format!("the inherited member `{name}` is private"), "cannot be changed")
        } else {
            match (class, change.part) {
                (MemberClass::Variables, _)
                | (
                    MemberClass::Parameters | MemberClass::Intermediates | MemberClass::Inputs,
                    "value",
                ) => return Ok(()),
                (MemberClass::Parameters | MemberClass::Intermediates | MemberClass::Inputs, _) => {
                    (format!("`{name}` has no {}", change.part), "is no variable")
                }
                _ => (
                    format!("the inherited member `{name}` cannot be changed"),
                    "is no parameter, variable or intermediate",
                ),
            }
        };
        let error = self.error("access", span, message, label);
        Err(self.report(error.at(&declared, "declared here")))
    }

    /// Where a member is declared.
    pub fn declared_at(&self, id: usize) -> Origin {
        let entry = &self.entries[id];
        let source = &self.session.index.files[self.layers[entry.layer]];
        source.parse.origin(entry.declarations[0].span)
    }

    /// Where the value of a member is written.
    pub fn value_origin(&self, id: usize) -> Origin {
        let entry = &self.entries[id];
        if let Some(given) = self.given.parameters.get(entry.name)
            && self.outward(entry.name) == Some(id)
        {
            return given.origin.clone();
        }
        let (layer, span) = match self.changes_of(id).rfind(|change| change.part == "value") {
            Some(change) => (change.layer, change.value.span),
            None => match &entry.declarations[0].member.value {
                Some(value) => (entry.layer, value.span),
                None => (entry.layer, entry.declarations[0].span),
            },
        };
        self.session.index.files[self.layers[layer]].parse.origin(span)
    }

    /// The changes to a member; the last one of a kind counts.
    fn changes_of(&self, id: usize) -> impl DoubleEndedIterator<Item = &Change<'p>> {
        let entry = &self.entries[id];
        let open = entry.attributes.access != Access::Private;
        let (name, layer) = (entry.name, entry.layer);
        self.changes
            .iter()
            .filter(move |change| open && change.layer > layer && change.member.text == name)
    }

    /// The value that the last component of the chain gives to a member that
    /// was declared with `base`.
    pub fn changed_value(
        &mut self,
        id: usize,
        (base, span): (Term, Span),
    ) -> Outcome<(Term, Span)> {
        let change = self.changes_of(id).rfind(|change| change.part == "value").copied();
        let Some(change) = change else { return Ok((base, span)) };
        let (class, name) = (self.entries[id].class, self.entries[id].name);
        let declared = self.origin(span);
        let term = self.within(change.layer, None, |this| {
            let term = this.expr(change.value)?;
            let at = change.value.span;
            if class != MemberClass::Intermediates && term.varies != Varies::Never {
                let message = format!("the value of `{name}` may depend only on parameters");
                let label = format!("is {}", term.describe());
                return Err(this.fail("not-fixed", at, message, label));
            }
            let any = this.entries[id].attributes.any_unit;
            this.matching(&base, term, &declared, (at, any))
        })?;
        Ok((term, span))
    }

    /// Checks that `term` can stand for `base`.
    fn matching(
        &mut self,
        base: &Term,
        term: Term,
        declared: &Origin,
        (span, any_unit): (Span, bool),
    ) -> Outcome<Term> {
        if let (Some(wanted), Some(found)) = (unit_of(base), unit_of(&term)) {
            if any_unit || wanted.is_commensurate(&found) {
                return Ok(term);
            }
            let message = format!("cannot replace a value in `{wanted}` by one in `{found}`");
            let error = self.error("unit-mismatch", span, message, format!("has unit {found}"));
            return Err(self.report(error.at(declared, format!("has unit {wanted}"))));
        }
        let logical = |term: &Term| {
            matches!(term.known, Some(Value::Logical(_)))
                || term.known.is_none() && term.run.as_ref().is_some_and(|run| run.unit.is_none())
        };
        if logical(base) && logical(&term) {
            return Ok(term);
        }
        if logical(base) && unit_of(&term).is_some_and(|unit| unit.dimension().is_none()) {
            let origin = self.origin(span);
            return self.call("logical", &[Operand { term, origin }], span);
        }
        let fits = match (&base.known, &term.known) {
            (Some(base), Some(term)) => same_kind(base, term),
            _ => false,
        };
        if fits {
            return Ok(term);
        }
        let message = "an inherited member keeps its kind of value";
        let label = format!("is {}", term.describe());
        let error = self.error("type-mismatch", span, message, label);
        Err(self.report(error.at(declared, format!("is {}", base.describe()))))
    }

    /// Applies the changes to the settings of a variable.
    pub fn changed_settings(&mut self, id: usize, wanted: &mut Wanted) -> Outcome {
        if let Some(value) = wanted.value.take() {
            wanted.value = Some(self.changed_value(id, value)?);
        }
        let changes: Vec<Change<'p>> = self.changes_of(id).copied().collect();
        for change in changes.into_iter().filter(|change| change.part != "value") {
            self.within(change.layer, None, |this| {
                this.variable_setting(wanted, change.part, change.value, change.span)
            })?;
        }
        Ok(())
    }
}

fn unit_of(term: &Term) -> Option<rustscape_units::Unit> {
    match (&term.run, &term.known) {
        (Some(run), _) => run.unit.clone(),
        (None, known) => Some(known.as_ref()?.as_quantity()?.measure.unit().clone()),
    }
}

/// Whether both are text, or members of one enumeration, or of the same type.
pub(super) fn same_kind(a: &Value, b: &Value) -> bool {
    let text = |value: &Value| matches!(value, Value::Characters(_) | Value::Strings(_));
    if let (Value::Members(a), Value::Members(b)) = (a, b) {
        let mut pairs = a.items().iter().zip(b.items());
        return pairs.all(|(a, b)| a.enumeration == b.enumeration);
    }
    std::mem::discriminant(a) == std::mem::discriminant(b) || (text(a) && text(b))
}
