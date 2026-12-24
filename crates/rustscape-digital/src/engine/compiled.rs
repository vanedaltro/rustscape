//! A program with what the engine looks up often.

use std::collections::HashMap;

use rustscape_ir::{Diagnostic, Origin};

use crate::program::{Address, Item, Program, SignalKind, Source};
use crate::strength::{NetKind, Strength};

/// What depends on a signal.
#[derive(Debug, Clone, Default)]
pub(super) struct Fan {
    /// Drivers, each with the first and the last bit that it reads.
    pub drivers: Vec<(u32, u32, u32)>,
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
    /// Whether a driver gives its bits of one net their value without any
    /// other driver, a delay or a charge.
    pub alone: Vec<bool>,
    pub by_path: HashMap<String, u32>,
}

/// Finds the drivers of which no bit has another driver.
fn alone(program: &Program, links: &[Vec<Link>], plain: &[bool]) -> Vec<bool> {
    let single = |driver: &crate::program::Driver| driver.targets.len() == 1;
    let mut result: Vec<bool> = program.drivers.iter().map(single).collect();
    for ((signal, links), plain) in program.signals.iter().zip(links).zip(plain) {
        let simple = matches!(&signal.kind,
            SignalKind::Net { delay, decay: None, .. } if delay.is_zero());
        let mut sorted: Vec<&Link> = links.iter().collect();
        sorted.sort_by_key(|link| link.to);
        // The driver that reaches farthest so far, and the bit behind it.
        let mut before: Option<(u32, u32)> = None;
        for link in sorted {
            let end = link.to + link.width;
            if !(simple && *plain) {
                result[link.driver as usize] = false;
            }
            if let Some((other, reached)) = before
                && link.to < reached
            {
                result[link.driver as usize] = false;
                result[other as usize] = false;
            }
            if before.is_none_or(|(_, reached)| end > reached) {
                before = Some((link.driver, end));
            }
        }
    }
    result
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
                if input.width == 0 {
                    continue;
                }
                let (first, last) = (input.offset, input.offset.saturating_add(input.width - 1));
                let drivers = &mut fans[input.signal as usize].drivers;
                match drivers.last_mut() {
                    Some(own) if own.0 == number => {
                        *own = (number, own.1.min(first), own.2.max(last));
                    }
                    _ => drivers.push((number, first, last)),
                }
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
        let plain: Vec<bool> = plain.collect();
        let alone = alone(&program, &links, &plain);
        let mut result = Self { program, fans, links, plain, alone, by_path: HashMap::new() };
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
