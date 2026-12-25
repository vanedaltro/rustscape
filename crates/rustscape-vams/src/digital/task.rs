//! Tasks of the system.

use rustscape_digital::{
    Argument, Memory, Op, Radix, Show, ShowKind, Variable as Place, formats_with,
};

use super::select::{Thing, plain};
use super::target::Use;
use super::{Elaborator, Type};
use crate::report::{Outcome, Reported};
use crate::syntax::{Kind, Node};

const WHOLE: Type = Type::Bits { width: 32, signed: true };

/// Tasks that write a line: the name without the letter of a base.
const WRITERS: [(&str, ShowKind, bool); 4] = [
    ("$display", ShowKind::Now, true),
    ("$write", ShowKind::Now, false),
    ("$strobe", ShowKind::Strobe, true),
    ("$monitor", ShowKind::Monitor, true),
];

const OTHERS: [&str; 21] = [
    "$monitoron",
    "$monitoroff",
    "$finish",
    "$stop",
    "$timeformat",
    "$printtimescale",
    "$readmemb",
    "$readmemh",
    "$sformat",
    "$swrite",
    "$swriteb",
    "$swriteo",
    "$swriteh",
    "$dumpfile",
    "$dumpvars",
    "$dumpon",
    "$dumpoff",
    "$dumpall",
    "$dumplimit",
    "$dumpflush",
    "$random",
];

/// The base of numbers that the last letter of a name selects.
fn radix(rest: &str) -> Option<Radix> {
    Some(match rest {
        "" => Radix::Decimal,
        "b" => Radix::Binary,
        "o" => Radix::Octal,
        "h" => Radix::Hexadecimal,
        _ => return None,
    })
}

fn writer(name: &str) -> Option<(ShowKind, bool, Radix)> {
    WRITERS
        .iter()
        .find_map(|(word, kind, line)| Some((*kind, *line, radix(name.strip_prefix(word)?)?)))
}

pub(super) fn is_task(name: &str) -> bool {
    writer(name).is_some() || OTHERS[..OTHERS.len() - 1].contains(&name)
}

/// The name of a time such as 10 ns.
fn spelled(exponent: i32) -> String {
    let units = ["fs", "ps", "ns", "us", "ms", "s"];
    let steps = exponent + 15;
    let unit = usize::try_from(steps / 3).unwrap_or(0).min(units.len() - 1);
    let zeros = steps - 3 * i32::try_from(unit).unwrap_or(0);
    format!("1{}{}", "0".repeat(usize::try_from(zeros).unwrap_or(0)), units[unit])
}

impl<'t> Elaborator<'_, 't> {
    pub(super) fn system_task(&mut self, scope: usize, node: Node<'t>) -> Outcome {
        let name = node.leaves().next().ok_or(Reported)?;
        let arguments = Self::arguments(node);
        // They do not change what a constant function returns.
        if self.out.constant && is_task(name.raw()) {
            return Ok(());
        }
        if let Some((kind, line, radix)) = writer(name.raw()) {
            let number = self.shown(scope, &arguments, kind, line, radix)?;
            self.op(Op::Show(number));
            return Ok(());
        }
        let empty = |own: &Self| own.check_count(node, arguments.len(), 0);
        match name.raw() {
            "$finish" | "$stop" => {
                if let Some(level) = arguments.first() {
                    self.check_count(node, arguments.len(), 1)?;
                    self.whole(scope, *level)?;
                }
                self.op(if name.is("$finish") { Op::Finish } else { Op::Stop });
            }
            "$monitoron" | "$monitoroff" => {
                empty(self)?;
                self.op(Op::Monitoring(name.is("$monitoron")));
            }
            "$dumpon" | "$dumpoff" => {
                empty(self)?;
                self.op(Op::Dumping(name.is("$dumpon")));
            }
            "$dumpall" => {
                empty(self)?;
                self.op(Op::DumpAll);
            }
            // The file is always written in time.
            "$dumpflush" => empty(self)?,
            "$dumplimit" => {
                self.check_count(node, arguments.len(), 1)?;
                self.natural(scope, arguments[0])?;
                self.op(Op::DumpLimit);
            }
            "$dumpfile" => {
                self.check_count(node, arguments.len(), 1)?;
                self.natural(scope, arguments[0])?;
                self.op(Op::DumpFile);
            }
            "$dumpvars" => self.dump_variables(scope, &arguments)?,
            "$timeformat" => self.time_format(scope, node, &arguments)?,
            "$printtimescale" => self.print_timescale(scope, node, &arguments)?,
            "$readmemb" | "$readmemh" => {
                self.read_memory(scope, node, &arguments, name.is("$readmemh"))?;
            }
            "$sformat" => {
                if arguments.len() < 2 {
                    self.check_count(node, arguments.len(), 2)?;
                }
                if Self::fixed_text(arguments[1]).is_none() {
                    let what = "a format of `$sformat` that is no text in quotes";
                    return Err(self.refuse(arguments[1].place(), what, "17.2.3"));
                }
                self.compose(scope, arguments[0], &arguments[1..], Radix::Decimal)?;
            }
            "$random" => {
                self.system_call(scope, node)?;
                self.op(Op::Drop(1));
            }
            other => {
                let Some(radix) = other.strip_prefix("$swrite").and_then(radix) else {
                    return Err(self.unknown(name));
                };
                let Some((target, rest)) = arguments.split_first() else {
                    return self.check_count(node, 0, 1);
                };
                self.compose(scope, *target, rest, radix)?;
            }
        }
        Ok(())
    }

    /// Writes a text into a variable.
    fn compose(
        &mut self,
        scope: usize,
        target: Node<'t>,
        arguments: &[Node<'t>],
        radix: Radix,
    ) -> Outcome {
        let target = self.target(scope, target, Use::Blocking)?;
        if target.kind() == Type::Real {
            let message = "a real variable cannot hold a text";
            return Err(self.error(arguments[0].place(), "type-mismatch", message));
        }
        let number = self.shown(scope, arguments, ShowKind::Now, false, radix)?;
        self.op(Op::Compose(number));
        self.op(Op::Resize { width: target.kind().width(), signed: false });
        self.store(scope, &target)
    }

    /// The number of a list of arguments to be shown.
    fn shown(
        &mut self,
        scope: usize,
        nodes: &[Node<'t>],
        kind: ShowKind,
        line: bool,
        radix: Radix,
    ) -> Outcome<u32> {
        self.check_formats(nodes)?;
        let mut arguments = Vec::with_capacity(nodes.len());
        for node in nodes {
            arguments.push(self.argument(scope, *node, kind)?);
        }
        let (unit, _) = self.ticks(scope);
        let path = self.scopes[scope].path.clone();
        let shows = &mut self.out.program.shows;
        shows.push(Show { kind, line, radix, scope: path, unit, arguments });
        Ok(super::emit::position(shows.len() - 1))
    }

    /// Makes sure that there is a value for each format.
    fn check_formats(&self, nodes: &[Node<'t>]) -> Outcome {
        let mut nodes = nodes.iter();
        while let Some(node) = nodes.next() {
            let Some(text) = Self::fixed_text(*node) else { continue };
            let more = if self.mixed.is_some() { "r" } else { "" };
            let count = formats_with(&text, more).map_err(|letter| {
                let message = format!("there is no format `%{}`", letter.escape_default());
                let help = "the formats are %b %o %d %h %x %c %s %t %v %e %f %g %m and %%";
                self.error_help(node.place(), "invalid-format", message, help)
            })?;
            for _ in 0..count {
                if nodes.next().is_none_or(|node| node.kind() == Kind::Empty) {
                    let message = "a format has no value behind the text";
                    return Err(self.error(node.place(), "wrong-arguments", message));
                }
            }
        }
        Ok(())
    }

    fn argument(&mut self, scope: usize, node: Node<'t>, kind: ShowKind) -> Outcome<Argument> {
        if node.kind() == Kind::Empty {
            return Ok(Argument::Empty);
        }
        if let Some(text) = Self::fixed_text(node) {
            return Ok(Argument::Text(text));
        }
        let own = self.kind(scope, node)?;
        let node = plain(node);
        let time = node.kind() == Kind::Call
            && node
                .leaves()
                .next()
                .is_some_and(|leaf| matches!(leaf.raw(), "$time" | "$stime" | "$realtime"));
        let before = std::mem::replace(&mut self.out.reads_local, false);
        let entry = self.aside(|own| own.natural(scope, node).map(|_| ()));
        let local = std::mem::replace(&mut self.out.reads_local, before);
        let entry = entry?;
        if local && kind != ShowKind::Now {
            let what = "a variable of an automatic task in `$strobe` or `$monitor`";
            return Err(self.refuse(node.place(), what, "10.2.1"));
        }
        let net = match self.quietly(|own| own.fixed_parts(scope, node)).flatten().as_deref() {
            Some([part]) if part.width == 1 && own != Type::Real => {
                Some((part.signal, part.offset))
            }
            _ => None,
        };
        Ok(Argument::Value { entry, signed: own.is_signed(), time, net })
    }

    fn time_format(&mut self, scope: usize, node: Node<'t>, arguments: &[Node<'t>]) -> Outcome {
        if arguments.is_empty() {
            self.push_number(i64::from(self.tick));
            self.push_number(0);
            self.push_text("");
            self.push_number(20);
        } else {
            self.check_count(node, arguments.len(), 4)?;
            for (index, argument) in arguments.iter().enumerate() {
                if index == 2 {
                    self.natural(scope, *argument)?;
                } else {
                    self.assigned(scope, *argument, WHOLE)?;
                }
            }
        }
        self.op(Op::TimeFormat);
        Ok(())
    }

    fn print_timescale(&mut self, scope: usize, node: Node<'t>, arguments: &[Node<'t>]) -> Outcome {
        let own = match arguments {
            [] => self.scopes[scope].module,
            [name] if name.kind() == Kind::Name => self.scope_of(scope, *name)?,
            _ => return self.check_count(node, arguments.len(), 1),
        };
        let (unit, precision) = self.scopes[own].timescale;
        let path = self.scopes[own].path.replace('%', "%%");
        let text = format!("Time scale of ({path}) is {} / {}", spelled(unit), spelled(precision));
        self.out.program.shows.push(Show {
            kind: ShowKind::Now,
            line: true,
            radix: Radix::Decimal,
            scope: String::new(),
            unit: 1,
            arguments: vec![Argument::Text(text)],
        });
        let number = super::emit::position(self.out.program.shows.len() - 1);
        self.op(Op::Show(number));
        Ok(())
    }

    fn read_memory(
        &mut self,
        scope: usize,
        node: Node<'t>,
        arguments: &[Node<'t>],
        hexadecimal: bool,
    ) -> Outcome {
        if !(2..=4).contains(&arguments.len()) {
            return self.check_count(node, arguments.len(), 2);
        }
        let memory = plain(arguments[1]);
        let wrong = |own: &Self| {
            let message = "expected an array of vectors with one range";
            Err(own.error(memory.place(), "type-mismatch", message))
        };
        if memory.kind() != Kind::Name {
            return wrong(self);
        }
        let found = self.find(scope, memory)?;
        let super::Symbol::Variable(variable) = found.symbol else { return wrong(self) };
        let own = &self.variables[variable];
        let [range] = own.dimensions[..] else { return wrong(self) };
        if own.shape.is_real() || !found.indices.is_empty() {
            return wrong(self);
        }
        let Place::Signal(signal) = self.place_of(variable, memory.place())? else {
            let what = "`$readmemb` and `$readmemh` for an automatic variable";
            return Err(self.refuse(memory.place(), what, "10.2.1"));
        };
        self.natural(scope, arguments[0])?;
        for limit in &arguments[2..] {
            self.natural(scope, *limit)?;
        }
        let limits = super::emit::position(arguments.len() - 2);
        let memories = &mut self.out.program.memories;
        memories.push(Memory { signal, range, hexadecimal, limits });
        let number = super::emit::position(memories.len() - 1);
        self.op(Op::ReadMemory(number));
        Ok(())
    }

    /// `$dumpvars(levels, scopes or variables ...)`
    fn dump_variables(&mut self, scope: usize, arguments: &[Node<'t>]) -> Outcome {
        let count = super::emit::position(self.out.program.items.len());
        let mut selected = Vec::new();
        if let Some((levels, rest)) = arguments.split_first() {
            let levels = self.whole(scope, *levels)?;
            let levels = usize::try_from(levels).ok().filter(|levels| *levels > 0);
            if rest.is_empty() {
                let tops = (0..self.scopes.len()).filter(|own| self.scopes[*own].parent.is_none());
                for top in tops.collect::<Vec<_>>() {
                    self.items_below(top, levels, &mut selected);
                }
            }
            for node in rest {
                let node = plain(*node);
                if node.kind() != Kind::Name {
                    let message = "expected the name of an instance, a block or a variable";
                    return Err(self.error(node.place(), "type-mismatch", message));
                }
                if let Some(inner) = self.quietly(|own| own.scope_of(scope, node)) {
                    self.items_below(inner, levels, &mut selected);
                    continue;
                }
                let own = self.select(scope, node);
                let (thing, scope) = {
                    let thing = own?.thing;
                    (thing, self.owner(thing))
                };
                let name = match thing {
                    Thing::Net(net) => self.nets[net].name,
                    Thing::Variable(variable) => self.variables[variable].name,
                };
                let items = self.out.program.items.iter().zip(0..);
                let found = items.filter(|(item, _)| {
                    item.scope as usize == scope
                        && (item.name == name || item.name.starts_with(&format!("{name}[")))
                });
                selected.extend(found.map(|(_, number)| number));
            }
        } else {
            selected.extend(0..count);
        }
        selected.sort_unstable();
        selected.dedup();
        self.out.program.selections.push(selected);
        let number = super::emit::position(self.out.program.selections.len() - 1);
        self.op(Op::DumpVariables(number));
        Ok(())
    }

    fn owner(&self, thing: Thing) -> usize {
        match thing {
            Thing::Net(net) => self.nets[net].scope,
            Thing::Variable(variable) => self.variables[variable].scope,
        }
    }

    /// The items of a scope and those below it, down to a number of levels.
    fn items_below(&self, scope: usize, levels: Option<usize>, selected: &mut Vec<u32>) {
        let mut depth: Vec<Option<usize>> = vec![None; self.scopes.len()];
        depth[scope] = Some(1);
        // A scope always follows the one around it.
        for number in scope + 1..self.scopes.len() {
            depth[number] =
                self.scopes[number].parent.and_then(|parent| depth[parent]).map(|above| above + 1);
        }
        let wanted = |own: usize| {
            depth[own].is_some_and(|depth| levels.is_none_or(|levels| depth <= levels))
        };
        let items = self.out.program.items.iter().zip(0..);
        selected.extend(
            items.filter(|(item, _)| wanted(item.scope as usize)).map(|(_, number)| number),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spells_times() {
        assert_eq!([spelled(-9), spelled(-11), spelled(2)], ["1ns", "10ps", "100s"]);
        assert_eq!([spelled(-15), spelled(-1), spelled(0)], ["1fs", "100ms", "1s"]);
    }

    #[test]
    fn knows_the_writers() {
        assert_eq!(writer("$displayh"), Some((ShowKind::Now, true, Radix::Hexadecimal)));
        assert_eq!(writer("$monitoron"), None);
        assert!(is_task("$monitoron") && !is_task("$displayz") && !is_task("$random"));
    }
}
