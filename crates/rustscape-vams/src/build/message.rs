//! Tasks that write something or stop the simulation.

use std::sync::Arc;

use rustscape_ir::{Expr, Fill, Format, Level, Message, Notation, Part, Stop};

use super::Lowering;
use super::event::Assigned;
use super::expression::text_steps;
use super::finish::NO_LIMIT;
use super::frame::Frame;
use super::number::{Num, Truth};
use crate::model::{Argument, ExpressionId, ExpressionKind, SystemTask as T, Type, Value};
use crate::report::Outcome;
use crate::syntax::Place;

/// Characters of one message that come from the program.
const LONGEST: usize = 1 << 20;

/// How a chosen text is padded, as a text.
fn padded(format: Format) -> String {
    format!("{}{}", if format.fill == Fill::After { '-' } else { '+' }, format.width)
}

/// The opposite of [`padded`].
pub(super) fn padding(text: &str) -> Format {
    let fill = if text.starts_with('-') { Fill::After } else { Fill::Before };
    let width = text.get(1..).and_then(|digits| digits.parse().ok()).unwrap_or(0);
    Format { fill, width, ..Format::default() }
}

/// What a format makes of its value.
#[derive(Clone, Copy, PartialEq)]
enum Style {
    Number(Format),
    Text(Format),
}

/// A part of a format.
enum Piece {
    Text(String),
    Value(Style),
    /// `%m` and `%l`.
    Path,
    Module,
    Wrong(String),
}

/// Takes a format apart.
fn pieces(text: &str) -> Vec<Piece> {
    let mut result = Vec::new();
    let mut plain = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('%') {
        plain += &rest[..start];
        rest = &rest[start + 1..];
        let before = rest;
        let mut format = Format::default();
        while let Some(c) = rest.chars().next().filter(|c| "-+ 0".contains(*c)) {
            match c {
                '-' => format.fill = Fill::After,
                '+' => format.sign = true,
                '0' if format.fill == Fill::Before => format.fill = Fill::Zeros,
                _ => {}
            }
            rest = &rest[1..];
        }
        let digits = |rest: &mut &str| {
            let end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
            let number = rest[..end].parse::<usize>();
            *rest = &rest[end..];
            number.ok()
        };
        format.width = digits(&mut rest).unwrap_or(0);
        if let Some(after) = rest.strip_prefix('.') {
            rest = after;
            format.precision = Some(digits(&mut rest).unwrap_or(0));
        }
        let Some(letter) = rest.chars().next() else {
            result.push(Piece::Wrong(format!("%{before}")));
            break;
        };
        rest = &rest[letter.len_utf8()..];
        format.capitals = matches!(letter, 'E' | 'G');
        let number = |notation| Piece::Value(Style::Number(Format { notation, ..format }));
        let piece = match letter {
            '%' => {
                plain.push('%');
                continue;
            }
            'd' | 'D' => number(Notation::Whole),
            'h' | 'H' | 'x' | 'X' => number(Notation::Hexadecimal),
            'o' | 'O' => number(Notation::Octal),
            'b' | 'B' => number(Notation::Binary),
            'c' | 'C' => number(Notation::Character),
            'e' | 'E' => number(Notation::Exponent),
            'f' | 'F' => number(Notation::Fixed),
            'g' | 'G' => number(Notation::General),
            'r' | 'R' => number(Notation::Scaled),
            's' | 'S' => Piece::Value(Style::Text(format)),
            'm' | 'M' => Piece::Path,
            'l' | 'L' => Piece::Module,
            _ => Piece::Wrong(format!("%{}", &before[..before.len() - rest.len()])),
        };
        if !plain.is_empty() {
            result.push(Piece::Text(std::mem::take(&mut plain)));
        }
        result.push(piece);
    }
    plain += rest;
    if !plain.is_empty() {
        result.push(Piece::Text(plain));
    }
    result
}

impl<'a> Lowering<'a> {
    /// A task of the simulator.
    pub(super) fn task(
        &mut self,
        frame: &mut Frame<'a>,
        task: T,
        arguments: &'a [Argument],
        place: Place,
    ) -> Outcome {
        self.locate(place);
        let output = |line: bool| (Level::Output, line);
        let (level, line) = match task {
            T::Display | T::Strobe | T::Monitor | T::Debug => output(true),
            T::Write => output(false),
            T::Error => (Level::Error, false),
            T::Warning => (Level::Warning, false),
            T::Info => (Level::Info, false),
            T::Fatal => {
                // The first argument says how much is written about the end.
                let rest = arguments.get(1..).unwrap_or_default();
                let mut parts = self.parts(frame, rest, place)?;
                if parts.is_empty() {
                    parts.push(Part::Text("$fatal".to_owned()));
                }
                self.write(Level::Fatal, parts, (false, None), place);
                return Ok(());
            }
            T::Finish | T::Stop => return self.end(frame, task, arguments, place),
            T::Swrite | T::Sformat => return self.format_text(frame, arguments, place),
            T::BoundStep => return self.bound(frame, arguments, place),
            T::Discontinuity => return self.jump(frame, arguments, place),
            T::Fdisplay
            | T::Fstrobe
            | T::Fwrite
            | T::Fmonitor
            | T::Fdebug
            | T::Fclose
            | T::Fflush => {
                let help = "models cannot use files; write with `$strobe` instead";
                return Err(self.unsupported(place, "files are not supported", help));
            }
        };
        if task == T::Monitor && self.own.reaction.is_some() {
            let message = "`$monitor` in an event is not supported";
            let help = "it writes at all solutions: put it outside the event, or use `$strobe`";
            return Err(self.unsupported(place, message, help));
        }
        let mut parts = self.parts(frame, arguments, place)?;
        if line {
            parts.push(Part::Text("\n".to_owned()));
        }
        self.write(level, parts, (task == T::Monitor, None), place);
        Ok(())
    }

    fn write(
        &mut self,
        level: Level,
        parts: Vec<Part<Expr>>,
        (changes_only, stop): (bool, Option<Stop>),
        place: Place,
    ) {
        let here = self.here();
        let when = self.condition_expr(here);
        let origin = self.origin(place);
        self.say(Message { when, level, parts, changes_only, stop, origin });
    }

    fn end(
        &mut self,
        frame: &mut Frame<'a>,
        task: T,
        arguments: &'a [Argument],
        place: Place,
    ) -> Outcome {
        let level = self.optional(frame, arguments, 0)?.unwrap_or(Num::Known(1.0));
        let (name, stop) =
            if task == T::Finish { ("$finish", Stop::Finish) } else { ("$stop", Stop::Pause) };
        let (level, parts) = if level.known() == Some(0.0) {
            (Level::Output, Vec::new())
        } else {
            let parts = [Part::Text(format!("{name} in `")), self.path_part()];
            (Level::Info, parts.into_iter().chain([Part::Text("`".to_owned())]).collect())
        };
        self.write(level, parts, (false, Some(stop)), place);
        Ok(())
    }

    /// The path of the instance in the whole model.
    fn path_part(&self) -> Part<Expr> {
        let inside = self.own.prefix.strip_suffix('.').unwrap_or_default().to_owned();
        Part::Path { whole: self.whole.clone(), inside }
    }

    // --- Formats

    /// What a list of formats and values says.
    fn parts(
        &mut self,
        frame: &mut Frame<'a>,
        arguments: &'a [Argument],
        place: Place,
    ) -> Outcome<Vec<Part<Expr>>> {
        let mut result = Vec::new();
        let mut left = arguments.iter();
        let mut size = 0;
        while let Some(argument) = left.next() {
            let id = match argument {
                Argument::Value(id) => *id,
                Argument::Missing => {
                    result.push(Part::Text(" ".to_owned()));
                    continue;
                }
                _ => {
                    let help = "write its elements one by one";
                    return Err(self.unsupported(place, "a whole array cannot be written", help));
                }
            };
            let expression = &frame.body[id];
            let ExpressionKind::Literal(Value::String(text)) = &expression.kind else {
                let style = match expression.ty {
                    Type::Integer => {
                        Style::Number(Format { notation: Notation::Whole, ..Format::default() })
                    }
                    Type::Real => Style::Number(Format::default()),
                    Type::String => Style::Text(Format::default()),
                };
                let part = self.part(frame, id, style, place)?;
                result.push(part);
                continue;
            };
            size += text.len();
            if size > LONGEST {
                return Err(self.error(place, "too-large", "the message is too long"));
            }
            for piece in pieces(text) {
                let part = match piece {
                    Piece::Text(text) => Part::Text(text),
                    Piece::Path => self.path_part(),
                    Piece::Module => Part::Text(format!("work.{}", self.module().name)),
                    Piece::Wrong(text) => {
                        let message = format!("`{text}` is no format");
                        let help = "the formats are %b, %c, %d, %e, %f, %g, %h, %l, %m, %o, %r, \
                            %s and %%";
                        return Err(self.error_help(place, "invalid-format", message, help));
                    }
                    Piece::Value(style) => {
                        let Some(Argument::Value(id)) = left.next() else {
                            let message = "there are more formats than values";
                            return Err(self.error(place, "argument-count", message));
                        };
                        self.part(frame, *id, style, place)?
                    }
                };
                result.push(part);
            }
        }
        for part in &result {
            if let Part::Text(text) = part {
                self.spend(text_steps(text.len()), place)?;
            }
        }
        Ok(result)
    }

    fn part(
        &mut self,
        frame: &mut Frame<'a>,
        id: ExpressionId,
        style: Style,
        place: Place,
    ) -> Outcome<Part<Expr>> {
        let is_text = frame.body[id].ty == Type::String;
        let value = self.value(frame, id)?;
        match (style, is_text) {
            (Style::Number(format), false) => Ok(match value {
                Num::Known(value) => Part::Text(format.write(value)),
                other => Part::Number(self.plain(other), format),
            }),
            (Style::Text(format), true) => Ok(match self.text(value) {
                Some(text) => Part::Text(format.pad(text)),
                // The texts are filled in at the end.
                None => Part::Choice(self.plain(value), vec![padded(format)]),
            }),
            (Style::Text(format), false) => {
                let Some(number) = value.known() else {
                    return Err(self.not_known(place, "a number that is written as a text"));
                };
                let format = Format { notation: Notation::General, ..format };
                Ok(Part::Text(format.write(number)))
            }
            (Style::Number(_), true) => {
                let message = "a text needs the format %s";
                Err(self.error(place, "type-mismatch", message))
            }
        }
    }

    /// `$swrite` and `$sformat`
    fn format_text(
        &mut self,
        frame: &mut Frame<'a>,
        arguments: &'a [Argument],
        place: Place,
    ) -> Outcome {
        let Some((Argument::Target(target), rest)) = arguments.split_first() else {
            return Ok(());
        };
        let mut text = String::new();
        for part in self.parts(frame, rest, place)? {
            let Part::Text(part) = part else {
                return Err(self.not_known(place, "a number that is written into a text"));
            };
            text += &part;
        }
        let code = Num::Known(self.texts.code(&text));
        self.assign(frame, target, code, place)
    }

    // --- Steps

    /// `$bound_step`
    fn bound(&mut self, frame: &mut Frame<'a>, arguments: &'a [Argument], place: Place) -> Outcome {
        use rustscape_ir::BinaryOp;
        let Some(longest) = self.optional(frame, arguments, 0)? else { return Ok(()) };
        if longest.known().is_some_and(|longest| longest <= 0.0) {
            let message = "the longest step must be positive";
            return Err(self.error(place, "invalid-value", message));
        }
        if self.own.reaction.is_none() {
            let slot = frame.env.len() - 1;
            if slot < frame.body.variables.len() {
                return Ok(());
            }
            let old = frame.env[slot][0];
            let new = match self.read(old) {
                Num::Known(NO_LIMIT) => longest,
                old => self.binary(BinaryOp::Minimum, old, longest),
            };
            frame.env[slot] = std::rc::Rc::new(vec![new]);
            return Ok(());
        }
        // The next step begins after the solution at the event. The count is
        // one then, and zero after that step.
        let bound = self.hidden("bound", NO_LIMIT, place);
        let count = self.hidden("steps", 0.0, place);
        let [bound_id, count_id] = [&bound, &count].map(|v| Num::Id(self.kept(v)));
        let here = self.here();
        let new = self.choose(here, longest, bound_id);
        let two = self.choose(here, Num::Known(2.0), count_id);
        if let Some(reaction) = &mut self.own.reaction {
            reaction.updates.push((Assigned::Hidden(bound), new));
            reaction.updates.push((Assigned::Hidden(count.clone()), two));
        }
        let less = self.subtract(count_id, Num::Known(1.0));
        let less = self.binary(BinaryOp::Maximum, less, Num::Known(0.0));
        self.own.updates.push((Assigned::Hidden(count), less));
        let active = self.compare(BinaryOp::Greater, count_id, Num::Known(0.5));
        let active = self.choose(active, bound_id, Num::Known(NO_LIMIT));
        self.own.bounds.push(active);
        Ok(())
    }

    /// One of two values, without a look at what is assumed.
    pub(super) fn choose(&mut self, when: Truth, yes: Num, no: Num) -> Num {
        match when {
            Truth::Known(when) => {
                if when {
                    yes
                } else {
                    no
                }
            }
            Truth::Id(when) => {
                let (yes, no) = (self.id(yes), self.id(no));
                Num::Id(self.c.graph_mut().select(when, yes, no))
            }
        }
    }

    /// `$discontinuity`
    fn jump(&mut self, frame: &mut Frame<'a>, arguments: &'a [Argument], place: Place) -> Outcome {
        let degree = self.optional(frame, arguments, 0)?.unwrap_or(Num::Known(0.0));
        if degree.known().is_some_and(|degree| degree < 0.0) {
            // This belongs to `$limit`, which needs no hint.
            return Ok(());
        }
        let here = self.here();
        let trigger = match (&self.own.reaction, here) {
            (Some(reaction), _) => {
                let trigger = reaction.trigger.clone();
                match here {
                    Truth::Known(_) => trigger,
                    here @ Truth::Id(_) => {
                        let condition = self.condition_expr(here);
                        rustscape_ir::Trigger::While(Box::new(trigger), condition)
                    }
                }
            }
            // Something that is always announced says nothing.
            (None, Truth::Known(_)) => return Ok(()),
            (None, here) => rustscape_ir::Trigger::BecomesTrue(self.condition_expr(here)),
        };
        let made = self.c.discontinuity(&trigger);
        self.built(place, made)
    }

    /// A text of the program.
    pub(super) fn known_text(
        &mut self,
        value: Option<Num>,
        what: &str,
        place: Place,
    ) -> Outcome<Arc<str>> {
        match value.and_then(|value| self.text(value)) {
            Some(text) => Ok(text.into()),
            None => Err(self.not_known(place, what)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_formats_apart() {
        let list = pieces("a%%b %-8.3e|%05d%m%q");
        let [
            Piece::Text(a),
            Piece::Value(e),
            Piece::Text(bar),
            Piece::Value(d),
            Piece::Path,
            wrong,
        ] = &list[..]
        else {
            panic!("{} parts", list.len());
        };
        assert_eq!((a.as_str(), bar.as_str()), ("a%b ", "|"));
        let Style::Number(e) = e else { panic!() };
        assert_eq!((e.fill, e.width, e.precision), (Fill::After, 8, Some(3)));
        let Style::Number(d) = d else { panic!() };
        assert_eq!((d.fill, d.width, d.notation), (Fill::Zeros, 5, Notation::Whole));
        assert!(matches!(wrong, Piece::Wrong(text) if text == "%q"));
    }

    #[test]
    fn padding_survives_as_a_text() {
        for (fill, width) in [(Fill::Before, 0), (Fill::After, 12)] {
            let format = Format { fill, width, ..Format::default() };
            let again = padding(&padded(format));
            assert_eq!((again.fill, again.width), (fill, width));
        }
    }
}
