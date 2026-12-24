//! A module while it is being checked: its names and the place reached.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use rustscape_ir::Diagnostic;

use super::elaborate::World;
use super::evaluate::Evaluator;
use super::expression::{Body, Expression, ExpressionId, ExpressionKind, Variability};
use super::instance::{Child, Defparam, Given};
use super::module::{
    BranchId, Direction, Function, FunctionId, InstanceId, Module, NetId, NodeId, ParameterId,
    VariableId,
};
use super::session::Session;
use super::statement::{BlockId, EventId};
use super::structure::{RemoteNet, StaticModule};
use super::system::SystemValues;
use super::value::{Range, Type, Value};
use crate::report::{Outcome, Reported};
use crate::syntax::{Kind, Node, Place};

/// What a name stands for.
#[derive(Debug, Clone)]
pub(crate) enum Symbol {
    Parameter(ParameterId),
    /// Another name of a parameter, which only instances can use.
    Alias,
    Variable(VariableId),
    Net(NetId),
    /// The branches of a vector and its range, or one branch.
    Branch(Rc<[BranchId]>, Option<Range>),
    Function(FunctionId),
    /// A genvar with its value in the present pass of a loop.
    Genvar(Option<i32>),
    Event(EventId),
    /// A named block or generate block.
    Block(usize, Option<BlockId>),
    /// The blocks of a generate loop with their indices.
    Loop(Rc<[(i32, usize)]>),
    Instance(Option<Range>),
    /// Its declaration has an error, which was reported.
    Failed,
    /// A name of the digital part.
    Digital,
}

/// A region with its own names.
#[derive(Debug, Clone)]
pub(crate) struct Scope<'t> {
    pub parent: Option<usize>,
    /// The names of the blocks around, each followed by a point.
    pub prefix: String,
    pub symbols: HashMap<&'t str, (Symbol, Place)>,
    /// The scope of a function, which cannot see variables outside.
    pub function: bool,
}

/// The kind of place that is being checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Region {
    /// Before the simulation.
    Constant,
    /// The analog block.
    Analog,
    /// `analog initial`
    Initial,
    /// A function.
    Function,
    /// The statement after `@`.
    Event,
    /// The statements of a paramset.
    Paramset,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Context {
    pub region: Region,
    /// How the conditions around the place can change.
    pub condition: Variability,
    /// Within a loop that runs during the simulation.
    pub looping: bool,
    /// `break` and `continue` have a meaning.
    pub breakable: bool,
}

/// What the declarations of a net said so far.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct NetFacts {
    pub direction: Option<Direction>,
    /// `wire` or `tri`.
    pub wire: bool,
}

/// A function that is checked when it is used first, or at the end.
#[derive(Debug, Clone)]
pub(crate) struct FunctionSlot<'t> {
    pub node: Node<'t>,
    pub scope: usize,
    pub state: SlotState,
    /// How its value can change for the same arguments.
    pub variability: Variability,
    /// The longest chain of functions that call each other, itself included.
    pub depth: usize,
}

#[derive(Debug, Clone)]
pub(crate) enum SlotState {
    Waiting,
    Running,
    Done(Rc<Function>),
    Failed,
}

/// Which instance a module is checked for, and all others.
#[derive(Clone)]
pub(crate) struct Position<'s, 't> {
    pub world: Rc<World<'s, 't>>,
    pub instance: InstanceId,
}

/// Parameters by the name of their module.
pub(crate) type Above<'t> = HashMap<String, Rc<StaticModule<'t>>>;

#[derive(Clone)]
pub(crate) struct Unit<'s, 't> {
    pub session: &'s Session<'t>,
    pub module: Module,
    /// The scopes; the first is that of the module.
    pub scopes: Vec<Scope<'t>>,
    /// The present scope.
    pub scope: usize,
    pub context: Context,
    pub functions: Vec<FunctionSlot<'t>>,
    /// Functions that are being checked, each for a call in the one before.
    pub calling: usize,
    pub system: SystemValues,
    /// Which ports are connected.
    pub connected: Vec<bool>,
    /// Branches without a name, by their terminals.
    pub unnamed: HashMap<(NodeId, Option<NodeId>), BranchId>,
    /// Branches for the flow through a port, by the node behind it.
    pub port_branches: HashMap<NodeId, BranchId>,
    pub remote_nodes: HashMap<(InstanceId, NodeId), NodeId>,
    /// The values that the instance gives to parameters, and which of them
    /// found their parameter.
    pub given: Vec<Given>,
    pub used: Vec<bool>,
    /// The name of the instance for messages.
    pub path: String,
    /// Whether an instance or the design uses the module. The default of a
    /// parameter may be out of its range until then.
    pub instantiated: bool,
    /// Collects values out of range instead of reporting them, to choose
    /// between paramsets.
    pub refused: Option<Vec<Diagnostic>>,
    pub net_facts: Vec<NetFacts>,
    /// Branches that need the nets of other instances.
    pub remote_branches: Vec<(usize, Node<'t>)>,
    /// Instances and `defparam`s, which come after all declarations.
    pub waiting: Vec<(usize, Node<'t>)>,
    pub children: Vec<Child<'t>>,
    pub defparams: Vec<Defparam<'t>>,
    pub remote_nets: Vec<RemoteNet<'t>>,
    pub position: Option<Position<'s, 't>>,
    /// Until there is a position: the parameters of the instances around this
    /// one and of the uppermost ones, by the name of their module.
    pub above: Rc<Above<'t>>,
    /// A parameter is being declared, which can only use its own module.
    pub declaring: bool,
    /// The analog blocks with their scopes.
    pub analog: Vec<(usize, Node<'t>)>,
    /// Names that are declared further below.
    pub later: HashMap<&'t str, Place>,
    pub blocks: u32,
    /// The first block that could be within the present event.
    pub event_blocks: u32,
    /// The variable for the value of the present function.
    pub result: Option<(VariableId, Type)>,
    /// In a paramset: the variables of the module, and whether each is no
    /// array.
    pub foreign: HashMap<String, (VariableId, Type, bool)>,
    /// The statements of a paramset are being checked, which can use its
    /// variables, and not the values for the module.
    pub running: bool,
    /// Branches that a statement drives: whether by an indirect
    /// contribution, and where.
    pub driven: HashMap<BranchId, (bool, Place)>,
}

impl<'s, 't> Unit<'s, 't> {
    /// A module without content, for expressions outside modules.
    pub fn empty(session: &'s Session<'t>) -> Self {
        let place = Place { first: 0, last: 0 };
        let module = Module {
            name: "".into(),
            parameters: Vec::new(),
            nets: Vec::new(),
            nodes: Vec::new(),
            ports: Vec::new(),
            branches: Vec::new(),
            functions: Vec::new(),
            events: Vec::new(),
            digital: Vec::new(),
            body: Body::default(),
            initial: Vec::new(),
            default_transition: None,
            timescale: None,
            description: None,
            place,
        };
        let scope =
            Scope { parent: None, prefix: String::new(), symbols: HashMap::new(), function: false };
        Self {
            session,
            module,
            scopes: vec![scope],
            scope: 0,
            context: Context {
                region: Region::Constant,
                condition: Variability::Constant,
                looping: false,
                breakable: false,
            },
            functions: Vec::new(),
            calling: 0,
            system: SystemValues::default(),
            connected: Vec::new(),
            unnamed: HashMap::new(),
            port_branches: HashMap::new(),
            remote_nodes: HashMap::new(),
            given: Vec::new(),
            used: Vec::new(),
            path: String::new(),
            instantiated: true,
            refused: None,
            net_facts: Vec::new(),
            remote_branches: Vec::new(),
            waiting: Vec::new(),
            children: Vec::new(),
            defparams: Vec::new(),
            remote_nets: Vec::new(),
            position: None,
            above: Rc::default(),
            declaring: false,
            analog: Vec::new(),
            later: HashMap::new(),
            blocks: 0,
            event_blocks: 0,
            result: None,
            foreign: HashMap::new(),
            running: false,
            driven: HashMap::new(),
        }
    }

    pub fn error(&self, place: Place, code: &'static str, message: impl Into<String>) -> Reported {
        self.session.error(place, code, message)
    }

    pub fn error_help(
        &self,
        place: Place,
        code: &'static str,
        message: impl Into<String>,
        help: impl Into<String>,
    ) -> Reported {
        self.session.error_help(place, code, message, help)
    }

    /// Adds a scope below the present one.
    pub fn new_scope(&mut self, name: Option<&str>) -> usize {
        let outer = &self.scopes[self.scope].prefix;
        let prefix = name.map_or_else(|| outer.clone(), |name| format!("{outer}{name}."));
        self.scopes.push(Scope {
            parent: Some(self.scope),
            prefix,
            symbols: HashMap::new(),
            function: false,
        });
        self.scopes.len() - 1
    }

    /// Runs `inner` in another scope.
    pub fn within<T>(&mut self, scope: usize, inner: impl FnOnce(&mut Self) -> T) -> T {
        let before = std::mem::replace(&mut self.scope, scope);
        let result = inner(self);
        self.scope = before;
        result
    }

    /// Runs `inner` with a changed context.
    pub fn with<T>(&mut self, context: Context, inner: impl FnOnce(&mut Self) -> T) -> T {
        let before = std::mem::replace(&mut self.context, context);
        let result = inner(self);
        self.context = before;
        result
    }

    /// Declares a name in the present scope.
    pub fn declare(&mut self, name: &'t str, symbol: Symbol, place: Place) -> Outcome {
        if let Some((_, first)) = self.scopes[self.scope].symbols.get(name) {
            return Err(self.session.duplicate(place, name, *first));
        }
        self.scopes[self.scope].symbols.insert(name, (symbol, place));
        Ok(())
    }

    /// The name with those of the blocks around it.
    pub fn full_name(&self, name: &str) -> Arc<str> {
        format!("{}{name}", self.scopes[self.scope].prefix).into()
    }

    /// Finds a name in the present scope or one around it.
    pub fn lookup(&self, name: &str) -> Option<(Symbol, usize)> {
        let mut scope = Some(self.scope);
        while let Some(index) = scope {
            if let Some((symbol, _)) = self.scopes[index].symbols.get(name) {
                return Some((symbol.clone(), index));
            }
            scope = self.scopes[index].parent;
        }
        None
    }

    /// Adds an expression to the present body.
    pub fn push(&mut self, kind: ExpressionKind, ty: Type, place: Place) -> ExpressionId {
        let own = self.own_variability(&kind);
        let body = &mut self.module.body;
        let operands = kind.operands().into_iter().map(|id| body[id].variability);
        let variability = operands.fold(own, Ord::max);
        body.expressions.push(Expression { kind, ty, variability, place });
        ExpressionId(crate::source::to_u32(body.expressions.len() - 1))
    }

    pub fn literal(&mut self, value: Value, place: Place) -> ExpressionId {
        let ty = value.ty();
        self.push(ExpressionKind::Literal(value), ty, place)
    }

    pub fn ty(&self, id: ExpressionId) -> Type {
        self.module.body[id].ty
    }

    pub fn place(&self, id: ExpressionId) -> Place {
        self.module.body[id].place
    }

    /// Converts an expression to a type, if it has another one.
    pub fn convert(&mut self, id: ExpressionId, ty: Type) -> Outcome<ExpressionId> {
        let from = self.ty(id);
        let place = self.place(id);
        if from == ty {
            return Ok(id);
        }
        if from == Type::String || ty == Type::String {
            let message = format!("expected a value of type {ty}, found one of type {from}");
            return Err(self.error(place, "type-mismatch", message));
        }
        if let ExpressionKind::Literal(value) = &self.module.body[id].kind {
            let Some(value) = value.convert(ty) else {
                let message = format!("{value} does not fit into 32 bits");
                return Err(self.error(place, "invalid-value", message));
            };
            return Ok(self.literal(value, place));
        }
        Ok(self.push(ExpressionKind::Convert(id), ty, place))
    }

    /// The value of an expression of the present body.
    pub fn evaluate(&self, id: ExpressionId) -> Outcome<Value> {
        let functions = |id: FunctionId| match &self.functions[id.index()].state {
            SlotState::Done(function) => Some(&**function),
            _ => None,
        };
        let steps = self.session.budget.get();
        let mut evaluator = Evaluator {
            parameters: &self.module.parameters,
            functions: &functions,
            system: &self.system,
            simulator: self.session.simulator,
            steps,
        };
        let value = evaluator.value(&self.module.body, id);
        self.session.budget.set(evaluator.steps);
        value.map_err(|failure| self.error(failure.place, failure.code, failure.message))
    }

    /// Checks something that must be known before the simulation. The
    /// expressions it makes are dropped.
    pub fn known<T>(&mut self, inner: impl FnOnce(&mut Self) -> Outcome<T>) -> Outcome<T> {
        let mark = self.module.body.expressions.len();
        let context = Context {
            region: match self.context.region {
                Region::Paramset => Region::Paramset,
                _ => Region::Constant,
            },
            condition: Variability::Constant,
            ..self.context
        };
        let result = self.with(context, inner);
        self.module.body.expressions.truncate(mark);
        result
    }

    /// The value of a constant expression.
    pub fn constant(&mut self, node: Node<'t>) -> Outcome<Value> {
        self.known(|unit| {
            let id = unit.expression(node)?;
            unit.evaluate(id)
        })
    }

    /// The value of a constant expression, converted to a type.
    pub fn constant_as(&mut self, node: Node<'t>, ty: Type) -> Outcome<Value> {
        self.known(|unit| {
            let id = unit.expression(node)?;
            let id = unit.convert(id, ty)?;
            unit.evaluate(id)
        })
    }

    pub fn constant_integer(&mut self, node: Node<'t>) -> Outcome<i32> {
        let value = self.constant(node)?;
        if value.ty() == Type::Real {
            let message = format!("expected a whole number, found {value}");
            return Err(self.error(node.place(), "type-mismatch", message));
        }
        value.integer().ok_or_else(|| {
            self.error(node.place(), "type-mismatch", "expected a whole number, found a text")
        })
    }

    /// The range of a [`Kind::Dimension`].
    pub fn dimension(&mut self, node: Node<'t>) -> Outcome<Range> {
        /// Elements that one array or bus can have.
        const LARGEST: usize = 1 << 20;
        let mut limits = node.expressions();
        let (Some(first), Some(last)) = (limits.next(), limits.next()) else {
            return Err(self.error(node.place(), "invalid-range", "the range has no limits"));
        };
        let range =
            Range { first: self.constant_integer(first)?, last: self.constant_integer(last)? };
        if range.len() > LARGEST {
            let message = format!("{range} has more than {LARGEST} elements");
            return Err(self.error(node.place(), "too-large", message));
        }
        Ok(range)
    }

    /// All dimensions of a declared name.
    pub fn dimensions(&mut self, node: Node<'t>) -> Outcome<Vec<Range>> {
        let mut dimensions = Vec::new();
        for dimension in node.all(Kind::Dimension) {
            dimensions.push(self.dimension(dimension)?);
        }
        let size = dimensions.iter().try_fold(1_usize, |size, range: &Range| {
            size.checked_mul(range.len()).filter(|size| *size <= 1 << 20)
        });
        if size.is_none() {
            return Err(self.error(node.place(), "too-large", "the array has too many elements"));
        }
        Ok(dimensions)
    }

    /// How an expression changes by itself, without its operands.
    fn own_variability(&self, kind: &ExpressionKind) -> Variability {
        use super::system::SystemFunction as F;
        use ExpressionKind as K;
        match kind {
            K::Literal(_)
            | K::Parameter(_)
            | K::ParameterElement(..)
            | K::SystemParameter(_)
            | K::Convert(_)
            | K::Unary(..)
            | K::Binary(..)
            | K::Conditional(..)
            | K::Math(..)
            | K::Concat(_)
            | K::Replicate(..)
            | K::System(F::Clog2 | F::Rtoi | F::Itor, _) => Variability::Constant,
            K::Analysis(names) => {
                // These are active during a part of an analysis.
                let part = ["ic", "nodeset", "static"];
                if names.iter().any(|name| part.contains(&&**name)) {
                    Variability::Phase
                } else {
                    Variability::Analysis
                }
            }
            K::System(
                F::Temperature | F::Vt | F::Simparam | F::SimparamStr | F::TestPlusargs,
                _,
            ) => Variability::Analysis,
            K::Call(id, arguments) => {
                let pure = arguments
                    .iter()
                    .all(|argument| matches!(argument, super::expression::CallArgument::Input(_)));
                match (&self.functions[id.index()].state, pure) {
                    (SlotState::Done(_), true) => self.functions[id.index()].variability,
                    _ => Variability::Varying,
                }
            }
            _ => Variability::Varying,
        }
    }

    /// The parameters of the module itself, for other modules.
    pub fn parameters_by_name(&self) -> StaticModule<'t> {
        let names = self.scopes[0].symbols.iter().filter_map(|(name, (symbol, _))| match symbol {
            Symbol::Parameter(id) => Some((*name, *id)),
            _ => None,
        });
        StaticModule { names: names.collect(), parameters: self.module.parameters.clone() }
    }

    /// How the value of a function can change for the same arguments, and how
    /// many functions call each other from it on.
    pub fn function_facts(&self, function: &Function) -> (Variability, usize) {
        let mut variability = Variability::Constant;
        let mut depth = 0;
        for expression in &function.body.expressions {
            let own = match &expression.kind {
                // These depend on what the function does with its arguments.
                ExpressionKind::Variable(_) | ExpressionKind::VariableElement(..) => continue,
                ExpressionKind::Call(id, _) => {
                    let slot = &self.functions[id.index()];
                    depth = depth.max(slot.depth);
                    slot.variability
                }
                kind => self.own_variability(kind),
            };
            variability = variability.max(own);
        }
        (variability, depth + 1)
    }
}
