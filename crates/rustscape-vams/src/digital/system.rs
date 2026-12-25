//! Functions of the system.

use rustscape_digital::{Bits, Clock, Op, RealFunction, RealOperator};
use rustscape_ir::Law;

use super::{Elaborator, Type};
use crate::report::Outcome;
use crate::syntax::{Kind, Leaf, Node};

const WHOLE: Type = Type::Bits { width: 32, signed: true };

/// What a function of the system does.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Function {
    Now(Clock),
    Random,
    Distribution(Law),
    /// Gives the argument another sign.
    Sign(bool),
    Truncate,
    ToReal,
    ToBits,
    FromBits,
    CountBits,
    Real(RealFunction),
    RealPair(RealOperator),
}

fn function(name: &str) -> Option<Function> {
    use RealFunction as R;
    Some(match name {
        "$time" => Function::Now(Clock::Time),
        "$stime" => Function::Now(Clock::Short),
        "$realtime" => Function::Now(Clock::Real),
        "$random" => Function::Random,
        "$dist_uniform" => Function::Distribution(Law::Uniform),
        "$dist_normal" => Function::Distribution(Law::Normal),
        "$dist_exponential" => Function::Distribution(Law::Exponential),
        "$dist_poisson" => Function::Distribution(Law::Poisson),
        "$dist_chi_square" => Function::Distribution(Law::ChiSquare),
        "$dist_t" => Function::Distribution(Law::Student),
        "$dist_erlang" => Function::Distribution(Law::Erlang),
        "$signed" => Function::Sign(true),
        "$unsigned" => Function::Sign(false),
        "$rtoi" => Function::Truncate,
        "$itor" => Function::ToReal,
        "$realtobits" => Function::ToBits,
        "$bitstoreal" => Function::FromBits,
        "$clog2" => Function::CountBits,
        "$ln" => Function::Real(R::Ln),
        "$log10" => Function::Real(R::Log10),
        "$exp" => Function::Real(R::Exp),
        "$sqrt" => Function::Real(R::Sqrt),
        "$floor" => Function::Real(R::Floor),
        "$ceil" => Function::Real(R::Ceil),
        "$sin" => Function::Real(R::Sin),
        "$cos" => Function::Real(R::Cos),
        "$tan" => Function::Real(R::Tan),
        "$asin" => Function::Real(R::Asin),
        "$acos" => Function::Real(R::Acos),
        "$atan" => Function::Real(R::Atan),
        "$sinh" => Function::Real(R::Sinh),
        "$cosh" => Function::Real(R::Cosh),
        "$tanh" => Function::Real(R::Tanh),
        "$asinh" => Function::Real(R::Asinh),
        "$acosh" => Function::Real(R::Acosh),
        "$atanh" => Function::Real(R::Atanh),
        "$pow" => Function::RealPair(RealOperator::Power),
        "$hypot" => Function::RealPair(RealOperator::Hypotenuse),
        "$atan2" => Function::RealPair(RealOperator::Atan2),
        _ => return None,
    })
}

/// The clause for functions and tasks that the standard has but rustscape
/// does not.
pub(super) fn clause(name: &str) -> Option<&'static str> {
    Some(match name {
        "$fopen" | "$fclose" | "$fdisplay" | "$fdisplayb" | "$fdisplayo" | "$fdisplayh"
        | "$fwrite" | "$fwriteb" | "$fwriteo" | "$fwriteh" | "$fstrobe" | "$fstrobeb"
        | "$fstrobeo" | "$fstrobeh" | "$fmonitor" | "$fmonitorb" | "$fmonitoro" | "$fmonitorh"
        | "$fgetc" | "$ungetc" | "$fgets" | "$fscanf" | "$sscanf" | "$fread" | "$ftell"
        | "$fseek" | "$rewind" | "$fflush" | "$ferror" | "$feof" => "17.2",
        "$sdf_annotate" => "17.2.10",
        "$async$and$array" | "$sync$and$array" | "$async$and$plane" | "$sync$and$plane"
        | "$async$nand$array" | "$sync$nand$array" | "$async$nand$plane" | "$sync$nand$plane"
        | "$async$or$array" | "$sync$or$array" | "$async$or$plane" | "$sync$or$plane"
        | "$async$nor$array" | "$sync$nor$array" | "$async$nor$plane" | "$sync$nor$plane" => "17.5",
        "$q_initialize" | "$q_add" | "$q_remove" | "$q_full" | "$q_exam" => "17.6",
        "$test$plusargs" | "$value$plusargs" => "17.10",
        "$dumpports" | "$dumpportsoff" | "$dumpportson" | "$dumpportsall" | "$dumpportslimit"
        | "$dumpportsflush" => "18.3",
        "$setup" | "$hold" | "$setuphold" | "$recovery" | "$removal" | "$recrem" | "$skew"
        | "$timeskew" | "$fullskew" | "$period" | "$width" | "$nochange" => "15",
        _ => return None,
    })
}

impl<'t> Elaborator<'_, 't> {
    fn system_function(&self, node: Node<'t>) -> Outcome<(Leaf<'t>, Function)> {
        let name = node.leaves().next().ok_or(crate::report::Reported)?;
        function(name.raw()).map(|function| (name, function)).ok_or_else(|| self.unknown(name))
    }

    /// Reports a function or task of the system that cannot be used.
    pub(super) fn unknown(&self, name: Leaf<'t>) -> crate::report::Reported {
        let text = name.raw();
        let drivers = ["$driver_count", "$driver_state", "$driver_strength", "$receiver_count"];
        if self.mixed.is_some() && drivers.contains(&text) {
            return self.refuse_mixed(name.place(), &format!("`{text}`"), "9.22");
        }
        if let Some(clause) = clause(text) {
            return self.refuse(name.place(), &format!("`{text}`"), clause);
        }
        let message = if function(text).is_some() {
            format!("`{text}` is a function and no task")
        } else if super::task::is_task(text) {
            format!("`{text}` is a task, which has no value")
        } else {
            format!("there is no function or task `{text}`")
        };
        self.error(name.place(), "unknown-function", message)
    }

    pub(super) fn arguments(node: Node<'t>) -> Vec<Node<'t>> {
        node.child(Kind::Arguments).into_iter().flat_map(Node::nodes).collect()
    }

    pub(super) fn system_kind(&mut self, scope: usize, node: Node<'t>) -> Outcome<Type> {
        let (_, function) = self.system_function(node)?;
        let arguments = Self::arguments(node);
        Ok(match function {
            Function::Now(Clock::Time) | Function::ToBits => {
                Type::Bits { width: 64, signed: false }
            }
            Function::Now(Clock::Short) => Type::Bits { width: 32, signed: false },
            Function::Random
            | Function::Distribution(_)
            | Function::Truncate
            | Function::CountBits => WHOLE,
            Function::Sign(signed) => {
                self.check_count(node, arguments.len(), 1)?;
                match self.kind(scope, arguments[0])? {
                    Type::Bits { width, .. } => Type::Bits { width, signed },
                    Type::Real => {
                        let message = "a real number has always a sign";
                        return Err(self.error(node.place(), "type-mismatch", message));
                    }
                }
            }
            Function::Now(Clock::Real)
            | Function::ToReal
            | Function::FromBits
            | Function::Real(_)
            | Function::RealPair(_) => Type::Real,
        })
    }

    /// Leaves the value of a function on the stack.
    pub(super) fn system_call(&mut self, scope: usize, node: Node<'t>) -> Outcome<Type> {
        let (_, function) = self.system_function(node)?;
        let arguments = Self::arguments(node);
        let count = match function {
            Function::Now(_) => 0,
            Function::Random => arguments.len().min(1),
            Function::Distribution(law) => law.arguments() + 1,
            Function::RealPair(_) => 2,
            _ => 1,
        };
        self.check_count(node, arguments.len(), count)?;
        let kind = self.system_kind(scope, node)?;
        match function {
            Function::Now(clock) => {
                if self.out.constant {
                    return Err(self.error(node.place(), "not-constant", "time is not constant"));
                }
                let (unit, _) = self.ticks(scope);
                self.op(Op::Now { clock, unit });
            }
            Function::Random | Function::Distribution(_) => {
                return self.random(scope, node, function, &arguments);
            }
            Function::Sign(_) => {
                self.natural(scope, arguments[0])?;
            }
            Function::FromBits => {
                self.assigned(scope, arguments[0], Type::Bits { width: 64, signed: false })?;
                self.op(Op::BitsReal);
            }
            Function::CountBits => {
                let own = self.natural(scope, arguments[0])?;
                self.adapt(own, if own == Type::Real { WHOLE } else { own });
                self.op(Op::CountBits);
                self.op(Op::Resize { width: 32, signed: false });
            }
            Function::Truncate
            | Function::ToReal
            | Function::ToBits
            | Function::Real(_)
            | Function::RealPair(_) => {
                for argument in arguments {
                    self.expression(scope, argument, Type::Real)?;
                }
                match function {
                    Function::Truncate => self.op(Op::Truncate),
                    Function::ToBits => self.op(Op::RealBits),
                    Function::Real(own) => self.op(Op::RealFunction(own)),
                    Function::RealPair(own) => self.op(Op::RealBinary(own)),
                    _ => {}
                }
            }
        }
        Ok(kind)
    }

    /// A random number. The seed is a variable, which gets the next one.
    fn random(
        &mut self,
        scope: usize,
        node: Node<'t>,
        function: Function,
        arguments: &[Node<'t>],
    ) -> Outcome<Type> {
        if self.out.constant {
            let message = "a random number is not constant";
            return Err(self.error(node.place(), "not-constant", message));
        }
        let Some((seed, rest)) = arguments.split_first() else {
            self.op(Op::Random { seed: false });
            return Ok(WHOLE);
        };
        let target = self.target(scope, *seed, super::target::Use::Blocking)?;
        self.assigned(scope, *seed, WHOLE)?;
        for argument in rest {
            self.assigned(scope, *argument, WHOLE)?;
        }
        self.op(match function {
            Function::Distribution(law) => Op::Distribution(law),
            _ => Op::Random { seed: true },
        });
        self.adapt(WHOLE, target.kind());
        self.store(scope, &target)?;
        Ok(WHOLE)
    }

    /// The text of a constant argument.
    pub(super) fn fixed_text(node: Node<'t>) -> Option<String> {
        let node = super::select::plain(node);
        (node.kind() == Kind::Text)
            .then(|| crate::literal::string(node.leaves().next().map_or("", Leaf::raw)))
    }

    pub(super) fn push_text(&mut self, text: &str) {
        self.push(Bits::from_text(text));
    }
}
