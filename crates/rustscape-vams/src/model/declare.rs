//! Declarations of parameters and variables.

use rustscape_ir::Diagnostic;

use super::expression::{ExpressionId, Variability};
use super::instance::Given;
use super::module::{Parameter, ParameterId, RangeValues, ValueRange, Variable, VariableId};
use super::structure::{Item, items};
use super::system::SystemParameter;
use super::unit::{Context, Region, Symbol, Unit};
use super::value::{Range, Type, Value};
use crate::report::{Outcome, Reported};
use crate::syntax::{Kind, Leaf, Node};

/// The sizes of an array.
pub(crate) fn sizes(dimensions: &[Range]) -> Vec<usize> {
    dimensions.iter().map(|range| range.len()).collect()
}

/// What a declaration says about all of its parameters.
struct Common<'t> {
    local: bool,
    ty: Option<Type>,
    range: Option<Node<'t>>,
    texts: [Option<std::sync::Arc<str>>; 2],
}

/// Another name of a parameter and the parameter.
pub(crate) type Alias<'t> = (Leaf<'t>, Leaf<'t>);

impl<'t> Unit<'_, 't> {
    /// The parameters in the head of the module.
    pub fn head_parameters(&mut self, node: Node<'t>) {
        if let Some(head) = node.child(Kind::ModuleParameters) {
            for Item { node, attributes } in items(head) {
                if node.kind() == Kind::Parameter {
                    self.parameters(node, &attributes);
                }
            }
        }
    }

    /// Reads the aliases of parameters and replaces them in the values that
    /// the instance gives.
    pub fn aliases(&mut self, node: Node<'t>) -> Vec<Alias<'t>> {
        let mut result: Vec<Alias<'t>> = Vec::new();
        for item in items(node) {
            if item.node.kind() != Kind::AliasParameter {
                continue;
            }
            let mut leaves = item.node.leaves().skip(1).filter(|leaf| !leaf.is("="));
            let (Some(name), Some(target)) = (leaves.next(), leaves.next()) else { continue };
            if self.declare(name.text(), Symbol::Alias, name.place()).is_ok() {
                result.push((name, target));
            }
        }
        for (name, target) in &result {
            for given in &mut self.given {
                if given.name == name.text() {
                    target.text().clone_into(&mut given.name);
                }
            }
        }
        self.system_values();
        for (index, given) in self.given.iter().enumerate() {
            if let Some(first) = self.given[..index].iter().find(|other| other.name == given.name) {
                let message = format!("the parameter `{}` is given two values", given.name);
                let error = Diagnostic::error("duplicate-value", message);
                let error = self.session.at(error, given.place, "given again here");
                self.session.push(self.session.at(error, first.place, "first given here"));
            }
        }
        result
    }

    /// Takes the values that the instance gives to `$mfactor` and the like.
    fn system_values(&mut self) {
        for index in 0..self.given.len() {
            let Given { name, values, place, .. } = &self.given[index];
            let Some(parameter) = SystemParameter::find(name) else { continue };
            let place = *place;
            self.used[index] = true;
            let value = values.first().and_then(Value::real);
            let value = value.filter(|value| parameter.permits(*value) && values.len() == 1);
            if let Some(value) = value {
                self.system.combine(parameter, value);
            } else {
                let message = format!("`{}` cannot have this value", parameter.name());
                self.error(place, "invalid-value", message);
            }
        }
    }

    /// Checks that all aliases stand for a parameter.
    pub fn finish_aliases(&mut self, aliases: &[Alias<'t>]) {
        for (_, target) in aliases {
            let known = match self.lookup(target.text()) {
                Some((Symbol::Parameter(id), _)) => !self.module.parameters[id.index()].local,
                Some((Symbol::Failed, _)) => true,
                Some(_) => false,
                None => SystemParameter::find(target.text()).is_some(),
            };
            if !known {
                let message = format!("`{}` is no parameter that can be set", target.text());
                self.error(target.place(), "unknown-parameter", message);
            }
        }
    }

    pub fn parameters(&mut self, node: Node<'t>, attributes: &[Node<'t>]) {
        let mut ty = None;
        for leaf in node.leaves() {
            match leaf.raw() {
                "integer" => ty = Some(Type::Integer),
                "real" => ty = Some(Type::Real),
                "string" => ty = Some(Type::String),
                "time" | "realtime" | "reg" if self.is_shared() => ty = Some(Type::Real),
                "time" | "realtime" | "reg" => {
                    self.session.digital(leaf.place(), &format!("the type `{}`", leaf.raw()));
                    ty = Some(Type::Real);
                }
                _ => {}
            }
        }
        let range = node.child(Kind::Dimension);
        let texts = self.description(attributes);
        let common = Common { local: node.has("localparam"), ty, range, texts };
        for declarator in node.all(Kind::Declarator) {
            let Some(name) = declarator.name() else { continue };
            let before = std::mem::replace(&mut self.declaring, true);
            let known = self.known_parameter(name.text());
            let saved = known.is_some().then(|| self.session.saved());
            let mut symbol = self.parameter(&common, declarator, name);
            if let (Err(Reported), Some(value), Some(saved)) = (&symbol, known, saved)
                && self.is_beyond(node, declarator)
            {
                // Only the digital side can calculate it.
                self.session.restore(saved);
                symbol = Ok(self.taken_parameter(&common, name, value));
            }
            self.declaring = before;
            let symbol = symbol.map_or(Symbol::Failed, Symbol::Parameter);
            let _ = self.declare(name.text(), symbol, name.place());
        }
    }

    fn parameter(
        &mut self,
        common: &Common<'t>,
        declarator: Node<'t>,
        name: Leaf<'t>,
    ) -> Outcome<ParameterId> {
        let full = self.full_name(name.text());
        let given = self.given_value(&full, common.local, name)?;
        let mut dimensions = self.dimensions(declarator)?;
        if let Some(range) = common.range {
            if common.ty.is_none() {
                return Err(self.session.digital(range.place(), "a parameter made of bits"));
            }
            dimensions.push(self.dimension(range)?);
        }
        self.session.reserve(sizes(&dimensions).iter().product(), name.place())?;
        if !dimensions.is_empty() && common.ty.is_none() {
            let message = format!("the array `{}` needs a type such as `real`", name.text());
            return Err(self.error(name.place(), "type-mismatch", message));
        }
        let Some(value) = declarator.expressions().next() else {
            let message = format!("the parameter `{}` has no value", name.text());
            return Err(self.error(name.place(), "invalid-value", message));
        };
        let context =
            Context { region: Region::Constant, condition: Variability::Constant, ..self.context };
        let mut default = self.with(context, |unit| {
            if dimensions.is_empty() {
                return Ok(vec![unit.expression(value)?]);
            }
            unit.array_values(value, &sizes(&dimensions), common.ty)
        })?;
        let ty = common.ty.unwrap_or_else(|| match &given {
            Some(given) => given.values[0].ty(),
            None => self.ty(default[0]),
        });
        for value in &mut default {
            // The text and the number of a parameter without a type may
            // stand for each other.
            let foreign = (self.ty(*value) == Type::String) != (ty == Type::String);
            if common.ty.is_some() || !foreign {
                *value = self.convert(*value, ty)?;
            }
        }
        let known = self.known_parameter(name.text()).filter(|_| dimensions.is_empty());
        let values = match &given {
            // Both sides have the same value, also after a `defparam`.
            _ if known.is_some() => {
                known.iter().filter_map(|value| value.convert(ty)).take(1).collect()
            }
            Some(given) => self.given_values(given, name, &sizes(&dimensions), ty)?,
            None => default.iter().map(|id| self.evaluate(*id)).collect::<Outcome<_>>()?,
        };
        let mut ranges = Vec::new();
        for range in declarator.all(Kind::ValueRange) {
            ranges.push(self.value_range(range, ty)?);
        }
        let [description, units] = common.texts.clone();
        let parameter = Parameter {
            name: full,
            ty,
            dimensions,
            values,
            // Within a function the expressions are not those of the module.
            default: if self.result.is_some() { Vec::new() } else { default },
            given: given.is_some(),
            local: common.local,
            ranges,
            description,
            units,
            place: name.place(),
        };
        self.check_range(&parameter, declarator, given.as_ref())?;
        self.module.parameters.push(parameter);
        Ok(ParameterId::new(self.module.parameters.len() - 1))
    }

    /// Whether a parameter needs something that only the digital side has,
    /// such as bits.
    fn is_beyond(&self, node: Node<'t>, declarator: Node<'t>) -> bool {
        self.is_shared()
            && (node.child(Kind::Dimension).is_some()
                || declarator.child(Kind::ValueRange).is_none())
    }

    /// A parameter with the value that the digital side has calculated.
    fn taken_parameter(
        &mut self,
        common: &Common<'t>,
        name: Leaf<'t>,
        value: Value,
    ) -> ParameterId {
        let [description, units] = common.texts.clone();
        let default = vec![self.literal(value.clone(), name.place())];
        let parameter = Parameter {
            name: self.full_name(name.text()),
            ty: value.ty(),
            dimensions: Vec::new(),
            default,
            values: vec![value],
            given: false,
            local: common.local,
            ranges: Vec::new(),
            description,
            units,
            place: name.place(),
        };
        self.module.parameters.push(parameter);
        ParameterId::new(self.module.parameters.len() - 1)
    }

    /// The value that the instance gives to a parameter.
    fn given_value(&mut self, full: &str, local: bool, name: Leaf<'t>) -> Outcome<Option<Given>> {
        let Some(index) = self.given.iter().rposition(|given| given.name == full) else {
            return Ok(None);
        };
        self.used[index] = true;
        let given = self.given[index].clone();
        if local {
            let message = format!("`{full}` of `{}` is a `localparam`", self.path);
            let error = Diagnostic::error("unknown-parameter", message);
            let error = self.session.at(error, given.place, "cannot be set here");
            self.session.push(self.session.at(error, name.place(), "declared here"));
            return Err(Reported);
        }
        Ok(Some(given))
    }

    fn given_values(
        &self,
        given: &Given,
        name: Leaf<'t>,
        sizes: &[usize],
        ty: Type,
    ) -> Outcome<Vec<Value>> {
        let fail = |code: &'static str, message: String| {
            let error = Diagnostic::error(code, message);
            let error = self.session.at(error, given.place, "given here");
            Err(self.session.push(self.session.at(error, name.place(), "declared here")))
        };
        let same_number = given.values.len() == sizes.iter().product::<usize>();
        if given.sizes != sizes && !(given.flat && same_number) {
            let shape = |sizes: &[usize]| match sizes {
                [] => "a single value".to_owned(),
                _ => {
                    sizes.iter().map(ToString::to_string).collect::<Vec<_>>().join(" x ")
                        + " values"
                }
            };
            let (found, expected) = (shape(&given.sizes), shape(sizes));
            let message =
                format!("`{}` of `{}` has {expected}, not {found}", name.text(), self.path);
            return fail("wrong-size", message);
        }
        let mut result = Vec::with_capacity(given.values.len());
        for value in &given.values {
            let Some(converted) = value.convert(ty) else {
                let message = format!(
                    "`{}` of `{}` has the type {ty} and cannot be {value}",
                    name.text(),
                    self.path
                );
                return fail("type-mismatch", message);
            };
            result.push(converted);
        }
        Ok(result)
    }

    fn value_range(&mut self, node: Node<'t>, ty: Type) -> Outcome<ValueRange> {
        let exclude = node.has("exclude");
        let limits: Vec<Node<'t>> = node.expressions().collect();
        let values = match limits.as_slice() {
            [low, high] => {
                if ty == Type::String {
                    let message =
                        "a text can only be compared with a list such as `'{\"a\", \"b\"}`";
                    return Err(self.error(node.place(), "invalid-range", message));
                }
                let (low, high) = (self.limit(*low)?, self.limit(*high)?);
                if low >= high {
                    let message = "the first limit must be below the second";
                    return Err(self.error(node.place(), "invalid-range", message));
                }
                let (with_low, with_high) = (node.has("["), node.has("]"));
                RangeValues::Between { low, with_low, high, with_high }
            }
            [list] if list.kind() == Kind::Pattern => {
                let mut values = Vec::new();
                for value in list.expressions() {
                    values.push(self.range_value(value, ty)?);
                }
                RangeValues::List(values)
            }
            [value] if exclude => RangeValues::List(vec![self.range_value(*value, ty)?]),
            _ => {
                let message = "`from` needs a range such as `(0:inf)` or a list such as `'{1, 2}`";
                return Err(self.error(node.place(), "invalid-range", message));
            }
        };
        Ok(ValueRange { exclude, values })
    }

    fn range_value(&mut self, node: Node<'t>, ty: Type) -> Outcome<Value> {
        let value = self.constant(node)?;
        if (value.ty() == Type::String) != (ty == Type::String) {
            let message = format!("{value} can never be equal to a value of type {ty}");
            return Err(self.error(node.place(), "type-mismatch", message));
        }
        Ok(value)
    }

    /// A limit of a range, which may be infinite.
    fn limit(&mut self, node: Node<'t>) -> Outcome<f64> {
        let signed = node.kind() == Kind::Unary && node.leaves().all(|sign| sign.is("-"));
        let inner = if signed { node.expressions().next().unwrap_or(node) } else { node };
        if inner.kind() == Kind::Infinity {
            let negative = signed && node.leaves().count() % 2 == 1;
            return Ok(if negative { f64::NEG_INFINITY } else { f64::INFINITY });
        }
        Ok(self.constant_as(node, Type::Real)?.real().unwrap_or(0.0))
    }

    fn check_range(
        &mut self,
        parameter: &Parameter,
        declarator: Node<'t>,
        given: Option<&Given>,
    ) -> Outcome {
        let wrong = parameter.values.iter().find(|value| !parameter.permits(value));
        let Some(value) =
            wrong.filter(|_| self.instantiated || given.is_some_and(|given| given.fixed))
        else {
            return Ok(());
        };
        let ranges: Vec<String> = declarator.all(Kind::ValueRange).map(Node::text).collect();
        let message = format!(
            "the parameter `{}` of `{}` cannot be {value}, only a value {}",
            parameter.name,
            self.path,
            ranges.join(" ")
        );
        let mut error = Diagnostic::error("parameter-range", message);
        if let Some(given) = given {
            error = self.session.at(error, given.place, "given here");
        }
        error = self.session.at(error, parameter.place, "declared here");
        match &mut self.refused {
            Some(refused) => refused.push(error),
            None => {
                self.session.push(error);
            }
        }
        Err(Reported)
    }

    pub fn variables(&mut self, node: Node<'t>, attributes: &[Node<'t>]) {
        // The digital side has those that no analog block assigns.
        let names: Vec<Leaf<'t>> = node.all(Kind::Declarator).filter_map(Node::name).collect();
        let digital = |unit: &Self, name: Leaf<'t>| {
            unit.is_shared()
                && matches!(unit.known_name(name.text()), Some(crate::mixed::Known::Digital(_)))
        };
        let (digital, own): (Vec<_>, Vec<_>) =
            names.into_iter().partition(|name| digital(self, *name));
        for name in &digital {
            self.digital_name(*name);
        }
        if own.is_empty() {
            return;
        }
        let ty = match node.leaves().next().map(Leaf::raw) {
            Some("integer") => Some(Type::Integer),
            Some("real") => Some(Type::Real),
            Some("string") => Some(Type::String),
            other => {
                let what = format!("the type `{}`", other.unwrap_or_default());
                self.session.digital(node.place(), &what);
                None
            }
        };
        let wrong = node.child(Kind::Dimension).or(node.child(Kind::TypeName));
        if let (Some(wrong), Some(_)) = (wrong, ty) {
            let message = "a range of a variable stands after its name";
            let message = if wrong.kind() == Kind::Dimension {
                message
            } else {
                "a variable has no discipline here"
            };
            self.error(wrong.place(), "misplaced", message);
        }
        let texts = self.description(attributes);
        for declarator in node.all(Kind::Declarator) {
            let Some(name) = declarator.name() else { continue };
            if digital.iter().any(|own| own.place() == name.place()) {
                continue;
            }
            let symbol = match ty.ok_or(Reported).and_then(|ty| self.variable(ty, declarator)) {
                Ok(mut variable) => {
                    variable.output = self.scope == 0 && texts.iter().any(Option::is_some);
                    [variable.description, variable.units] = texts.clone();
                    self.module.body.variables.push(variable);
                    Symbol::Variable(VariableId::new(self.module.body.variables.len() - 1))
                }
                Err(Reported) => Symbol::Failed,
            };
            let _ = self.declare(name.text(), symbol, name.place());
        }
    }

    fn variable(&mut self, ty: Type, declarator: Node<'t>) -> Outcome<Variable> {
        let name = declarator.name().ok_or(Reported)?;
        let dimensions = self.dimensions(declarator)?;
        let length = dimensions.iter().map(|range| range.len()).product();
        self.session.reserve(length, name.place())?;
        let initial = match declarator.expressions().next() {
            None => vec![Value::zero(ty); length],
            Some(value) if dimensions.is_empty() => vec![self.constant_as(value, ty)?],
            Some(value) => self.constant_array(value, &sizes(&dimensions), ty)?,
        };
        Ok(Variable {
            name: self.full_name(name.text()),
            ty,
            dimensions,
            initial,
            output: false,
            description: None,
            units: None,
            place: name.place(),
        })
    }

    /// The constant elements of an array.
    pub fn constant_array(
        &mut self,
        node: Node<'t>,
        sizes: &[usize],
        ty: Type,
    ) -> Outcome<Vec<Value>> {
        self.known(|unit| {
            let values = unit.array_values(node, sizes, Some(ty))?;
            values.into_iter().map(|id: ExpressionId| unit.evaluate(id)).collect()
        })
    }
}
