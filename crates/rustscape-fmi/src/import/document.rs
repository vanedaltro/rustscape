//! Reads `modelDescription.xml` of FMI 2.0 and 3.0.

use std::collections::{HashMap, HashSet};
use std::str::FromStr;
use std::sync::Arc;

use roxmltree::{Document, Node, ParsingOptions};
use rustscape_ir::{Diagnostic, Origin};

use super::quantity::Conversion;

/// Elements and texts that a description may have. Each needs much more memory
/// than its few bytes in the file. This is enough for a million variables.
const MOST_NODES: u32 = 5_000_000;

/// Numbers that one variable may have.
const MOST_ELEMENTS: usize = 1 << 20;

/// The version of the standard that a unit follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Version {
    /// FMI 2.0.
    Two,
    /// FMI 3.0.
    Three,
}

/// The type of a variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum Type {
    Float64,
    Float32,
    Int8,
    UInt8,
    Int16,
    UInt16,
    Int32,
    UInt32,
    Int64,
    UInt64,
    Boolean,
    String,
    Binary,
    Clock,
}

impl Type {
    /// Whether it can take part in equations.
    pub fn is_number(self) -> bool {
        !matches!(self, Self::String | Self::Binary | Self::Clock)
    }

    pub fn is_real(self) -> bool {
        matches!(self, Self::Float64 | Self::Float32)
    }

    /// The least and the largest value of an integer type.
    pub fn range(self) -> Option<(f64, f64)> {
        Some(match self {
            Self::Int8 => (f64::from(i8::MIN), f64::from(i8::MAX)),
            Self::UInt8 => (0.0, f64::from(u8::MAX)),
            Self::Int16 => (f64::from(i16::MIN), f64::from(i16::MAX)),
            Self::UInt16 => (0.0, f64::from(u16::MAX)),
            Self::Int32 => (f64::from(i32::MIN), f64::from(i32::MAX)),
            Self::UInt32 => (0.0, f64::from(u32::MAX)),
            // The largest numbers that are exact and still in range.
            Self::Int64 => (-9_223_372_036_854_775_808.0, 9_223_372_036_854_774_784.0),
            Self::UInt64 => (0.0, 18_446_744_073_709_549_568.0),
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Independent,
    Parameter,
    /// Follows from parameters.
    CalculatedParameter,
    StructuralParameter,
    Input,
    Output,
    Local,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Change {
    Constant,
    Fixed,
    Tunable,
    Discrete,
    Continuous,
}

#[derive(Debug, Clone)]
pub struct Variable {
    pub name: String,
    pub reference: u32,
    pub kind: Type,
    pub role: Role,
    pub change: Change,
    /// Whether its value at the start can be chosen before a run.
    pub settable: bool,
    /// The values at the start, if there are any. One value stands for all
    /// elements.
    pub start: Option<Vec<f64>>,
    /// The size of each dimension.
    pub dims: Vec<usize>,
    pub unit: Conversion,
    /// Typical size in its own unit.
    pub nominal: Option<f64>,
    pub description: String,
    /// The position of the variable that this one is the derivative of.
    pub derivative_of: Option<usize>,
    pub origin: Origin,
}

impl Variable {
    /// How many numbers it has.
    pub fn count(&self) -> usize {
        self.dims.iter().product()
    }

    /// The value of an element at the start.
    pub fn start_of(&self, element: usize) -> Option<f64> {
        let start = self.start.as_ref()?;
        start.get(if start.len() == 1 { 0 } else { element }).copied()
    }
}

/// An output or derivative and what it depends on.
#[derive(Debug, Clone)]
pub struct Unknown {
    /// Its position among the variables.
    pub variable: usize,
    /// The positions of the variables that it depends on, or `None` if nothing
    /// is known about that.
    pub depends: Option<Vec<usize>>,
}

/// What the unit says about one of its interfaces.
#[derive(Debug, Clone, Default)]
#[allow(clippy::struct_excessive_bools, reason = "each is an attribute of the description")]
pub struct Interface {
    /// The name of its library.
    pub library: String,
    pub can_save: bool,
    pub once_per_process: bool,
    pub needs_completed_step: bool,
    /// The step of the solver inside.
    pub internal_step: Option<f64>,
    pub needs_other_tool: bool,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Experiment {
    pub start: Option<f64>,
    pub stop: Option<f64>,
    pub tolerance: Option<f64>,
    pub step: Option<f64>,
}

/// Everything about a unit that matters for using it.
#[derive(Debug, Clone)]
pub struct Description {
    pub version: Version,
    pub name: String,
    pub text: String,
    pub token: String,
    pub tool: String,
    pub exchange: Option<Interface>,
    pub simulation: Option<Interface>,
    /// Whether it can be run by a schedule of the importing tool.
    pub scheduled: bool,
    pub experiment: Experiment,
    pub variables: Vec<Variable>,
    pub outputs: Vec<Unknown>,
    /// The derivatives, in the order of the states.
    pub derivatives: Vec<Unknown>,
    /// How many event indicators there are.
    pub indicators: usize,
    /// Categories of messages about errors.
    pub error_categories: Vec<String>,
    pub notes: Vec<Diagnostic>,
}

type Outcome<T> = Result<T, Diagnostic>;

/// Units and nominal values of a declared type.
#[derive(Debug, Clone, Default)]
struct Declared {
    unit: Option<String>,
    display: Option<String>,
    relative: bool,
    nominal: Option<f64>,
}

struct Reader {
    /// Where each line begins.
    lines: Vec<usize>,
    file: Arc<str>,
    /// The positions of variables by their reference, for FMI 3.0.
    places: HashMap<u32, usize>,
    version: Version,
    units: HashMap<String, Conversion>,
    /// Units with one of their units for display.
    displays: HashMap<(String, String), Conversion>,
    types: HashMap<String, Declared>,
    notes: Vec<Diagnostic>,
}

/// Lists of numbers and truth values.
fn values(text: &str, kind: Type) -> Option<Vec<f64>> {
    let one = |part: &str| match (kind, part) {
        (Type::Boolean, "true" | "1") => Some(1.0),
        (Type::Boolean, "false" | "0") => Some(0.0),
        (Type::Boolean, _) => None,
        _ => part.parse::<f64>().ok(),
    };
    text.split_ascii_whitespace().map(one).collect()
}

impl<'a, 'input: 'a> Reader {
    fn origin(&self, node: Node<'_, '_>) -> Origin {
        // Descriptions can have a hundred thousand variables, so the lines are
        // not counted for each.
        let start = node.range().start;
        let line = self.lines.partition_point(|begin| *begin <= start).max(1);
        let column = start - self.lines[line - 1] + 1;
        let number = |value: usize| u32::try_from(value).unwrap_or(u32::MAX);
        let file = Arc::clone(&self.file);
        Origin::Source { file, line: number(line), column: number(column) }
    }

    fn fail(&self, node: Node<'_, '_>, text: impl Into<String>) -> Diagnostic {
        let label = format!("in this `{}`", node.tag_name().name());
        Diagnostic::error("invalid-fmu", text).at(&self.origin(node), label)
    }

    /// An attribute that is a number, a truth value or similar.
    fn read<T: FromStr>(&self, node: Node<'_, '_>, name: &str) -> Outcome<Option<T>> {
        let Some(text) = node.attribute(name) else { return Ok(None) };
        let value = text.trim().parse().map(Some);
        value.map_err(|_| self.fail(node, format!("`{name}` cannot be `{}`", short(text))))
    }

    fn flag(&self, node: Node<'_, '_>, name: &str) -> Outcome<bool> {
        match node.attribute(name).map(str::trim) {
            None | Some("false" | "0") => Ok(false),
            Some("true" | "1") => Ok(true),
            Some(text) => Err(self.fail(node, format!("`{name}` cannot be `{}`", short(text)))),
        }
    }

    fn needed(&self, node: Node<'a, 'input>, name: &str) -> Outcome<&'a str> {
        node.attribute(name).ok_or_else(|| self.fail(node, format!("`{name}` is missing")))
    }

    fn finite(&self, node: Node<'_, '_>, name: &str) -> Outcome<Option<f64>> {
        match self.read::<f64>(node, name)? {
            Some(value) if !value.is_finite() => {
                Err(self.fail(node, format!("`{name}` must be a finite number")))
            }
            other => Ok(other),
        }
    }

    // --- Units and types

    fn read_units(&mut self, root: Node<'a, 'input>) -> Outcome<()> {
        for unit in children(root, "UnitDefinitions").flat_map(|list| children(list, "Unit")) {
            let name = self.needed(unit, "name")?.to_owned();
            let Some(base) = children(unit, "BaseUnit").next() else { continue };
            let mut exponents = [0; 8];
            for (exponent, symbol) in exponents.iter_mut().zip(Conversion::BASE) {
                *exponent = self.read::<i32>(base, symbol)?.unwrap_or(0);
            }
            let factor = self.finite(base, "factor")?.unwrap_or(1.0);
            let offset = self.finite(base, "offset")?.unwrap_or(0.0);
            if factor == 0.0 {
                return Err(self.fail(base, "`factor` cannot be zero"));
            }
            match Conversion::new(&name, exponents, factor, offset) {
                Some(conversion) => {
                    for own in children(unit, "DisplayUnit") {
                        let display = self.needed(own, "name")?.to_owned();
                        let factor = self.finite(own, "factor")?.unwrap_or(1.0);
                        let offset = self.finite(own, "offset")?.unwrap_or(0.0);
                        let inverse = self.flag(own, "inverse")?;
                        let shown = conversion.displayed(&display, factor, offset, inverse);
                        self.displays.insert((name.clone(), display), shown);
                    }
                    self.units.insert(name, conversion);
                }
                None => return Err(self.fail(base, "the exponents are too large")),
            }
        }
        Ok(())
    }

    fn read_types(&mut self, root: Node<'a, 'input>) -> Outcome<()> {
        for list in children(root, "TypeDefinitions") {
            for entry in list.children().filter(Node::is_element) {
                let name = self.needed(entry, "name")?.to_owned();
                // FMI 2.0 has the properties in an element inside.
                let own = match self.version {
                    Version::Two => entry.children().find(Node::is_element),
                    Version::Three => Some(entry),
                };
                if let Some(own) = own {
                    let declared = self.declared(own, Declared::default())?;
                    self.types.insert(name, declared);
                }
            }
        }
        Ok(())
    }

    /// The properties that a variable has itself or gets from its type.
    fn declared(&self, node: Node<'a, 'input>, from: Declared) -> Outcome<Declared> {
        let relative = match node.attribute("relativeQuantity") {
            Some(_) => self.flag(node, "relativeQuantity")?,
            None => from.relative,
        };
        Ok(Declared {
            unit: node.attribute("unit").map(str::to_owned).or(from.unit),
            display: node.attribute("displayUnit").map(str::to_owned).or(from.display),
            relative,
            nominal: self.finite(node, "nominal")?.or(from.nominal),
        })
    }

    fn conversion(&mut self, node: Node<'_, '_>, declared: &Declared) -> Conversion {
        let Some(name) = declared.unit.as_deref().filter(|name| !name.trim().is_empty()) else {
            return Conversion::none();
        };
        // A unit without a definition may still be a common one.
        let display = declared.display.clone().map(|display| (name.to_owned(), display));
        let shown = display.and_then(|both| self.displays.get(&both));
        let known = shown.or_else(|| self.units.get(name)).cloned();
        let known = known.or_else(|| Conversion::named(name));
        if let Some(conversion) = known {
            return if declared.relative { conversion.relative() } else { conversion };
        }
        let text = format!(
            "nothing says what the unit `{}` is; variables with it are plain numbers",
            short(name)
        );
        let origin = self.origin(node);
        self.notes.push(Diagnostic::warning("unknown-unit", text).at(&origin, "used here"));
        self.units.insert(name.to_owned(), Conversion::none());
        Conversion::none()
    }

    // --- Variables

    fn variable(&mut self, node: Node<'a, 'input>) -> Outcome<Option<Variable>> {
        // In FMI 2.0 the type is an element inside.
        let (own, tag) = match self.version {
            Version::Two => {
                let inner = node.children().filter(Node::is_element);
                let types = ["Real", "Integer", "Boolean", "String", "Enumeration"];
                let found = inner.clone().find(|inner| types.contains(&inner.tag_name().name()));
                let own = found.ok_or_else(|| self.fail(node, "the type is missing"))?;
                (own, own.tag_name().name())
            }
            Version::Three => (node, node.tag_name().name()),
        };
        let kind = match tag {
            "Real" | "Float64" => Type::Float64,
            "Float32" => Type::Float32,
            "Int8" => Type::Int8,
            "UInt8" => Type::UInt8,
            "Int16" => Type::Int16,
            "UInt16" => Type::UInt16,
            "Enumeration" if self.version == Version::Three => Type::Int64,
            "Integer" | "Int32" | "Enumeration" => Type::Int32,
            "UInt32" => Type::UInt32,
            "Int64" => Type::Int64,
            "UInt64" => Type::UInt64,
            "Boolean" => Type::Boolean,
            "String" => Type::String,
            "Binary" => Type::Binary,
            "Clock" => Type::Clock,
            _ => return Ok(None),
        };
        let name = self.needed(node, "name")?.to_owned();
        self.needed(node, "valueReference")?;
        let reference = self.read(node, "valueReference")?.unwrap_or(0);
        let role = self.role(node)?;
        let change = self.change(node, kind, role)?;
        let settable = self.settable(node, role, change)?;
        let from = own.attribute("declaredType").and_then(|name| self.types.get(name));
        let declared = self.declared(own, from.cloned().unwrap_or_default())?;
        let start = match own.attribute("start") {
            Some(text) if kind.is_number() => Some(values(text, kind).ok_or_else(|| {
                self.fail(node, format!("`{name}` cannot start with `{}`", short(text)))
            })?),
            _ => None,
        };
        Ok(Some(Variable {
            reference,
            kind,
            role,
            change,
            settable,
            start,
            dims: Vec::new(),
            unit: self.conversion(node, &declared),
            nominal: declared.nominal.filter(|nominal| *nominal != 0.0).map(f64::abs),
            description: node.attribute("description").unwrap_or_default().to_owned(),
            derivative_of: None,
            origin: self.origin(node),
            name,
        }))
    }

    fn role(&self, node: Node<'_, '_>) -> Outcome<Role> {
        Ok(match node.attribute("causality").unwrap_or("local") {
            "independent" => Role::Independent,
            "parameter" => Role::Parameter,
            "calculatedParameter" => Role::CalculatedParameter,
            "structuralParameter" => Role::StructuralParameter,
            "input" => Role::Input,
            "output" => Role::Output,
            "local" | "dependent" => Role::Local,
            other => {
                return Err(self.fail(node, format!("`causality` cannot be `{}`", short(other))));
            }
        })
    }

    fn change(&self, node: Node<'_, '_>, kind: Type, role: Role) -> Outcome<Change> {
        let parameter =
            matches!(role, Role::Parameter | Role::CalculatedParameter | Role::StructuralParameter);
        Ok(match node.attribute("variability") {
            Some("constant") => Change::Constant,
            Some("fixed") => Change::Fixed,
            Some("tunable") => Change::Tunable,
            // Numbers that are not real cannot change continuously.
            None if parameter => Change::Fixed,
            Some("continuous") | None if kind.is_real() => Change::Continuous,
            Some("discrete" | "continuous") | None => Change::Discrete,
            Some(other) => {
                return Err(self.fail(node, format!("`variability` cannot be `{}`", short(other))));
            }
        })
    }

    fn settable(&self, node: Node<'_, '_>, role: Role, change: Change) -> Outcome<bool> {
        let settable = match node.attribute("initial") {
            Some("exact" | "approx") => true,
            Some("calculated") => false,
            None => matches!(role, Role::Parameter | Role::StructuralParameter),
            Some(other) => {
                return Err(self.fail(node, format!("`initial` cannot be `{}`", short(other))));
            }
        };
        Ok(settable && change != Change::Constant)
    }

    /// Reads the variables, then what refers to other variables.
    fn read_variables(&mut self, root: Node<'a, 'input>) -> Outcome<Vec<Variable>> {
        let mut variables = Vec::new();
        let mut nodes = Vec::new();
        let mut names = HashSet::new();
        for list in children(root, "ModelVariables") {
            for node in list.children().filter(Node::is_element) {
                if let Some(variable) = self.variable(node)? {
                    if !names.insert(variable.name.clone()) {
                        let text = format!("there are two variables `{}`", short(&variable.name));
                        return Err(self.fail(node, text));
                    }
                    variables.push(variable);
                    nodes.push(node);
                }
            }
        }
        self.places = variables.iter().enumerate().map(|(k, own)| (own.reference, k)).collect();
        for (k, node) in nodes.into_iter().enumerate() {
            let mut dims = Vec::new();
            for dimension in children(node, "Dimension") {
                let size = match self.read::<u32>(dimension, "valueReference")? {
                    None => self.read::<f64>(dimension, "start")?,
                    // The sizes that the unit has before anybody changes them.
                    Some(reference) => {
                        let other = self.places.get(&reference).map(|k| &variables[*k]);
                        other.and_then(|other| other.start.as_ref()?.first().copied())
                    }
                };
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                match size.filter(|size| (0.0..=1e6).contains(size) && size.fract() == 0.0) {
                    Some(size) => dims.push(size as usize),
                    None => return Err(self.fail(dimension, "the size is not known or too large")),
                }
            }
            let count = dims.iter().try_fold(1_usize, |all, size| all.checked_mul(*size));
            if count.is_none_or(|count| count > MOST_ELEMENTS) {
                let text =
                    format!("`{}` has more than {MOST_ELEMENTS} elements", variables[k].name);
                return Err(self.fail(node, text));
            }
            let own = match self.version {
                Version::Two => node.children().find(|inner| inner.has_attribute("derivative")),
                Version::Three => Some(node),
            };
            let derivative = match own {
                Some(own) => self.read::<u32>(own, "derivative")?,
                None => None,
            };
            let derivative_of = match (derivative, self.version) {
                (None, _) => None,
                // Counted from one.
                (Some(place), Version::Two) => (place as usize)
                    .checked_sub(1)
                    .filter(|place| *place < variables.len())
                    .ok_or_else(|| self.fail(node, "`derivative` names no variable"))?
                    .into(),
                (Some(reference), Version::Three) => Some(
                    *self
                        .places
                        .get(&reference)
                        .ok_or_else(|| self.fail(node, "`derivative` names no variable"))?,
                ),
            };
            let variable = &mut variables[k];
            (variable.dims, variable.derivative_of) = (dims, derivative_of);
            let count = variable.count();
            if let Some(start) = &variable.start
                && start.len() != 1
                && start.len() != count
            {
                let text = format!(
                    "`{}` has {count} elements but {} values at the start",
                    variable.name,
                    start.len()
                );
                return Err(self.fail(node, text));
            }
        }
        Ok(variables)
    }

    // --- The structure

    /// Outputs or derivatives with what they depend on.
    fn unknown(&self, node: Node<'a, 'input>, variables: &[Variable]) -> Outcome<Unknown> {
        let find = |text: &str| -> Option<usize> {
            let number: u32 = text.parse().ok()?;
            match self.version {
                Version::Two => {
                    (number as usize).checked_sub(1).filter(|place| *place < variables.len())
                }
                Version::Three => self.places.get(&number).copied(),
            }
        };
        let name = match self.version {
            Version::Two => "index",
            Version::Three => "valueReference",
        };
        let variable = find(self.needed(node, name)?.trim())
            .ok_or_else(|| self.fail(node, format!("`{name}` names no variable")))?;
        let depends = match node.attribute("dependencies") {
            None => None,
            Some(text) => {
                let list = text.split_ascii_whitespace().map(find).collect::<Option<Vec<_>>>();
                let list = list.ok_or_else(|| {
                    self.fail(node, "`dependencies` contains something that is no variable")
                })?;
                Some(list)
            }
        };
        Ok(Unknown { variable, depends })
    }

    fn unknowns(
        &self,
        structure: Option<Node<'a, 'input>>,
        (list, single): (&str, &str),
        variables: &[Variable],
    ) -> Outcome<Vec<Unknown>> {
        let Some(structure) = structure else { return Ok(Vec::new()) };
        let nodes: Vec<Node<'a, 'input>> = match self.version {
            Version::Two => {
                children(structure, list).flat_map(|list| children(list, "Unknown")).collect()
            }
            Version::Three => children(structure, single).collect(),
        };
        nodes.into_iter().map(|node| self.unknown(node, variables)).collect()
    }

    fn interface(&self, root: Node<'a, 'input>, name: &str) -> Outcome<Option<Interface>> {
        let Some(node) = children(root, name).next() else { return Ok(None) };
        let library = self.needed(node, "modelIdentifier")?;
        // It becomes part of a path.
        let fine = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.');
        if library.is_empty() || library.starts_with('.') || !library.chars().all(fine) {
            let text = format!("`modelIdentifier` cannot be `{}`", short(library));
            return Err(self.fail(node, text));
        }
        let save = match self.version {
            Version::Two => "canGetAndSetFMUstate",
            Version::Three => "canGetAndSetFMUState",
        };
        let needs_completed_step = match (self.version, node) {
            (Version::Two, node) => !self.flag(node, "completedIntegratorStepNotNeeded")?,
            (Version::Three, node) if node.has_attribute("needsCompletedIntegratorStep") => {
                self.flag(node, "needsCompletedIntegratorStep")?
            }
            _ => true,
        };
        Ok(Some(Interface {
            library: library.to_owned(),
            can_save: self.flag(node, save)?,
            once_per_process: self.flag(node, "canBeInstantiatedOnlyOncePerProcess")?,
            needs_completed_step,
            internal_step: self.finite(node, "fixedInternalStepSize")?.filter(|step| *step > 0.0),
            needs_other_tool: self.flag(node, "needsExecutionTool")?,
        }))
    }

    fn experiment(&self, root: Node<'a, 'input>) -> Outcome<Experiment> {
        let Some(node) = children(root, "DefaultExperiment").next() else {
            return Ok(Experiment::default());
        };
        let positive = |name| Outcome::Ok(self.finite(node, name)?.filter(|value| *value > 0.0));
        Ok(Experiment {
            start: self.finite(node, "startTime")?,
            stop: self.finite(node, "stopTime")?,
            tolerance: positive("tolerance")?,
            step: positive("stepSize")?,
        })
    }

    fn indicators(
        &self,
        root: Node<'a, 'input>,
        structure: Option<Node<'a, 'input>>,
        variables: &[Variable],
    ) -> Outcome<usize> {
        match self.version {
            Version::Two => {
                let count = self.read::<u32>(root, "numberOfEventIndicators")?.unwrap_or(0);
                if count as usize > MOST_ELEMENTS {
                    let text = format!("there are more than {MOST_ELEMENTS} event indicators");
                    return Err(self.fail(root, text));
                }
                Ok(count as usize)
            }
            Version::Three => {
                let list = self.unknowns(structure, ("", "EventIndicator"), variables)?;
                Ok(list.iter().map(|own| variables[own.variable].count()).sum())
            }
        }
    }
}

/// The beginning of a text for a message.
fn short(text: &str) -> String {
    let clean: String =
        text.chars().take(60).map(|c| if c.is_control() { ' ' } else { c }).collect();
    if text.chars().count() > 60 { clean + "..." } else { clean }
}

fn children<'a, 'input: 'a>(
    node: Node<'a, 'input>,
    name: &str,
) -> impl Iterator<Item = Node<'a, 'input>> + use<'a, 'input> {
    let name = name.to_owned();
    node.children().filter(move |child| child.is_element() && child.tag_name().name() == name)
}

impl Description {
    /// Reads a description. `file` names it in messages.
    pub fn parse(file: &str, text: &str) -> Outcome<Self> {
        let file: Arc<str> = file.into();
        let options = ParsingOptions { nodes_limit: MOST_NODES, ..ParsingOptions::default() };
        let document = Document::parse_with_options(text, options).map_err(|problem| {
            let place = problem.pos();
            let origin =
                Origin::Source { file: Arc::clone(&file), line: place.row, column: place.col };
            Diagnostic::error("invalid-fmu", "the description of the unit is not valid XML")
                .at(&origin, problem.to_string())
        })?;
        let root = document.root_element();
        let mut reader = Reader {
            lines: std::iter::once(0)
                .chain(text.match_indices('\n').map(|(place, _)| place + 1))
                .collect(),
            file,
            places: HashMap::new(),
            version: Version::Two,
            units: HashMap::new(),
            displays: HashMap::new(),
            types: HashMap::new(),
            notes: Vec::new(),
        };
        if root.tag_name().name() != "fmiModelDescription" {
            return Err(reader.fail(root, "this does not describe a unit of FMI"));
        }
        let version = reader.needed(root, "fmiVersion")?;
        reader.version = match version.trim().split(['.', '-']).next() {
            Some("2") => Version::Two,
            Some("3") => Version::Three,
            _ => {
                let text =
                    format!("FMI {} is not supported; units of 2.0 and 3.0 are", short(version));
                return Err(Diagnostic::error("unsupported-fmu", text)
                    .at(&reader.origin(root), "says this"));
            }
        };
        reader.whole(root)
    }
}

impl<'a, 'input: 'a> Reader {
    fn whole(mut self, root: Node<'a, 'input>) -> Outcome<Description> {
        self.read_units(root)?;
        self.read_types(root)?;
        let variables = self.read_variables(root)?;
        let structure = children(root, "ModelStructure").next();
        let outputs = self.unknowns(structure, ("Outputs", "Output"), &variables)?;
        let derivatives =
            self.unknowns(structure, ("Derivatives", "ContinuousStateDerivative"), &variables)?;
        for own in &derivatives {
            let derivative = &variables[own.variable];
            let state = derivative.derivative_of.map(|state| &variables[state]);
            if state
                .is_none_or(|state| state.count() != derivative.count() || !state.kind.is_real())
            {
                let text = format!("`{}` is no derivative of a state", derivative.name);
                return Err(Diagnostic::error("invalid-fmu", text)
                    .at(&derivative.origin, "is in the list of derivatives"));
            }
        }
        let token = match self.version {
            Version::Two => "guid",
            Version::Three => "instantiationToken",
        };
        let categories = children(root, "LogCategories")
            .flat_map(|list| children(list, "Category"))
            .filter_map(|category| category.attribute("name"))
            .filter(|name| ["logStatusError", "logStatusFatal", "logStatusDiscard"].contains(name));
        let text = |name: &str| root.attribute(name).unwrap_or_default().to_owned();
        Ok(Description {
            version: self.version,
            name: text("modelName"),
            text: text("description"),
            token: self.needed(root, token)?.to_owned(),
            tool: text("generationTool"),
            exchange: self.interface(root, "ModelExchange")?,
            simulation: self.interface(root, "CoSimulation")?,
            scheduled: children(root, "ScheduledExecution").next().is_some(),
            experiment: self.experiment(root)?,
            indicators: self.indicators(root, structure, &variables)?,
            error_categories: categories.map(str::to_owned).collect(),
            variables,
            outputs,
            derivatives,
            notes: self.notes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(variables: &str) -> Outcome<Description> {
        let text = format!(
            "<fmiModelDescription fmiVersion=\"3.0\" instantiationToken=\"t\">\
             <ModelVariables>{variables}</ModelVariables></fmiModelDescription>"
        );
        Description::parse("x", &text)
    }

    /// Otherwise a file of a few kilobytes could fill the memory.
    #[test]
    fn one_start_for_all_elements_is_stored_once() {
        let array = |start: &str, size: usize| {
            format!(
                "<Float64 name=\"a\" valueReference=\"1\" start=\"{start}\">\
                 <Dimension start=\"{size}\"/></Float64>"
            )
        };
        let found = parse(&array("2.5", 1_000_000)).unwrap();
        let own = &found.variables[0];
        assert_eq!((own.count(), own.start.as_deref()), (1_000_000, Some(&[2.5][..])));
        assert_eq!((own.start_of(0), own.start_of(999_999)), (Some(2.5), Some(2.5)));
        let own = &parse(&array("1 2 3", 3)).unwrap().variables[0];
        assert_eq!((own.start_of(1), own.start_of(3)), (Some(2.0), None));
        for (start, size) in [("1 2", 3), ("", 1), ("1 2", 1)] {
            assert!(parse(&array(start, size)).unwrap_err().message.contains("elements"));
        }
    }

    #[test]
    fn the_number_of_elements_is_limited() {
        let many = "<a/>".repeat(MOST_NODES as usize);
        let error = parse(&many).unwrap_err();
        assert!(error.to_string().contains("nodes limit"), "{error}");
    }
}
