//! A program with what the engine looks up often.

use std::collections::HashMap;

use rustscape_ir::{Diagnostic, Origin};

use crate::program::{Address, Item, Program, SignalKind, Source};
use crate::strength::{NetKind, Strength};

/// What depends on a signal.
#[derive(Debug, Clone, Default)]
pub(super) struct Fan {
    pub drivers: Vec<u32>,
    pub bindings: Vec<u32>,
    pub items: Vec<u32>,
}

/// Bits of a net that a driver drives.
#[derive(Debug, Clone, Copy)]
pub(super) struct Link {
    pub driver: u32,
    /// The lowest bit in the value of the driver, and in the net.
    pub from: u32,
    pub to: u32,
    pub width: u32,
}

#[derive(Debug)]
pub(super) struct Compiled {
    pub program: Program,
    /// For each signal.
    pub fans: Vec<Fan>,
    pub links: Vec<Vec<Link>>,
    /// Whether all drivers of a net are alike, so that strengths do not matter.
    pub plain: Vec<bool>,
    pub by_path: HashMap<String, u32>,
}

impl Compiled {
    pub fn new(program: Program) -> Self {
        let mut fans = vec![Fan::default(); program.signals.len()];
        let mut links: Vec<Vec<Link>> = vec![Vec::new(); program.signals.len()];
        let add = |list: &mut Vec<u32>, number: u32| {
            if list.last() != Some(&number) {
                list.push(number);
            }
        };
        for (number, driver) in (0..).zip(&program.drivers) {
            for input in &driver.inputs {
                add(&mut fans[*input as usize].drivers, number);
            }
            let mut from = 0;
            for part in driver.targets.iter().rev() {
                let link = Link { driver: number, from, to: part.offset, width: part.width };
                links[part.signal as usize].push(link);
                from += part.width;
            }
        }
        for (number, binding) in (0..).zip(&program.bindings) {
            for input in &binding.inputs {
                add(&mut fans[*input as usize].bindings, number);
            }
        }
        for (number, item) in (0..).zip(&program.items) {
            for part in &item.parts {
                add(&mut fans[part.signal as usize].items, number);
            }
        }
        let plain = program.signals.iter().zip(&links).map(|(signal, links)| {
            let SignalKind::Net { kinds, .. } = &signal.kind else { return false };
            kinds.iter().all(|(_, _, kind)| matches!(kind, NetKind::Wire | NetKind::Single))
                && links.iter().all(|link| {
                    let driver = &program.drivers[link.driver as usize];
                    driver.strength == (Strength::Strong, Strength::Strong)
                        && !matches!(driver.source, Source::Switch { .. })
                })
        });
        let plain = plain.collect();
        let mut result = Self { program, fans, links, plain, by_path: HashMap::new() };
        let paths = result.program.items.iter().map(|item| result.path(item));
        result.by_path = paths.zip(0..).collect();
        result
    }

    pub fn path(&self, item: &Item) -> String {
        let mut names = vec![item.name.as_str()];
        let mut scope = Some(item.scope);
        while let Some(inner) = scope.and_then(|scope| self.program.scopes.get(scope as usize)) {
            names.push(&inner.name);
            scope = inner.parent;
        }
        names.reverse();
        names.join(".")
    }

    /// Adds the place of an operation to a message.
    pub fn at(&self, message: Diagnostic, address: Address) -> Diagnostic {
        let origins = &self.program.origins;
        let after = origins.partition_point(|(first, _)| *first <= address);
        match after.checked_sub(1).map(|index| &origins[index].1) {
            Some(origin @ Origin::Source { .. }) => message.at(origin, "here"),
            _ => message,
        }
    }
}
