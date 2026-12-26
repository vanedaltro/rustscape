//! Expressions stored as a graph in which equal parts exist once.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::draw::Draw;
use crate::table::{Extrapolation, Interpolation, Partial, Table};

macro_rules! ids {
    ($($(#[$doc:meta])* $name:ident),* $(,)?) => {$(
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        pub struct $name(pub(crate) u32);

        impl $name {
            pub(crate) fn new(index: usize) -> Self {
                Self(compact(index))
            }

            /// Identifies the item at a position, which must exist.
            #[must_use]
            pub fn from_index(index: u32) -> Self {
                Self(index)
            }

            /// Position in the list this identifies an item of.
            #[must_use]
            pub fn index(self) -> usize {
                self.0 as usize
            }
        }
    )*};
}

ids! {
    /// An expression in a [`Graph`].
    ExprId,
    /// A variable of a component or model.
    VariableId,
    /// A parameter of a component or model.
    ParameterId,
    /// A node of a component.
    NodeId,
    /// A domain in a library.
    DomainId,
    /// A component in a library.
    ComponentId,
    /// A child of a composite component.
    ChildId,
    /// A host function in a library.
    HostId,
    /// A lookup table in a [`Graph`].
    TableId,
    /// A mode of a mode chart.
    ModeId,
}

/// Converts a position or size to the compact form used in expressions.
pub(crate) fn compact(index: usize) -> u32 {
    u32::try_from(index).expect("fewer than 2^32 items")
}

/// Number of rows and columns. A scalar is one by one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Shape {
    /// Number of rows.
    pub rows: u32,
    /// Number of columns.
    pub columns: u32,
}

impl Shape {
    /// One value.
    pub const SCALAR: Self = Self { rows: 1, columns: 1 };

    /// A column of `rows` values.
    #[must_use]
    pub fn vector(rows: u32) -> Self {
        Self { rows, columns: 1 }
    }

    /// Whether this is a single value.
    #[must_use]
    pub fn is_scalar(self) -> bool {
        self == Self::SCALAR
    }

    /// Number of values.
    #[must_use]
    pub fn count(self) -> usize {
        self.rows as usize * self.columns as usize
    }
}

impl std::fmt::Display for Shape {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}x{}", self.rows, self.columns)
    }
}

/// A node of a component, or one member of a node with a bundled domain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct NodeRef {
    /// The node.
    pub node: NodeId,
    /// Index of the member if the domain is a bundle.
    pub member: Option<u32>,
}

/// Operations on one value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[allow(missing_docs)]
pub enum UnaryOp {
    /// The same value, but conditions inside do not cause events.
    Quiet,
    Negate,
    Not,
    Abs,
    Sign,
    Floor,
    Ceil,
    Sqrt,
    Exp,
    Ln,
    Log10,
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
    Sinh,
    Cosh,
    Tanh,
    Asinh,
    Acosh,
    Atanh,
    /// The error function.
    Erf,
    /// One minus the error function.
    Erfc,
}

/// Operations on two values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[allow(missing_docs)]
pub enum BinaryOp {
    Add,
    Subtract,
    Multiply,
    Divide,
    Power,
    Atan2,
    Minimum,
    Maximum,
    /// The remainder with the sign of the divisor; see [`modulo`](crate::modulo).
    Modulo,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    Equal,
    NotEqual,
    /// Evaluates the second operand only if the first is true.
    And,
    /// Evaluates the second operand only if the first is false.
    Or,
}

/// One entry of a [`Graph`]. Operands always have smaller ids.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Op {
    /// A number, stored as its bit pattern so that equality is exact.
    Constant(u64),
    /// Simulation time.
    Time,
    /// The value of a variable.
    Variable(VariableId),
    /// The value of a parameter.
    Parameter(ParameterId),
    /// An across variable at a node.
    Across(NodeRef, u32),
    /// A parameter of the domain network a node belongs to.
    DomainParameter(NodeRef, u32),
    /// An array of data of the domain network a node belongs to. Only in
    /// components.
    DomainData(NodeRef, u32),
    /// A variable, parameter, across variable or domain parameter of a child,
    /// or a member of one of its children. Only in components.
    Member(ChildId, Box<Self>),
    /// The time derivative of a `Variable`, `Across` or `Member` entry.
    Derivative(ExprId),
    /// The value of a `Variable` entry just before the current event.
    Previous(ExprId),
    /// An operation on one value, applied to each element.
    Unary(UnaryOp, ExprId),
    /// An operation on two values, applied to each pair of elements.
    Binary(BinaryOp, ExprId, ExprId),
    /// The second operand if the first is true, otherwise the third. Only the
    /// chosen side is evaluated.
    Select(ExprId, ExprId, ExprId),
    /// An array built from scalars in row order.
    Array(Shape, Vec<ExprId>),
    /// One element of an array, counted from zero in row order.
    Element(ExprId, u32),
    /// A matrix product.
    MatrixProduct(ExprId, ExprId),
    /// A transposed matrix.
    Transpose(ExprId),
    /// A call to a function supplied by the host program.
    Call(HostId, Vec<ExprId>),
    /// The partial derivative of a host function with respect to one argument,
    /// found by numerical differencing.
    CallDifference(HostId, u32, Vec<ExprId>),
    /// The value or a partial derivative of a table, for each element of the
    /// coordinates.
    Lookup(TableId, Partial, Vec<ExprId>),
    /// The value of a table whose data belong to a network: the entries of the
    /// data (the breakpoints of each coordinate, then the values), and the
    /// coordinates of the point. Only in components.
    NetworkLookup(Interpolation, Extrapolation, Vec<ExprId>, Vec<ExprId>),
    /// Whether the coordinates lie within the data of a table.
    Inside(TableId, Vec<ExprId>),
    /// A random number, from the seed and the arguments of its distribution.
    Draw(Draw, Vec<ExprId>),
}

/// The most expressions among which one is found by looking at each.
const SHORT: usize = 24;

impl Op {
    /// The entries this one refers to, in evaluation order.
    #[must_use]
    pub fn operands(&self) -> Vec<ExprId> {
        let mut all = Vec::new();
        self.each_operand(|operand| all.push(operand));
        all
    }

    /// Calls a function for each of [`Op::operands`].
    pub fn each_operand(&self, mut visit: impl FnMut(ExprId)) {
        match self {
            Self::Constant(_)
            | Self::Time
            | Self::Variable(_)
            | Self::Parameter(_)
            | Self::Across(..)
            | Self::DomainParameter(..)
            | Self::DomainData(..)
            | Self::Member(..) => {}
            Self::Derivative(a)
            | Self::Previous(a)
            | Self::Unary(_, a)
            | Self::Element(a, _)
            | Self::Transpose(a) => visit(*a),
            Self::Binary(_, a, b) | Self::MatrixProduct(a, b) => {
                [*a, *b].into_iter().for_each(visit);
            }
            Self::Select(c, a, b) => [*c, *a, *b].into_iter().for_each(visit),
            Self::Array(_, items)
            | Self::Call(_, items)
            | Self::CallDifference(_, _, items)
            | Self::Lookup(_, _, items)
            | Self::Inside(_, items)
            | Self::Draw(_, items) => items.iter().copied().for_each(visit),
            Self::NetworkLookup(_, _, data, point) => {
                data.iter().chain(point).copied().for_each(visit);
            }
        }
    }

    fn map_operands(&self, mut map: impl FnMut(ExprId) -> ExprId) -> Self {
        let mut result = self.clone();
        match &mut result {
            Self::Constant(_)
            | Self::Time
            | Self::Variable(_)
            | Self::Parameter(_)
            | Self::Across(..)
            | Self::DomainParameter(..)
            | Self::DomainData(..)
            | Self::Member(..) => {}
            Self::Derivative(a)
            | Self::Previous(a)
            | Self::Unary(_, a)
            | Self::Element(a, _)
            | Self::Transpose(a) => *a = map(*a),
            Self::Binary(_, a, b) | Self::MatrixProduct(a, b) => {
                *a = map(*a);
                *b = map(*b);
            }
            Self::Select(c, a, b) => {
                *c = map(*c);
                *a = map(*a);
                *b = map(*b);
            }
            Self::Array(_, items)
            | Self::Call(_, items)
            | Self::CallDifference(_, _, items)
            | Self::Lookup(_, _, items)
            | Self::Inside(_, items)
            | Self::Draw(_, items) => {
                for item in items {
                    *item = map(*item);
                }
            }
            Self::NetworkLookup(_, _, data, point) => {
                for item in data.iter_mut().chain(point) {
                    *item = map(*item);
                }
            }
        }
        result
    }

    /// Whether this names a quantity instead of computing one.
    #[must_use]
    pub fn is_atom(&self) -> bool {
        matches!(
            self,
            Self::Time
                | Self::Variable(_)
                | Self::Parameter(_)
                | Self::Across(..)
                | Self::DomainParameter(..)
                | Self::DomainData(..)
                | Self::Member(..)
                | Self::Derivative(_)
                | Self::Previous(_)
        )
    }
}

/// Expressions in which equal parts are stored once.
///
/// Numbers are in SI units. Units are checked while expressions are built, so
/// they are not kept here.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(try_from = "Stored", into = "Stored")]
pub struct Graph {
    entries: Vec<(Op, Shape)>,
    /// Tables that entries refer to, each once.
    tables: Vec<Table>,
    known: HashMap<Op, ExprId>,
}

/// The serialised form of a [`Graph`].
#[derive(Serialize, Deserialize)]
struct Stored {
    entries: Vec<(Op, Shape)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    tables: Vec<Table>,
}

impl PartialEq for Graph {
    fn eq(&self, other: &Self) -> bool {
        self.entries == other.entries && self.tables == other.tables
    }
}

impl From<Graph> for Stored {
    fn from(graph: Graph) -> Self {
        Self { entries: graph.entries, tables: graph.tables }
    }
}

impl TryFrom<Stored> for Graph {
    type Error = String;

    fn try_from(Stored { entries, tables }: Stored) -> Result<Self, String> {
        let mut graph = Self { tables, ..Self::default() };
        for (index, (op, shape)) in entries.into_iter().enumerate() {
            if op.operands().iter().any(|operand| operand.index() >= index) {
                return Err(format!("expression {index} refers to a later expression"));
            }
            if let Op::Lookup(table, _, point) | Op::Inside(table, point) = &op {
                let table = graph.tables.get(table.index());
                if table.is_none_or(|table| table.axes().len() != point.len()) {
                    return Err(format!("expression {index} does not fit its table"));
                }
            }
            if let Op::Draw(draw, items) = &op
                && items.len() != draw.law.arguments() + 1
            {
                return Err(format!("expression {index} does not fit its distribution"));
            }
            if graph.insert(op, shape).index() != index {
                return Err(format!("expression {index} is repeated"));
            }
        }
        Ok(graph)
    }
}

impl Graph {
    /// Number of distinct expressions.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether there are no expressions.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The operation an expression performs.
    #[must_use]
    pub fn op(&self, id: ExprId) -> &Op {
        &self.entries[id.index()].0
    }

    /// The shape of an expression's value.
    #[must_use]
    pub fn shape(&self, id: ExprId) -> Shape {
        self.entries[id.index()].1
    }

    /// Adds an atom whose shape is known from its declaration.
    pub(crate) fn insert(&mut self, op: Op, shape: Shape) -> ExprId {
        if let Some(&id) = self.known.get(&op) {
            return id;
        }
        let id = ExprId::new(self.entries.len());
        self.known.insert(op.clone(), id);
        self.entries.push((op, shape));
        id
    }

    /// Adds an operation whose shape follows from its operands.
    fn compute(&mut self, op: Op) -> ExprId {
        let wider = |a: Shape, b: Shape| if a.is_scalar() { b } else { a };
        let shape = match &op {
            Op::Derivative(a) | Op::Previous(a) | Op::Unary(_, a) => self.shape(*a),
            Op::Binary(_, a, b) | Op::Select(_, a, b) => wider(self.shape(*a), self.shape(*b)),
            Op::Array(shape, _) => *shape,
            Op::MatrixProduct(a, b) => {
                Shape { rows: self.shape(*a).rows, columns: self.shape(*b).columns }
            }
            Op::Transpose(a) => {
                let Shape { rows, columns } = self.shape(*a);
                Shape { rows: columns, columns: rows }
            }
            Op::Lookup(_, _, items) | Op::Inside(_, items) | Op::NetworkLookup(_, _, _, items) => {
                items.iter().fold(Shape::SCALAR, |shape, item| wider(shape, self.shape(*item)))
            }
            _ => Shape::SCALAR,
        };
        self.insert(op, shape)
    }

    /// Adds a number.
    pub fn constant(&mut self, value: f64) -> ExprId {
        self.insert(Op::Constant(value.to_bits()), Shape::SCALAR)
    }

    /// Adds simulation time.
    pub fn time(&mut self) -> ExprId {
        self.insert(Op::Time, Shape::SCALAR)
    }

    /// Adds the value of a variable.
    pub fn variable(&mut self, id: VariableId, shape: Shape) -> ExprId {
        self.insert(Op::Variable(id), shape)
    }

    /// Adds the value of a parameter.
    pub fn parameter(&mut self, id: ParameterId) -> ExprId {
        self.insert(Op::Parameter(id), Shape::SCALAR)
    }

    /// Adds the time derivative of a variable or across variable.
    pub fn derivative(&mut self, atom: ExprId) -> ExprId {
        self.compute(Op::Derivative(atom))
    }

    /// Adds the value of a variable before the current event.
    pub fn previous(&mut self, atom: ExprId) -> ExprId {
        self.compute(Op::Previous(atom))
    }

    /// Adds an operation on one value.
    pub fn unary(&mut self, op: UnaryOp, a: ExprId) -> ExprId {
        self.compute(Op::Unary(op, a))
    }

    /// Adds an operation on two values. Shapes must be equal, or one scalar.
    pub fn binary(&mut self, op: BinaryOp, a: ExprId, b: ExprId) -> ExprId {
        self.compute(Op::Binary(op, a, b))
    }

    /// Adds a conditional.
    pub fn select(&mut self, condition: ExprId, yes: ExprId, no: ExprId) -> ExprId {
        self.compute(Op::Select(condition, yes, no))
    }

    /// Adds an array from its elements in row order. Their number must be that of
    /// the shape.
    pub fn array(&mut self, shape: Shape, items: Vec<ExprId>) -> ExprId {
        debug_assert_eq!(shape.count(), items.len());
        self.compute(Op::Array(shape, items))
    }

    pub(crate) fn matrix_product(&mut self, a: ExprId, b: ExprId) -> ExprId {
        self.compute(Op::MatrixProduct(a, b))
    }

    pub(crate) fn transpose(&mut self, a: ExprId) -> ExprId {
        self.compute(Op::Transpose(a))
    }

    /// Adds a call of a host function with a value for each argument.
    pub fn call(&mut self, host: HostId, arguments: Vec<ExprId>) -> ExprId {
        self.compute(Op::Call(host, arguments))
    }

    /// Adds the derivative of a host function by one argument, found by
    /// numerical differencing.
    pub fn call_difference(
        &mut self,
        host: HostId,
        argument: u32,
        arguments: Vec<ExprId>,
    ) -> ExprId {
        self.compute(Op::CallDifference(host, argument, arguments))
    }

    /// Adds a table, or finds an equal one.
    pub fn add_table(&mut self, table: &Table) -> TableId {
        let known = self.tables.iter().position(|other| other == table);
        TableId::new(known.unwrap_or_else(|| {
            self.tables.push(table.clone());
            self.tables.len() - 1
        }))
    }

    /// Looks up a table.
    ///
    /// # Panics
    ///
    /// Panics if there is no such table.
    #[must_use]
    pub fn table(&self, id: TableId) -> &Table {
        &self.tables[id.index()]
    }

    /// Adds the value or a derivative of a table at a point with one expression
    /// for each coordinate. Shapes must be equal, or scalar.
    pub fn lookup(&mut self, table: TableId, partial: Partial, point: Vec<ExprId>) -> ExprId {
        self.compute(Op::Lookup(table, partial, point))
    }

    /// Adds the value of a table made from data of a network.
    pub(crate) fn network_lookup(
        &mut self,
        methods: (Interpolation, Extrapolation),
        data: Vec<ExprId>,
        point: Vec<ExprId>,
    ) -> ExprId {
        self.compute(Op::NetworkLookup(methods.0, methods.1, data, point))
    }

    /// Adds the condition that a point lies within the data of a table.
    pub fn inside(&mut self, table: TableId, point: Vec<ExprId>) -> ExprId {
        self.compute(Op::Inside(table, point))
    }

    /// Adds a random number or the seed after it. The first operand is the seed,
    /// the others are the arguments of the distribution.
    pub fn draw(&mut self, draw: Draw, operands: Vec<ExprId>) -> ExprId {
        self.compute(Op::Draw(draw, operands))
    }

    /// An operation of another graph, referring to the tables of this one.
    fn adopt(&mut self, source: &Self, op: &Op) -> Op {
        let mut op = op.clone();
        if let Op::Lookup(table, ..) | Op::Inside(table, _) = &mut op {
            *table = self.add_table(source.table(*table));
        }
        op
    }

    /// One element of an array, looking through array constructors.
    pub fn element(&mut self, a: ExprId, index: u32) -> ExprId {
        if let Op::Array(_, items) = self.op(a) {
            return items[index as usize];
        }
        if self.shape(a).is_scalar() {
            return a;
        }
        self.compute(Op::Element(a, index))
    }

    /// The value, if the expression is a plain number.
    #[must_use]
    pub fn as_constant(&self, id: ExprId) -> Option<f64> {
        match self.op(id) {
            Op::Constant(bits) => Some(f64::from_bits(*bits)),
            _ => None,
        }
    }

    /// Every expression needed to compute `roots`, operands first.
    #[must_use]
    pub fn reachable(&self, roots: &[ExprId]) -> Vec<ExprId> {
        self.reachable_without(roots, |_| false)
    }

    /// The same without expressions that are known, and what only they need.
    pub(crate) fn reachable_without(
        &self,
        roots: &[ExprId],
        known: impl Fn(ExprId) -> bool,
    ) -> Vec<ExprId> {
        let mut pending: Vec<ExprId> = roots.iter().copied().filter(|id| !known(*id)).collect();
        // Most expressions are short. The cost is that of the part that is reached.
        let mut found: Vec<ExprId> = Vec::new();
        while let Some(id) = pending.pop() {
            if found.contains(&id) {
                continue;
            }
            if found.len() == SHORT {
                pending.push(id);
                return self.reachable_from_many(&found, pending, known);
            }
            found.push(id);
            self.op(id).each_operand(|own| {
                if !known(own) {
                    pending.push(own);
                }
            });
        }
        found.sort_unstable();
        found
    }

    /// Goes on with `pending` where some have been found, with a bit for each
    /// expression of the graph.
    fn reachable_from_many(
        &self,
        found: &[ExprId],
        mut pending: Vec<ExprId>,
        known: impl Fn(ExprId) -> bool,
    ) -> Vec<ExprId> {
        const BITS: usize = u64::BITS as usize;
        // Operands have smaller numbers than what uses them.
        let last = found.iter().chain(&pending).map(|id| id.index()).max().unwrap_or(0);
        let mut seen = vec![0_u64; last / BITS + 1];
        let mut count = 0;
        let mut insert = |id: ExprId| {
            let (word, bit) = (&mut seen[id.index() / BITS], 1 << (id.index() % BITS));
            let new = *word & bit == 0;
            *word |= bit;
            count += usize::from(new);
            new
        };
        for id in found {
            insert(*id);
        }
        while let Some(id) = pending.pop() {
            if insert(id) {
                self.op(id).each_operand(|own| {
                    if !known(own) {
                        pending.push(own);
                    }
                });
            }
        }
        let mut order = Vec::with_capacity(count);
        for (k, mut word) in seen.into_iter().enumerate() {
            while word != 0 {
                order.push(ExprId::new(k * BITS + word.trailing_zeros() as usize));
                word &= word - 1;
            }
        }
        order
    }

    /// Splits an expression into one scalar expression for each element, in
    /// row order. The results contain no array operations.
    pub fn elements(&mut self, id: ExprId) -> Vec<ExprId> {
        let mut done: HashMap<ExprId, Vec<ExprId>> = HashMap::new();
        for id in self.reachable(&[id]) {
            let (op, shape) = self.entries[id.index()].clone();
            // The element of a broadcast scalar is the scalar itself.
            let pick = |done: &HashMap<ExprId, Vec<ExprId>>, a: ExprId, i: usize| {
                let items = &done[&a];
                if items.len() == 1 { items[0] } else { items[i] }
            };
            let items = match &op {
                Op::Array(_, items) => items.iter().map(|item| done[item][0]).collect(),
                Op::Element(a, index) => vec![done[a][*index as usize]],
                Op::Transpose(a) => {
                    let (rows, columns) = (shape.rows as usize, shape.columns as usize);
                    let source = &done[a];
                    (0..rows * columns).map(|i| source[i % columns * rows + i / columns]).collect()
                }
                Op::MatrixProduct(a, b) => {
                    let (inner, columns) =
                        (self.shape(*a).columns as usize, self.shape(*b).columns as usize);
                    let (a, b) = (done[a].clone(), done[b].clone());
                    (0..shape.count())
                        .map(|i| {
                            let terms: Vec<ExprId> = (0..inner)
                                .map(|k| {
                                    let left = a[i / columns * inner + k];
                                    let right = b[k * columns + i % columns];
                                    self.binary(BinaryOp::Multiply, left, right)
                                })
                                .collect();
                            self.sum(&terms)
                        })
                        .collect()
                }
                op if op.is_atom() => {
                    (0..shape.count()).map(|i| self.element(id, compact(i))).collect()
                }
                op => (0..shape.count())
                    .map(|i| {
                        let scalar = op.map_operands(|a| pick(&done, a, i));
                        self.compute(scalar)
                    })
                    .collect(),
            };
            done.insert(id, items);
        }
        done.remove(&id).unwrap_or_default()
    }

    /// Adds many terms as a balanced tree, so long sums do not nest deeply.
    /// The sum of nothing is zero.
    pub fn sum(&mut self, terms: &[ExprId]) -> ExprId {
        match terms {
            [] => self.constant(0.0),
            [only] => *only,
            _ => {
                let (left, right) = terms.split_at(terms.len().div_ceil(2));
                let (left, right) = (self.sum(left), self.sum(right));
                self.binary(BinaryOp::Add, left, right)
            }
        }
    }

    /// Copies `roots` and everything they need from `source`, changing entries
    /// on the way. `change` receives each operation with its operands already
    /// copied, and may return a replacement. Returns the new roots.
    pub fn rewrite_from(
        &mut self,
        source: &Self,
        roots: &[ExprId],
        change: impl FnMut(&mut Self, &Op, ExprId) -> Option<ExprId>,
    ) -> Vec<ExprId> {
        let entries = source
            .reachable(roots)
            .into_iter()
            .map(|id| {
                let (op, shape) = &source.entries[id.index()];
                (id, (self.adopt(source, op), *shape))
            })
            .collect();
        self.rewrite_entries(entries, roots, change)
    }

    /// Like [`Graph::rewrite_from`], within one graph.
    pub fn rewrite(
        &mut self,
        roots: &[ExprId],
        change: impl FnMut(&mut Self, &Op, ExprId) -> Option<ExprId>,
    ) -> Vec<ExprId> {
        let entries = self
            .reachable(roots)
            .into_iter()
            .map(|id| (id, self.entries[id.index()].clone()))
            .collect();
        self.rewrite_entries(entries, roots, change)
    }

    /// Like [`Graph::rewrite`] for one entry, with a memory of what became of
    /// others. Parts that `known` holds are not visited again, so many entries
    /// that share parts take no longer than one with all of them.
    pub fn rewrite_again(
        &mut self,
        root: ExprId,
        known: &mut HashMap<ExprId, ExprId>,
        mut change: impl FnMut(&mut Self, &Op) -> Option<ExprId>,
    ) -> ExprId {
        let mut waiting = vec![root];
        while let Some(&id) = waiting.last() {
            if known.contains_key(&id) {
                waiting.pop();
                continue;
            }
            let (op, shape) = self.entries[id.index()].clone();
            let missing = op.operands().into_iter().filter(|operand| !known.contains_key(operand));
            let before = waiting.len();
            waiting.extend(missing);
            if waiting.len() == before {
                let op = op.map_operands(|operand| known[&operand]);
                let copy = change(self, &op).unwrap_or_else(|| self.insert(op, shape));
                known.insert(id, copy);
                waiting.pop();
            }
        }
        known[&root]
    }

    fn rewrite_entries(
        &mut self,
        entries: Vec<(ExprId, (Op, Shape))>,
        roots: &[ExprId],
        mut change: impl FnMut(&mut Self, &Op, ExprId) -> Option<ExprId>,
    ) -> Vec<ExprId> {
        let mut map: HashMap<ExprId, ExprId> = HashMap::with_capacity(entries.len());
        for (id, (op, shape)) in entries {
            let op = op.map_operands(|operand| map[&operand]);
            let copy = change(self, &op, id).unwrap_or_else(|| self.insert(op, shape));
            map.insert(id, copy);
        }
        roots.iter().map(|root| map[root]).collect()
    }

    /// Copies all of `source` into this graph. `replace` may substitute
    /// entries; it receives this graph so that it can add entries, the
    /// original operation and what has become of the entries before it.
    /// Returns the new id of each source entry.
    pub(crate) fn import(
        &mut self,
        source: &Self,
        mut replace: impl FnMut(&mut Self, &Op, &[ExprId]) -> Option<ExprId>,
    ) -> Vec<ExprId> {
        let mut map: Vec<ExprId> = Vec::with_capacity(source.len());
        for (op, shape) in &source.entries {
            let id = if let Some(id) = replace(self, op, &map) {
                id
            } else {
                let copy = self.adopt(source, op).map_operands(|operand| map[operand.index()]);
                self.insert(copy, *shape)
            };
            map.push(id);
        }
        map
    }
}
