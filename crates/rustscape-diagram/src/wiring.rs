//! Changes of the connections of a text.

use rustscape_ir::Diagnostic;
use rustscape_lang::syntax::Span;

use crate::change::Refusals;
use crate::edit::{Edit, Lines};
use crate::picture::Carrier;
use crate::sheet::Sheet;

/// What becomes of one argument of a `connect`.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Fate {
    Stays,
    Goes,
    /// Another end takes its place.
    Becomes(String),
}

/// A `connect` while it is changed.
struct Statement {
    fates: Vec<Fate>,
}

/// All connections of a text while they are changed.
pub struct Wiring<'s> {
    sheet: &'s Sheet,
    statements: Vec<Statement>,
}

impl<'s> Wiring<'s> {
    pub fn new(sheet: &'s Sheet) -> Self {
        let fates = |ends: usize| Statement { fates: vec![Fate::Stays; ends] };
        let statements = sheet.connections.iter().map(|own| fates(own.ends.len())).collect();
        Self { sheet, statements }
    }

    /// The full name of an argument as it is now, if it is a single port.
    fn name(&self, statement: usize, argument: usize) -> Option<&str> {
        match &self.statements[statement].fates[argument] {
            Fate::Stays => self.sheet.connections[statement].ends[argument].name.as_deref(),
            Fate::Goes => None,
            Fate::Becomes(name) => Some(name),
        }
    }

    /// The arguments that are still there.
    fn left(&self, statement: usize) -> impl Iterator<Item = usize> {
        let fates = self.statements[statement].fates.iter().enumerate();
        fates.filter(|(_, fate)| **fate != Fate::Goes).map(|(argument, _)| argument)
    }

    /// Removes a whole connection.
    pub fn drop_all(&mut self, statement: usize) -> Result<(), Diagnostic> {
        if let Some(why) = &self.sheet.connections[statement].locked {
            return Err(self.refusal(statement, why));
        }
        self.statements[statement].fates.fill(Fate::Goes);
        Ok(())
    }

    fn refusal(&self, statement: usize, why: &str) -> Diagnostic {
        self.sheet.refusal(why, self.sheet.connections[statement].span)
    }

    /// Removes a wire: everything that is connected by it.
    pub fn cut(&mut self, wire: usize) -> Result<(), Diagnostic> {
        let own = (0..self.statements.len())
            .filter(|statement| self.sheet.connections[*statement].wires.contains(&wire));
        let own: Vec<usize> = own.collect();
        if own.is_empty() {
            return Err(self.sheet.not_in_text(wire));
        }
        for statement in own {
            if self.sheet.connections[statement].wires.len() > 1 {
                let why = "this connection is a part of several wires";
                return Err(self.refusal(statement, why));
            }
            self.drop_all(statement)?;
        }
        Ok(())
    }

    /// Takes an end off its wire. The other ends stay connected.
    pub fn detach(&mut self, wire: usize, end: &str) -> Result<(), Diagnostic> {
        let diagram = &self.sheet.diagram;
        let mut touched = Vec::new();
        for (statement, own) in self.sheet.connections.iter().enumerate() {
            if !own.wires.contains(&wire) {
                continue;
            }
            for (argument, one) in own.ends.iter().enumerate() {
                let is_it = one.ends.iter().any(|own| diagram.end_name(*own) == end);
                if !is_it {
                    continue;
                }
                if let Some(why) = &own.locked {
                    return Err(self.refusal(statement, why));
                }
                if one.name.as_deref() != Some(end) {
                    let why = format!("this connects more than `{end}`");
                    return Err(self.refusal(statement, &why));
                }
                touched.push((statement, argument));
            }
        }
        if touched.is_empty() {
            // An index that is calculated can mean this port.
            let mut own = self.sheet.connections.iter().enumerate();
            let unclear = own.find(|(_, own)| {
                own.wires.contains(&wire) && own.ends.iter().any(|one| one.ends.is_empty())
            });
            return Err(match unclear {
                Some((statement, own)) => {
                    let calculated = "an index is calculated in this connection";
                    self.refusal(statement, own.locked.as_deref().unwrap_or(calculated))
                }
                None => self.sheet.not_in_text(wire),
            });
        }
        // What was put in place of another end can be this one as well.
        for (statement, own) in self.statements.iter().enumerate() {
            for (argument, fate) in own.fates.iter().enumerate() {
                if matches!(fate, Fate::Becomes(name) if name == end) && end != "*" {
                    touched.push((statement, argument));
                }
            }
        }
        touched.retain(|(statement, argument)| self.name(*statement, *argument) == Some(end));
        touched.sort_unstable();
        touched.dedup();
        if diagram.wires[wire].carrier == Carrier::Signal {
            for (statement, argument) in touched {
                // Without its source, a connection of signals has no meaning.
                let first = self.left(statement).next() == Some(argument);
                self.statements[statement].fates[argument] = Fate::Goes;
                if first || self.left(statement).count() < 2 {
                    self.statements[statement].fates.fill(Fate::Goes);
                }
            }
            return Ok(());
        }
        // One of the others takes its place wherever it held them together.
        let mut bridge: Option<String> = None;
        for (statement, argument) in touched {
            let others = self.left(statement).filter(|other| *other != argument);
            let others: Vec<usize> = others.collect();
            let known =
                others.iter().any(|other| self.name(statement, *other) == bridge.as_deref());
            let fate = match &bridge {
                Some(name) if !known => Fate::Becomes(name.clone()),
                _ => Fate::Goes,
            };
            if bridge.is_none() {
                let named = others.iter().find_map(|other| self.name(statement, *other));
                bridge = named.map(ToOwned::to_owned);
                if bridge.is_none() && !others.is_empty() {
                    let why = "this connects several at once";
                    return Err(self.refusal(statement, why));
                }
            }
            self.statements[statement].fates[argument] = fate;
            if self.left(statement).count() < 2 {
                self.statements[statement].fates.fill(Fate::Goes);
            }
        }
        Ok(())
    }

    /// The connections that are gone, and the edits of those that change.
    pub fn finish(&self, lines: &Lines<'_>, refusals: &mut Refusals) -> (Vec<Span>, Vec<Edit>) {
        let (mut gone, mut edits) = (Vec::new(), Vec::new());
        for (own, new) in self.sheet.connections.iter().zip(&self.statements) {
            if new.fates.iter().all(|fate| *fate == Fate::Goes) {
                gone.push(own.span);
                continue;
            }
            let first = new.fates.iter().position(|fate| *fate != Fate::Goes).unwrap_or(0);
            if first > 0 {
                edits.push(Edit::delete(own.ends[0].span.start, own.ends[first].span.start));
            }
            for (argument, fate) in new.fates.iter().enumerate().skip(first) {
                let span = own.ends[argument].span;
                match fate {
                    Fate::Stays => {}
                    Fate::Goes => {
                        edits.push(Edit::delete(own.ends[argument - 1].span.end, span.end));
                    }
                    Fate::Becomes(name) => edits.push(Edit::replace(span, name)),
                }
            }
            if edits.last().is_some_and(|edit| edit.end > own.span.start)
                && lines.has_comments(own.span, &[])
            {
                let why = "there are comments within this connection";
                refusals.push(self.sheet.refusal(why, own.span));
            }
        }
        (gone, edits)
    }
}
