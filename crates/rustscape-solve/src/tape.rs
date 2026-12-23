//! Expressions as a list of simple instructions.

use std::collections::{HashMap, HashSet};

use rustscape_compile::Host;
use rustscape_ir::{BinaryOp, ExprId, Graph, HostId, Number, Op, UnaryOp};

/// An operation on numbered registers.
#[derive(Debug, Clone, PartialEq)]
enum Instruction {
    Unary(UnaryOp, u32),
    Binary(BinaryOp, u32, u32),
    Select(u32, u32, u32),
    Call(HostId, Box<[u32]>),
    CallDifference(HostId, usize, Box<[u32]>),
}

/// Scalar expressions translated for fast repeated evaluation.
///
/// Unlike [`Graph::evaluate`], both sides of a conditional are computed and one
/// is chosen. Host functions may therefore be called with arguments from the
/// side that is not used.
#[derive(Debug, Clone, PartialEq)]
pub struct Tape {
    symbols: usize,
    parameters: usize,
    /// Number of values supplied from outside.
    fixed: usize,
    constants: Vec<f64>,
    /// Each writes the register after that of the one before.
    instructions: Vec<Instruction>,
    outputs: Vec<u32>,
}

/// Values on which expressions depend.
#[derive(Clone, Copy)]
pub struct Inputs<'a> {
    /// Simulation time.
    pub time: f64,
    /// A value for each symbol.
    pub symbols: &'a [f64],
    /// A value for each adjustable parameter.
    pub parameters: &'a [f64],
    /// A value for each expression that was given as fixed.
    pub fixed: &'a [f64],
    /// The host functions, if the model uses any.
    pub host: Option<Host<'a>>,
}

fn number(index: usize) -> u32 {
    u32::try_from(index).expect("fewer than 2^32 registers")
}

impl Tape {
    /// Translates scalar expressions. Expressions in `fixed` are not computed;
    /// their values are supplied with the inputs.
    ///
    /// # Panics
    ///
    /// Panics if an expression contains array operations.
    #[must_use]
    pub fn new(
        graph: &Graph,
        roots: &[ExprId],
        symbols: usize,
        parameters: usize,
        fixed: &[ExprId],
    ) -> Self {
        let mut registers: HashMap<ExprId, u32> = HashMap::new();
        for (index, id) in fixed.iter().enumerate() {
            registers.insert(*id, number(1 + symbols + parameters + index));
        }
        // Operands always have smaller numbers than what uses them.
        let mut needed: Vec<ExprId> = Vec::new();
        let mut seen: HashSet<ExprId> = HashSet::new();
        let mut pending = roots.to_vec();
        while let Some(id) = pending.pop() {
            if !registers.contains_key(&id) && seen.insert(id) {
                needed.push(id);
                pending.extend(graph.op(id).operands());
            }
        }
        needed.sort_unstable();
        let mut constants = Vec::new();
        let first = 1 + symbols + parameters + fixed.len();
        for &id in &needed {
            let register = match graph.op(id) {
                Op::Constant(bits) => {
                    constants.push(f64::from_bits(*bits));
                    first + constants.len() - 1
                }
                Op::Time => 0,
                Op::Variable(id) => 1 + id.index(),
                Op::Parameter(id) => 1 + symbols + id.index(),
                _ => continue,
            };
            registers.insert(id, number(register));
        }
        let first = first + constants.len();
        let mut instructions = Vec::new();
        for id in needed {
            if registers.contains_key(&id) {
                continue;
            }
            let all = |list: &[ExprId]| list.iter().map(|id| registers[id]).collect();
            let instruction = match graph.op(id) {
                Op::Unary(op, a) => Instruction::Unary(*op, registers[a]),
                Op::Binary(op, a, b) => Instruction::Binary(*op, registers[a], registers[b]),
                Op::Select(c, a, b) => {
                    Instruction::Select(registers[c], registers[a], registers[b])
                }
                Op::Call(host, list) => Instruction::Call(*host, all(list)),
                Op::CallDifference(host, index, list) => {
                    Instruction::CallDifference(*host, *index as usize, all(list))
                }
                op => panic!("{op:?} in a scalar expression"),
            };
            registers.insert(id, number(first + instructions.len()));
            instructions.push(instruction);
        }
        Self {
            symbols,
            parameters,
            fixed: fixed.len(),
            constants,
            instructions,
            outputs: roots.iter().map(|root| registers[root]).collect(),
        }
    }

    /// Number of expressions.
    #[must_use]
    pub fn len(&self) -> usize {
        self.outputs.len()
    }

    /// Whether there are no expressions.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.outputs.is_empty()
    }

    /// Evaluates all expressions into `results`. `work` is scratch space that
    /// can be used again.
    ///
    /// # Panics
    ///
    /// Panics if the number of inputs differs from what the tape was made for.
    pub fn run(&self, inputs: &Inputs, work: &mut Vec<f64>, results: &mut Vec<f64>) {
        assert_eq!(inputs.symbols.len(), self.symbols, "number of symbols");
        assert_eq!(inputs.parameters.len(), self.parameters, "number of parameters");
        assert_eq!(inputs.fixed.len(), self.fixed, "number of fixed values");
        work.clear();
        work.push(inputs.time);
        work.extend_from_slice(inputs.symbols);
        work.extend_from_slice(inputs.parameters);
        work.extend_from_slice(inputs.fixed);
        work.extend_from_slice(&self.constants);
        for instruction in &self.instructions {
            let get = |register: u32| work[register as usize];
            let value = match instruction {
                Instruction::Unary(op, a) => get(*a).unary(*op),
                Instruction::Binary(op, a, b) => get(*a).binary(*op, get(*b)),
                Instruction::Select(c, a, b) => get(if get(*c) == 0.0 { *b } else { *a }),
                Instruction::Call(host, list) => {
                    let arguments: Vec<f64> = list.iter().map(|a| get(*a)).collect();
                    call(inputs, *host, &arguments)
                }
                Instruction::CallDifference(host, index, list) => {
                    let mut arguments: Vec<f64> = list.iter().map(|a| get(*a)).collect();
                    let center = arguments[*index];
                    let step = f64::EPSILON.cbrt() * center.abs().max(1.0);
                    let (above, below) = (center + step, center - step);
                    arguments[*index] = above;
                    let high = call(inputs, *host, &arguments);
                    arguments[*index] = below;
                    (high - call(inputs, *host, &arguments)) / (above - below)
                }
            };
            work.push(value);
        }
        results.clear();
        results.extend(self.outputs.iter().map(|register| work[*register as usize]));
    }
}

fn call(inputs: &Inputs, host: HostId, arguments: &[f64]) -> f64 {
    inputs.host.map_or(f64::NAN, |function| function(host, arguments))
}
