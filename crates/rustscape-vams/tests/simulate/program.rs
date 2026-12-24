//! Random programs, compared with an interpreter that runs them directly.
//!
//! The interpreter below knows nothing of the crate. It works on the tree from
//! which the text of a program is written.

use std::fmt::Write as _;

use super::{project, ready};

/// Numbers that look random and are the same each time.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 = self.0.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(0x1405_7b7e_f767_814f);
        let mixed = (self.0 ^ (self.0 >> 31)).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        usize::try_from((mixed >> 33) % sides as u64).unwrap()
    }
}

/// A whole-number expression.
enum Int {
    Literal(i32),
    Variable(usize),
    Element(Box<Int>),
    Binary(&'static str, Box<Int>, Box<Int>),
    Unary(&'static str, Box<Int>),
    Call(&'static str, Box<Int>, Box<Int>),
    Choice(Box<Int>, Box<Int>, Box<Int>),
    Compare(&'static str, Box<Real>, Box<Real>),
    Round(Box<Real>),
}

enum Real {
    Literal(f64),
    Variable(usize),
    Binary(&'static str, Box<Real>, Box<Real>),
    Call(&'static str, Box<Real>, Box<Real>),
    Choice(Box<Int>, Box<Real>, Box<Real>),
    From(Box<Int>),
}

enum Do {
    SetInt(usize, Int),
    SetReal(usize, Real),
    SetElement(Int, Int),
    If(Int, Vec<Do>, Vec<Do>),
    Case(Int, Vec<(Vec<i32>, Vec<Do>)>, Vec<Do>),
    /// At most this many passes, or fewer if a condition fails.
    While(usize, i32, Int, Vec<Do>),
    Repeat(Int, Vec<Do>),
    /// A named block, left by `Disable` with its number.
    Block(usize, Vec<Do>),
    Disable(usize),
    Break,
    Continue,
    /// `total = total + mix(i, output r, inout i)`
    Mix(usize, Int, usize, usize),
}

const INTS: usize = 4;
const REALS: usize = 3;

struct Writer {
    dice: Dice,
    blocks: Vec<usize>,
    loops: usize,
    /// Counters of loops, which nothing else assigns.
    counters: usize,
    count: usize,
}

impl Writer {
    fn int(&mut self, depth: usize) -> Int {
        let inner = |own: &mut Self| Box::new(own.int(depth - 1));
        if depth == 0 {
            return match self.dice.roll(5) {
                0 => Int::Literal([0, 1, -1, 7, 1000, i32::MAX, i32::MIN + 1][self.dice.roll(7)]),
                1 => Int::Element(Box::new(Int::Variable(self.dice.roll(INTS)))),
                _ => Int::Variable(self.dice.roll(INTS)),
            };
        }
        match self.dice.roll(9) {
            0..=2 => {
                let operators = [
                    "+", "-", "*", "/", "%", "&", "|", "^", "<<", ">>", "==", "!=", "<", "<=", ">",
                    ">=", "&&", "||", "~^",
                ];
                let operator = operators[self.dice.roll(operators.len())];
                Int::Binary(operator, inner(self), inner(self))
            }
            3 => Int::Unary(["-", "~", "!"][self.dice.roll(3)], inner(self)),
            4 => {
                Int::Call(["min", "max", "abs", "pow"][self.dice.roll(4)], inner(self), inner(self))
            }
            5 => Int::Choice(inner(self), inner(self), inner(self)),
            6 => {
                let operator = ["<", "<=", ">", ">=", "==", "!="][self.dice.roll(6)];
                let sides = [0, 1].map(|_| Box::new(self.real(depth - 1)));
                let [a, b] = sides;
                Int::Compare(operator, a, b)
            }
            7 => Int::Round(Box::new(self.real(depth - 1))),
            _ => Int::Element(inner(self)),
        }
    }

    fn real(&mut self, depth: usize) -> Real {
        let inner = |own: &mut Self| Box::new(own.real(depth - 1));
        if depth == 0 {
            return match self.dice.roll(3) {
                0 => Real::Literal([0.0, 0.5, -2.25, 3.0, 1e-3][self.dice.roll(5)]),
                _ => Real::Variable(self.dice.roll(REALS)),
            };
        }
        match self.dice.roll(6) {
            0..=1 => {
                Real::Binary(["+", "-", "*", "/"][self.dice.roll(4)], inner(self), inner(self))
            }
            2 => Real::Call(
                ["min", "max", "abs", "floor"][self.dice.roll(4)],
                inner(self),
                inner(self),
            ),
            3 => Real::Choice(Box::new(self.int(depth - 1)), inner(self), inner(self)),
            4 => Real::From(Box::new(self.int(depth - 1))),
            _ => Real::Variable(self.dice.roll(REALS)),
        }
    }

    fn list(&mut self, depth: usize, most: usize) -> Vec<Do> {
        let count = 1 + self.dice.roll(most);
        (0..count).map(|_| self.statement(depth)).collect()
    }

    fn statement(&mut self, depth: usize) -> Do {
        if depth == 0 {
            return match self.dice.roll(8) {
                0..=2 => Do::SetInt(self.dice.roll(INTS), self.int(2)),
                3..=4 => Do::SetReal(self.dice.roll(REALS), self.real(2)),
                5 => Do::SetElement(self.int(1), self.int(1)),
                6 if self.loops > 0 => {
                    [Do::Break, Do::Continue].into_iter().nth(self.dice.roll(2)).unwrap()
                }
                7 if !self.blocks.is_empty() => {
                    Do::Disable(self.blocks[self.dice.roll(self.blocks.len())])
                }
                _ => {
                    let (first, second) = (self.dice.roll(INTS), self.dice.roll(INTS));
                    Do::Mix(first, self.int(1), self.dice.roll(REALS), second)
                }
            };
        }
        match self.dice.roll(8) {
            0..=1 => Do::If(self.int(2), self.list(depth - 1, 3), self.list(depth - 1, 2)),
            2 => {
                let items = (0..=self.dice.roll(3))
                    .map(|_| {
                        let labels = (0..=self.dice.roll(2))
                            .map(|_| i32::try_from(self.dice.roll(5)).unwrap() - 1)
                            .collect();
                        (labels, self.list(depth - 1, 2))
                    })
                    .collect();
                Do::Case(self.int(1), items, self.list(depth - 1, 2))
            }
            3 => {
                let counter = self.counters;
                self.counters += 1;
                self.loops += 1;
                let passes = i32::try_from(1 + self.dice.roll(4)).unwrap();
                let list = self.list(depth - 1, 3);
                self.loops -= 1;
                Do::While(counter, passes, self.int(1), list)
            }
            4 => {
                self.loops += 1;
                let list = self.list(depth - 1, 3);
                self.loops -= 1;
                let count = Int::Binary("&", Box::new(self.int(1)), Box::new(Int::Literal(3)));
                Do::Repeat(count, list)
            }
            5 => {
                self.count += 1;
                let number = self.count;
                self.blocks.push(number);
                let list = self.list(depth - 1, 4);
                self.blocks.pop();
                Do::Block(number, list)
            }
            _ => self.statement(0),
        }
    }
}

// --- The text

fn write_int(e: &Int) -> String {
    match e {
        Int::Literal(value) => format!("({value})"),
        Int::Variable(k) => format!("i{k}"),
        Int::Element(index) => format!("a[{} & 3]", write_int(index)),
        // Neither zero nor -1, with which the smallest number does not fit.
        Int::Binary(op @ ("/" | "%"), a, b) => {
            format!("({} {op} (3 + ({} & 7)))", write_int(a), write_int(b))
        }
        Int::Binary(op, a, b) => format!("({} {op} {})", write_int(a), write_int(b)),
        Int::Unary(op, a) => format!("({op} {})", write_int(a)),
        Int::Call("abs", a, _) => format!("abs({})", write_int(a)),
        Int::Call("pow", a, b) => format!("({} ** ({} & 7))", write_int(a), write_int(b)),
        Int::Call(name, a, b) => format!("{name}({}, {})", write_int(a), write_int(b)),
        Int::Choice(a, b, c) => {
            format!("({} ? {} : {})", write_int(a), write_int(b), write_int(c))
        }
        Int::Compare(op, a, b) => format!("({} {op} {})", write_real(a), write_real(b)),
        Int::Round(a) => format!("round({})", write_real(a)),
    }
}

fn write_real(e: &Real) -> String {
    match e {
        Real::Literal(value) => format!("({value:?})"),
        Real::Variable(k) => format!("r{k}"),
        Real::Binary("/", a, b) => format!("({} / (2.0 + abs({})))", write_real(a), write_real(b)),
        Real::Binary(op, a, b) => format!("({} {op} {})", write_real(a), write_real(b)),
        Real::Call(name @ ("abs" | "floor"), a, _) => format!("{name}({})", write_real(a)),
        Real::Call(name, a, b) => format!("{name}({}, {})", write_real(a), write_real(b)),
        Real::Choice(a, b, c) => {
            format!("({} ? {} : {})", write_int(a), write_real(b), write_real(c))
        }
        // The sum makes it a real number.
        Real::From(a) => format!("({} * 1.0)", write_int(a)),
    }
}

fn write_list(list: &[Do], text: &mut String) {
    *text += "begin\n";
    for one in list {
        write_statement(one, text);
    }
    *text += "end\n";
}

fn write_statement(one: &Do, text: &mut String) {
    match one {
        Do::SetInt(k, value) => _ = writeln!(text, "i{k} = {};", write_int(value)),
        Do::SetReal(k, value) => {
            _ = writeln!(text, "r{k} = max(-1000.0, min(1000.0, {}));", write_real(value));
        }
        Do::SetElement(index, value) => {
            _ = writeln!(text, "a[{} & 3] = {};", write_int(index), write_int(value));
        }
        Do::If(condition, yes, no) => {
            _ = write!(text, "if ({}) ", write_int(condition));
            write_list(yes, text);
            *text += "else ";
            write_list(no, text);
        }
        Do::Case(value, items, otherwise) => {
            _ = writeln!(text, "case ({} & 3)", write_int(value));
            for (labels, list) in items {
                let labels: Vec<String> = labels.iter().map(ToString::to_string).collect();
                _ = write!(text, "{}: ", labels.join(", "));
                write_list(list, text);
            }
            *text += "default: ";
            write_list(otherwise, text);
            *text += "endcase\n";
        }
        Do::While(counter, passes, condition, list) => {
            _ = write!(
                text,
                "for (c{counter} = 0; c{counter} < {passes} && {}; c{counter} = c{counter} + 1) ",
                write_int(condition)
            );
            write_list(list, text);
        }
        Do::Repeat(count, list) => {
            _ = write!(text, "repeat ({}) ", write_int(count));
            write_list(list, text);
        }
        Do::Block(number, list) => {
            _ = writeln!(text, "begin : block{number}");
            for one in list {
                write_statement(one, text);
            }
            *text += "end\n";
        }
        Do::Disable(number) => _ = writeln!(text, "disable block{number};"),
        Do::Break => *text += "break;\n",
        Do::Continue => *text += "continue;\n",
        Do::Mix(result, input, output, both) => {
            _ = writeln!(
                text,
                "i{result} = i{result} + mix({}, r{output}, i{both});",
                write_int(input)
            );
        }
    }
}

const MIX: &str = "analog function integer mix;
  input x; output y; inout z; integer x, z, k; real y;
  begin
    mix = 0; y = 0.25 * (x & 15);
    for (k = 0; k < 3; k = k + 1) begin
      if ((x >> k) & 1) mix = mix + z; else z = z ^ x;
    end
  end
endfunction
";

// --- The interpreter

#[derive(Debug, Clone, PartialEq)]
struct Memory {
    ints: [i32; INTS],
    reals: [f64; REALS],
    list: [i32; 4],
}

#[derive(PartialEq)]
enum Way {
    On,
    Break,
    Continue,
    Leave(usize),
}

fn choose(index: i32) -> usize {
    usize::try_from(index & 3).unwrap()
}

impl Memory {
    fn int(&self, e: &Int) -> i32 {
        match e {
            Int::Literal(value) => *value,
            Int::Variable(k) => self.ints[*k],
            Int::Element(index) => self.list[choose(self.int(index))],
            Int::Binary(op, a, b) => {
                let (a, b) = (self.int(a), self.int(b));
                let shift = |left: bool| match u32::try_from(b) {
                    Ok(count @ 0..32) if left => a << count,
                    Ok(count @ 0..32) => (a.cast_unsigned() >> count).cast_signed(),
                    _ => 0,
                };
                match *op {
                    "+" => a.wrapping_add(b),
                    "-" => a.wrapping_sub(b),
                    "*" => a.wrapping_mul(b),
                    "/" => a / (3 + (b & 7)),
                    "%" => a % (3 + (b & 7)),
                    "&" => a & b,
                    "|" => a | b,
                    "^" => a ^ b,
                    "~^" => !(a ^ b),
                    "<<" => shift(true),
                    ">>" => shift(false),
                    "==" => i32::from(a == b),
                    "!=" => i32::from(a != b),
                    "<" => i32::from(a < b),
                    "<=" => i32::from(a <= b),
                    ">" => i32::from(a > b),
                    ">=" => i32::from(a >= b),
                    "&&" => i32::from(a != 0 && b != 0),
                    "||" => i32::from(a != 0 || b != 0),
                    other => panic!("{other}"),
                }
            }
            Int::Unary(op, a) => match (*op, self.int(a)) {
                ("-", a) => a.wrapping_neg(),
                ("~", a) => !a,
                (_, a) => i32::from(a == 0),
            },
            Int::Call(name, a, b) => {
                let (a, b) = (self.int(a), self.int(b));
                match *name {
                    "min" => a.min(b),
                    "max" => a.max(b),
                    "abs" => a.wrapping_abs(),
                    _ => (0..b & 7).fold(1, |product: i32, _| product.wrapping_mul(a)),
                }
            }
            Int::Choice(a, b, c) => self.int(if self.int(a) != 0 { b } else { c }),
            Int::Compare(op, a, b) => {
                let (a, b) = (self.real(a), self.real(b));
                i32::from(match *op {
                    "<" => a < b,
                    "<=" => a <= b,
                    ">" => a > b,
                    ">=" => a >= b,
                    "==" => a == b,
                    _ => a != b,
                })
            }
            #[allow(clippy::cast_possible_truncation)]
            Int::Round(a) => self.real(a).clamp(-1e6, 1e6).round() as i32,
        }
    }

    fn real(&self, e: &Real) -> f64 {
        match e {
            Real::Literal(value) => *value,
            Real::Variable(k) => self.reals[*k],
            Real::Binary(op, a, b) => {
                let (a, b) = (self.real(a), self.real(b));
                match *op {
                    "+" => a + b,
                    "-" => a - b,
                    "*" => a * b,
                    _ => a / (2.0 + b.abs()),
                }
            }
            Real::Call(name, a, b) => {
                let a = self.real(a);
                match *name {
                    "abs" => a.abs(),
                    "floor" => a.floor(),
                    "min" => a.min(self.real(b)),
                    _ => a.max(self.real(b)),
                }
            }
            Real::Choice(a, b, c) => self.real(if self.int(a) != 0 { b } else { c }),
            Real::From(a) => f64::from(self.int(a)),
        }
    }

    fn run(&mut self, list: &[Do]) -> Way {
        for one in list {
            let way = self.step(one);
            if way != Way::On {
                return way;
            }
        }
        Way::On
    }

    fn step(&mut self, one: &Do) -> Way {
        match one {
            Do::SetInt(k, value) => self.ints[*k] = self.int(value),
            Do::SetReal(k, value) => self.reals[*k] = self.real(value).clamp(-1000.0, 1000.0),
            Do::SetElement(index, value) => {
                let value = self.int(value);
                self.list[choose(self.int(index))] = value;
            }
            Do::If(condition, yes, no) => {
                return self.run(if self.int(condition) != 0 { yes } else { no });
            }
            Do::Case(value, items, otherwise) => {
                let value = self.int(value) & 3;
                let found = items.iter().find(|(labels, _)| labels.contains(&value));
                return self.run(found.map_or(otherwise, |(_, list)| list));
            }
            Do::While(_, passes, condition, list) => {
                for _ in 0..*passes {
                    if self.int(condition) == 0 {
                        break;
                    }
                    match self.run(list) {
                        Way::On | Way::Continue => {}
                        Way::Break => break,
                        way @ Way::Leave(_) => return way,
                    }
                }
            }
            Do::Repeat(count, list) => {
                for _ in 0..self.int(count) {
                    match self.run(list) {
                        Way::On | Way::Continue => {}
                        Way::Break => break,
                        way @ Way::Leave(_) => return way,
                    }
                }
            }
            Do::Block(number, list) => {
                let way = self.run(list);
                return if way == Way::Leave(*number) { Way::On } else { way };
            }
            Do::Disable(number) => return Way::Leave(*number),
            Do::Break => return Way::Break,
            Do::Continue => return Way::Continue,
            Do::Mix(result, input, output, both) => {
                let before = self.ints[*result];
                let x = self.int(input);
                let (mut z, mut sum) = (self.ints[*both], 0_i32);
                for k in 0..3 {
                    if (x >> k) & 1 == 1 {
                        sum = sum.wrapping_add(z);
                    } else {
                        z ^= x;
                    }
                }
                self.reals[*output] = 0.25 * f64::from(x & 15);
                self.ints[*both] = z;
                self.ints[*result] = before.wrapping_add(sum);
            }
        }
        Way::On
    }
}

// --- The comparison

fn declarations(counters: usize) -> String {
    let mut text = String::from(
        "electrical s, gnd; ground gnd;\n(* desc = \"\" *) integer i0, i1, i2, i3;\n\
         (* desc = \"\" *) real r0, r1, r2;\n(* desc = \"\" *) integer a[0:3];\n",
    );
    for counter in 0..counters {
        _ = writeln!(text, "integer c{counter};");
    }
    let round = "analog function integer round; input x; real x;
        round = max(-1e6, min(1e6, x)); endfunction\n";
    text + round + MIX
}

#[track_caller]
fn compare(run: &rustscape_solve::Simulator, memory: &Memory, text: &str) {
    let value = |name: String| run.value(&name).unwrap();
    let same = |name: String, expected: f64| {
        let value = value(name.clone());
        let near = (value - expected).abs() <= 1e-9 * expected.abs().max(1.0);
        assert!(near, "{name} is {value}, not {expected} in\n{text}");
    };
    for (k, expected) in memory.ints.iter().enumerate() {
        same(format!("i{k}"), f64::from(*expected));
    }
    for (k, expected) in memory.list.iter().enumerate() {
        same(format!("a[{k}]"), f64::from(*expected));
    }
    for (k, expected) in memory.reals.iter().enumerate() {
        same(format!("r{k}"), *expected);
    }
}

const START: Memory = Memory { ints: [0; INTS], reals: [0.0; REALS], list: [0; 4] };

fn program(seed: u64) -> (Vec<Do>, usize) {
    let dice = Dice(seed.wrapping_mul(0x9e37_79b9));
    let mut writer = Writer { dice, blocks: Vec::new(), loops: 0, counters: 0, count: 0 };
    let list = writer.list(2, 6);
    (list, writer.counters)
}

/// The program runs at each tick of a clock and keeps all variables.
#[test]
fn programs_in_events_do_what_an_interpreter_does() {
    for seed in 0..100 {
        let (list, counters) = program(seed);
        let mut text = format!("module top;\n{}analog begin\n", declarations(counters));
        text += "@(timer(1m, 1m)) begin i0 = i0 + 1; r0 = 0.37 * i0;\n";
        write_list(&list, &mut text);
        text += "end end endmodule\n";
        let model = project(&text).model("top", &[]);
        let model = model.unwrap_or_else(|errors| panic!("{} in\n{text}", errors[0]));
        let mut run = ready(&model);
        let mut memory = START;
        for tick in 1..=5 {
            run.advance(f64::from(tick) * 1e-3 + 0.5e-3).unwrap();
            memory.ints[0] = memory.ints[0].wrapping_add(1);
            memory.reals[0] = 0.37 * f64::from(memory.ints[0]);
            memory.run(&list);
            compare(&run, &memory, &text);
        }
    }
}

/// The program runs at every solution, beginning with the same variables.
#[test]
fn programs_at_every_solution_do_what_an_interpreter_does() {
    for seed in 1000..1100 {
        let (list, counters) = program(seed);
        let mut text = format!("module top;\n{}analog begin\n", declarations(counters));
        text += "V(s, gnd) <+ 1000 * $abstime;\n";
        // Some conditions watch the time, others a voltage.
        let input = if seed % 2 == 0 { "1000 * $abstime" } else { "V(s)" };
        _ = writeln!(text, "r0 = {input}; r1 = 1; r2 = 0; i1 = 5; i2 = -3; i3 = 0;");
        text += "i0 = 2 * r0; a[0] = 1; a[1] = i0; a[2] = -7; a[3] = 1 << 30;\n";
        write_list(&list, &mut text);
        text += "end endmodule\n";
        let model = project(&text).model("top", &[]);
        let model = model.unwrap_or_else(|errors| panic!("{} in\n{text}", errors[0]));
        let mut run = ready(&model);
        for time in [0.3e-3, 1.1e-3, 1.9e-3, 4.7e-3] {
            run.advance(time).unwrap_or_else(|errors| panic!("{} in\n{text}", errors[0]));
            let input = 1000.0 * time;
            #[allow(clippy::cast_possible_truncation)]
            let first = (2.0 * input).round() as i32;
            let mut memory = Memory {
                ints: [first, 5, -3, 0],
                reals: [input, 1.0, 0.0],
                list: [1, first, -7, 1 << 30],
            };
            memory.run(&list);
            compare(&run, &memory, &text);
        }
    }
}
