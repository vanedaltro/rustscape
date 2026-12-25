//! Translates steps into machine code with Cranelift.

use std::collections::HashMap;

use cranelift_codegen::Context;
use cranelift_codegen::control::ControlPlane;
use cranelift_codegen::cursor::{Cursor, FuncCursor};
use cranelift_codegen::ir::condcodes::FloatCC;
use cranelift_codegen::ir::types::{F64, I8, I64};
use cranelift_codegen::ir::{
    AbiParam, Function as Body, InstBuilder, MemFlagsData, SigRef, Signature, UserFuncName, Value,
};
use cranelift_codegen::isa::TargetIsa;
use rustscape_compile::native::{Listing, Operand, Step};
use rustscape_ir::{BinaryOp, Table, UnaryOp, compare};

use crate::schedule::{LISTS, Rooms, Schedule};
use crate::{functions, grid};

/// Machine code of a function that takes the addresses of the given lists and
/// that of the memory. Only this module makes them.
pub(crate) struct Function {
    bytes: Vec<u8>,
    rooms: Rooms,
    /// Tables whose numbers it reads.
    tables: Vec<Table>,
}

impl Function {
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Tables that must exist as long as the function.
    pub fn tables(&self) -> &[Table] {
        &self.tables
    }

    /// How many numbers it can touch.
    pub fn rooms(&self) -> &Rooms {
        &self.rooms
    }
}

/// A computed number, as a number, as a truth, or both.
#[derive(Clone, Copy, Default)]
struct Known {
    number: Option<Value>,
    /// Not zero if the number is not zero.
    truth: Option<Value>,
}

/// An address: a given list or the memory, and the position in it.
type Source = (Option<u32>, u32);

/// One function being written.
pub(crate) struct Writer<'a> {
    pub cursor: FuncCursor<'a>,
    pub listing: &'a Listing,
    schedule: &'a Schedule,
    /// The address of the addresses of the given lists.
    given: Value,
    lists: [Option<Value>; LISTS],
    memory: Value,
    steps: HashMap<u32, Known>,
    /// Numbers that were loaded, with where they came from.
    loaded: HashMap<Source, Known>,
    constants: HashMap<u64, Value>,
    signatures: [SigRef; 2],
    /// What lookups in tables share.
    pub grids: grid::Memo,
    /// Whether the processor can round without a call.
    rounds: bool,
}

/// Translates some native steps, and copies given values to the results if this
/// is the `first` function.
pub(crate) fn function(
    isa: &dyn TargetIsa,
    context: &mut Context,
    (listing, schedule): (&Listing, &Schedule),
    steps: &[u32],
    first: bool,
) -> Result<Function, String> {
    let convention = isa.default_call_conv();
    let mut signature = Signature::new(convention);
    signature.params.extend([AbiParam::new(I64); 2]);
    context.clear();
    context.func = Body::with_name_signature(UserFuncName::default(), signature);
    let body = &mut context.func;
    let signatures = [1, 2].map(|count| {
        let mut signature = Signature::new(convention);
        signature.params.extend(vec![AbiParam::new(F64); count]);
        signature.returns.push(AbiParam::new(F64));
        body.import_signature(signature)
    });
    let block = body.dfg.make_block();
    let [given, memory] = [0, 1].map(|_| body.dfg.append_block_param(block, I64));
    let mut cursor = FuncCursor::new(body);
    cursor.insert_block(block);
    let mut writer = Writer {
        cursor,
        listing,
        schedule,
        given,
        lists: [None; LISTS],
        memory,
        steps: HashMap::new(),
        loaded: HashMap::new(),
        constants: HashMap::new(),
        signatures,
        grids: grid::Memo::default(),
        rounds: can_round(),
    };
    writer.write(steps, first);
    let tables =
        writer.grids.tables().map(|table| listing.tables[table as usize].clone()).collect();
    let code = context.compile(isa, &mut ControlPlane::default());
    let code = code.map_err(|error| error.inner.to_string())?;
    if !code.buffer.relocs().is_empty() {
        return Err("this processor lacks an instruction".to_owned());
    }
    let rooms = schedule.rooms.clone();
    Ok(Function { bytes: code.code_buffer().to_vec(), rooms, tables })
}

/// Whether there is an instruction for rounding to whole numbers.
fn can_round() -> bool {
    #[cfg(target_arch = "x86_64")]
    return std::is_x86_feature_detected!("sse4.1");
    #[cfg(not(target_arch = "x86_64"))]
    true
}

/// The offset of a place in bytes. The schedule has checked that it fits.
fn offset(place: u32) -> i32 {
    8 * place.cast_signed()
}

fn comparison(op: BinaryOp) -> Option<FloatCC> {
    Some(match op {
        BinaryOp::Less => FloatCC::LessThan,
        BinaryOp::LessEqual => FloatCC::LessThanOrEqual,
        BinaryOp::Greater => FloatCC::GreaterThan,
        BinaryOp::GreaterEqual => FloatCC::GreaterThanOrEqual,
        BinaryOp::Equal => FloatCC::Equal,
        // Also true for what is not a number.
        BinaryOp::NotEqual => FloatCC::NotEqual,
        _ => return None,
    })
}

impl Writer<'_> {
    fn write(&mut self, steps: &[u32], first: bool) {
        let listing = self.listing;
        if first {
            for (operand, place) in &listing.results {
                if !matches!(operand, Operand::Step(_)) {
                    let value = self.number(*operand);
                    self.store(value, *place);
                }
            }
        }
        for &k in steps {
            let known = self.step(&listing.steps[k as usize]);
            self.steps.insert(k, known);
            for place in self.schedule.targets(k) {
                let value = self.number(Operand::Step(k));
                self.store(value, place);
            }
        }
        self.cursor.ins().return_(&[]);
    }

    fn store(&mut self, value: Value, place: u32) {
        self.cursor.ins().store(MemFlagsData::trusted(), value, self.memory, offset(place));
    }

    pub fn constant(&mut self, value: f64) -> Value {
        if let Some(known) = self.constants.get(&value.to_bits()) {
            return *known;
        }
        let made = self.cursor.ins().f64const(value);
        self.constants.insert(value.to_bits(), made);
        made
    }

    /// Where a number is that this function does not compute.
    fn source(&self, operand: Operand) -> Option<Source> {
        match operand {
            Operand::Given(list, k) => Some((Some(list), k)),
            Operand::Place(place) => Some((None, place)),
            Operand::Step(k) if !self.steps.contains_key(&k) => {
                self.schedule.places[k as usize].map(|place| (None, place))
            }
            Operand::Step(_) | Operand::Constant(_) => None,
        }
    }

    fn load(&mut self, (list, position): Source) -> Value {
        let base = match list {
            None => self.memory,
            Some(list) => *self.lists[list as usize].get_or_insert_with(|| {
                let flags = MemFlagsData::trusted();
                self.cursor.ins().load(I64, flags, self.given, offset(list))
            }),
        };
        self.cursor.ins().load(F64, MemFlagsData::trusted(), base, offset(position))
    }

    fn known(&mut self, operand: Operand) -> Known {
        if let Operand::Constant(value) = operand {
            return Known { number: Some(self.constant(value)), truth: None };
        }
        if let Operand::Step(k) = operand
            && let Some(known) = self.steps.get(&k)
        {
            return *known;
        }
        let source = self.source(operand).expect("a value from another stage has a place");
        if let Some(known) = self.loaded.get(&source) {
            return *known;
        }
        let known = Known { number: Some(self.load(source)), truth: None };
        self.loaded.insert(source, known);
        known
    }

    /// Keeps another form of a value for later.
    fn remember(&mut self, operand: Operand, known: Known) {
        if let Some(source) = self.source(operand) {
            self.loaded.insert(source, known);
        } else if let Operand::Step(k) = operand {
            self.steps.insert(k, known);
        }
    }

    fn number(&mut self, operand: Operand) -> Value {
        let known = self.known(operand);
        match (known.number, known.truth) {
            (Some(number), _) => number,
            (None, Some(truth)) => {
                let (one, zero) = (self.constant(1.0), self.constant(0.0));
                let number = self.cursor.ins().select(truth, one, zero);
                self.remember(operand, Known { number: Some(number), truth: Some(truth) });
                number
            }
            (None, None) => unreachable!("every value is known in some form"),
        }
    }

    /// Whether a number is not zero. True for what is not a number.
    fn truth(&mut self, operand: Operand) -> Value {
        if let Operand::Constant(value) = operand {
            return self.cursor.ins().iconst(I8, i64::from(value != 0.0));
        }
        let known = self.known(operand);
        if let Some(truth) = known.truth {
            return truth;
        }
        let (number, zero) = (self.number(operand), self.constant(0.0));
        let truth = self.cursor.ins().fcmp(FloatCC::NotEqual, number, zero);
        self.remember(operand, Known { truth: Some(truth), ..known });
        truth
    }

    fn step(&mut self, step: &Step) -> Known {
        match step {
            Step::Unary(UnaryOp::Quiet, a) => self.known(*a),
            Step::Unary(UnaryOp::Not, a) => {
                let truth = self.truth(*a);
                let one = self.cursor.ins().iconst(I8, 1);
                let truth = self.cursor.ins().bxor(truth, one);
                Known { number: None, truth: Some(truth) }
            }
            Step::Unary(op, a) => {
                let a = self.number(*a);
                Known { number: Some(self.unary(*op, a)), truth: None }
            }
            Step::Binary(op, a, b) => self.binary(*op, *a, *b),
            Step::Select(c, a, b) => {
                let c = self.truth(*c);
                let (a, b) = (self.number(*a), self.number(*b));
                Known { number: Some(self.cursor.ins().select(c, a, b)), truth: None }
            }
            Step::Lookup(table, partial, point) => {
                let point: Vec<Value> = point.iter().map(|x| self.number(*x)).collect();
                Known { number: Some(self.lookup(*table, *partial, &point)), truth: None }
            }
            Step::Inside(table, point) => {
                let point: Vec<Value> = point.iter().map(|x| self.number(*x)).collect();
                Known { number: None, truth: Some(self.inside(*table, &point)) }
            }
            Step::Call(..) | Step::CallDifference(..) | Step::Draw(..) => {
                unreachable!("the schedule keeps these out of native code")
            }
        }
    }

    fn unary(&mut self, op: UnaryOp, a: Value) -> Value {
        match op {
            UnaryOp::Negate => self.cursor.ins().fneg(a),
            UnaryOp::Abs => self.cursor.ins().fabs(a),
            UnaryOp::Sqrt => self.cursor.ins().sqrt(a),
            UnaryOp::Floor if self.rounds => self.cursor.ins().floor(a),
            UnaryOp::Ceil if self.rounds => self.cursor.ins().ceil(a),
            UnaryOp::Sign => {
                // What is not a number stays so, and both zeros give zero.
                let (zero, one) = (self.constant(0.0), self.constant(1.0));
                let sign = self.cursor.ins().fcopysign(one, a);
                let ordered = self.cursor.ins().fcmp(FloatCC::Ordered, a, a);
                let sign = self.cursor.ins().select(ordered, sign, a);
                let is_zero = self.cursor.ins().fcmp(FloatCC::Equal, a, zero);
                self.cursor.ins().select(is_zero, zero, sign)
            }
            _ => functions::unary(op).map_or(a, |f| self.call(f as *const (), &[a])),
        }
    }

    fn binary(&mut self, op: BinaryOp, a: Operand, b: Operand) -> Known {
        let truth = |truth| Known { number: None, truth: Some(truth) };
        if let (Operand::Constant(a), Operand::Constant(b)) = (a, b)
            && comparison(op).is_some()
        {
            return Known {
                number: Some(self.constant(f64::from(compare(op, a, b)))),
                truth: None,
            };
        }
        if let Some(condition) = comparison(op) {
            let (a, b) = (self.number(a), self.number(b));
            return truth(self.cursor.ins().fcmp(condition, a, b));
        }
        if matches!(op, BinaryOp::And | BinaryOp::Or) {
            let (a, b) = (self.truth(a), self.truth(b));
            return truth(if op == BinaryOp::And {
                self.cursor.ins().band(a, b)
            } else {
                self.cursor.ins().bor(a, b)
            });
        }
        if op == BinaryOp::Power
            && let Operand::Constant(exponent) = b
            && let Some(number) = self.power(a, exponent)
        {
            return Known { number: Some(number), truth: None };
        }
        let (a, b) = (self.number(a), self.number(b));
        let number = match op {
            BinaryOp::Add => self.cursor.ins().fadd(a, b),
            BinaryOp::Subtract => self.cursor.ins().fsub(a, b),
            BinaryOp::Multiply => self.cursor.ins().fmul(a, b),
            BinaryOp::Divide => self.cursor.ins().fdiv(a, b),
            // The second operand if either is not a number.
            BinaryOp::Minimum | BinaryOp::Maximum => {
                let first = if op == BinaryOp::Minimum {
                    FloatCC::LessThanOrEqual
                } else {
                    FloatCC::GreaterThanOrEqual
                };
                let first = self.cursor.ins().fcmp(first, a, b);
                self.cursor.ins().select(first, a, b)
            }
            _ => functions::binary(op).map_or(a, |f| self.call(f as *const (), &[a, b])),
        };
        Known { number: Some(number), truth: None }
    }

    /// Powers that need no function. Rounding makes the last of them wrong by at
    /// most three units in the last place and the others by less, so that they stay
    /// within four of a power function that is wrong by less than one. For zeros,
    /// infinities and what is not a number they give the same.
    fn power(&mut self, a: Operand, exponent: f64) -> Option<Value> {
        let known = [-1.0, 0.5, 1.0, 2.0, 3.0, 4.0].contains(&exponent);
        let a = known.then(|| self.number(a))?;
        Some(if exponent == -1.0 {
            let one = self.constant(1.0);
            self.cursor.ins().fdiv(one, a)
        } else if exponent == 0.5 {
            // A square root keeps the sign of zero and has no value for minus infinity.
            let zero = self.constant(0.0);
            let positive = self.cursor.ins().fadd(a, zero);
            let root = self.cursor.ins().sqrt(positive);
            let (low, high) = (self.constant(f64::NEG_INFINITY), self.constant(f64::INFINITY));
            let is_low = self.cursor.ins().fcmp(FloatCC::Equal, a, low);
            self.cursor.ins().select(is_low, high, root)
        } else if exponent == 1.0 {
            a
        } else {
            let square = self.cursor.ins().fmul(a, a);
            match exponent {
                2.0 => square,
                3.0 => self.cursor.ins().fmul(square, a),
                _ => self.cursor.ins().fmul(square, square),
            }
        })
    }

    fn call(&mut self, function: *const (), arguments: &[Value]) -> Value {
        let address = (function.expose_provenance() as u64).cast_signed();
        let address = self.cursor.ins().iconst(I64, address);
        let signature = self.signatures[arguments.len() - 1];
        let call = self.cursor.ins().call_indirect(signature, address, arguments);
        self.cursor.func.dfg.first_result(call)
    }
}
