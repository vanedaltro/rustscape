//! Parts of the language that are recognised but not translated yet.
//!
//! Each gives an error at its place, so nothing is left out silently. Whoever
//! adds one of them removes its entry here; the uses of the entry are the
//! places where its translation belongs.

use rustscape_ir::Diagnostic;

use super::index::SourceFile;
use crate::syntax::Span;
use crate::syntax::ast::{ExprKind, Function, MemberClass, Statement, Target};

/// What is missing, with a verb.
pub(super) type Construct = &'static str;

pub(super) const EVENTS: Construct = "event clauses are";
pub(super) const MODE_CHARTS: Construct = "mode charts are";
pub(super) const ANNOTATIONS: Construct = "annotations other than `ExternalAccess` are";
pub(super) const ASSERTIONS: Construct = "assertions are";
pub(super) const FUNCTIONS: Construct = "user-defined functions are";
pub(super) const ENUMERATIONS: Construct = "enumerations are";
pub(super) const ELEMENTWISE: Construct = "element-wise conditionals are";
pub(super) const OVERRIDES: Construct = "changes to inherited members are";
pub(super) const NODE_ARRAYS: Construct = "arrays of nodes are";

/// Operators in equations.
pub(super) const OPERATORS: &[(&str, Construct)] = &[
    ("delay", "`delay` is"),
    ("integ", "`integ` is"),
    ("edge", "`edge` is"),
    ("initialevent", "`initialevent` is"),
    ("tablelookup", "`tablelookup` is"),
    ("scatteredlookup", "`scatteredlookup` is"),
];

/// The error for a construct.
pub(super) fn at(file: &SourceFile, what: Construct, span: Span) -> Diagnostic {
    file.error("not-supported", span, format!("{what} not supported yet"), "used here")
        .help("see `docs/compatibility.md` for what is planned")
}

/// The error for the obsolete function `setup` or another misplaced function.
/// The advice depends on what it does.
pub(super) fn setup(
    file: &SourceFile,
    function: &Function,
    class: impl Fn(&str) -> Option<MemberClass>,
) -> Diagnostic {
    let name = &function.name;
    if name.text != "setup" {
        let message = format!("the function `{}` cannot stand inside a component", name.text);
        return file
            .error("misplaced-function", name.span, message, "defined here")
            .help("put it after the `end` of the component");
    }
    let mut uses = Uses::default();
    uses.statements(&function.body, &class);
    let mut advice = Vec::new();
    if uses.checks {
        advice.push("write its checks as `assert` in `equations`");
    }
    if uses.flows {
        advice.push("write `through` and `across` as `branches` and equations");
    }
    if uses.targets {
        advice.push("give variables their initial targets where they are declared");
    }
    if uses.values || advice.is_empty() {
        advice.push("compute parameter values where they are declared, or in a function");
    }
    let message = "`setup` is obsolete and not supported";
    file.error("obsolete", name.span, message, "defined here").help(advice.join("; "))
}

/// What a `setup` function does.
#[derive(Default)]
#[allow(clippy::struct_excessive_bools)] // They are independent.
struct Uses {
    checks: bool,
    flows: bool,
    targets: bool,
    values: bool,
}

impl Uses {
    fn statements(&mut self, list: &[Statement], class: &impl Fn(&str) -> Option<MemberClass>) {
        for statement in list {
            match statement {
                Statement::Assert(_) => self.checks = true,
                Statement::Expression(expr) => {
                    let callee = match &expr.kind {
                        ExprKind::Call(callee, _) => callee,
                        _ => expr,
                    };
                    let name = callee.as_path().map(|path| path.text()).unwrap_or_default();
                    match name.as_str() {
                        "through" | "across" => self.flows = true,
                        "error" | "warning" | "pm_error" | "pm_warning" => self.checks = true,
                        _ => self.values = true,
                    }
                }
                Statement::Assignment(assignment) => {
                    let name = match &assignment.target {
                        Target::Name(name) | Target::Element(name, _) => Some(name.text.clone()),
                        Target::Other(expr) => {
                            expr.as_path().map(|path| path.names[0].text.clone())
                        }
                        Target::List(_) => None,
                    };
                    match name.and_then(|name| class(&name)) {
                        Some(MemberClass::Variables) => self.targets = true,
                        _ => self.values = true,
                    }
                }
                Statement::If(conditional) => {
                    let branches = conditional.clauses.iter().map(|clause| &clause.items);
                    branches
                        .chain(&conditional.otherwise)
                        .for_each(|items| self.statements(items, class));
                }
                Statement::For(block) => self.statements(&block.statements, class),
                Statement::Let(block) => self.statements(&block.items, class),
                Statement::Equation(_) => self.values = true,
            }
        }
    }
}
