//! Finds components that are the only way between two parts of a model.
//!
//! Such a component is a place where the model can be split, if a coupler can stand
//! for it. Parts that are connected some other way too cannot have steps of their own.

use std::collections::{HashMap, VecDeque};

use crate::divide::{Groups, pinned, relations, variables};
use crate::graph::VariableId;
use crate::model::Model;

/// Parts of a model and the components between them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parts {
    /// How many variables each part has.
    pub sizes: Vec<usize>,
    /// Components that are the only way between two parts, and the numbers of these.
    pub links: Vec<(String, [usize; 2])>,
    /// Components whose ends are also connected in another way.
    pub looped: Vec<String>,
}

impl Parts {
    /// The sizes of the pieces if the model is split at some of the links.
    ///
    /// # Panics
    ///
    /// Panics if there is not one entry for each link.
    #[must_use]
    pub fn pieces(&self, split: &[bool]) -> Vec<usize> {
        let mut groups = self.joined(split);
        let mut sizes = vec![0; self.sizes.len()];
        for (part, size) in self.sizes.iter().enumerate() {
            sizes[groups.of(part)] += size;
        }
        sizes.retain(|size| *size > 0);
        sizes
    }

    /// The sizes of the pieces that some parts belong to.
    ///
    /// # Panics
    ///
    /// Panics if there is not one entry for each link, or if a part does not exist.
    #[must_use]
    pub fn pieces_at(&self, split: &[bool], parts: [usize; 2]) -> [usize; 2] {
        let mut groups = self.joined(split);
        let mut sizes = vec![0; self.sizes.len()];
        for (part, size) in self.sizes.iter().enumerate() {
            sizes[groups.of(part)] += size;
        }
        parts.map(|part| sizes[groups.of(part)])
    }

    fn joined(&self, split: &[bool]) -> Groups {
        assert_eq!(split.len(), self.links.len(), "one entry for each link");
        let mut groups = Groups::new(self.sizes.len());
        for ((_, ends), split) in self.links.iter().zip(split) {
            if !split {
                groups.join(ends);
            }
        }
        groups
    }
}

impl Model {
    /// Finds which of some components are the only way between the parts of the model at
    /// their two ends. The variables of the components themselves belong to no part.
    /// Components with an end at a reference are left out: they lie at the side of a
    /// network, not between two parts of it.
    #[must_use]
    pub fn parts_between(&self, components: &[&str]) -> Parts {
        let numbers: HashMap<&str, usize> =
            components.iter().enumerate().map(|(k, name)| (*name, k)).collect();
        let owned: Vec<bool> = self
            .variables
            .iter()
            .map(|own| own.name.rsplit_once('.').is_some_and(|(at, _)| numbers.contains_key(at)))
            .collect();
        let pinned = pinned(self);
        let free = |list: Vec<usize>| -> Vec<usize> {
            list.into_iter().filter(|k| !owned[*k] && !pinned[*k]).collect()
        };
        let mut groups = Groups::new(self.variables.len());
        let mut ends: Vec<Vec<usize>> = vec![Vec::new(); components.len()];
        for own in self.equations.iter().chain(&self.initial_equations) {
            let list = free(variables(&self.graph, &[own.residual]));
            match numbers.get(own.owner.as_str()) {
                Some(number) => ends[*number].extend(list),
                None => groups.join(&list),
            }
        }
        for (roots, more) in relations(self) {
            let mut all = variables(&self.graph, &roots);
            all.extend(more.into_iter().map(VariableId::index));
            groups.join(&free(all));
        }
        let mut parts = HashMap::new();
        let mut sizes: Vec<usize> = Vec::new();
        for k in (0..self.variables.len()).filter(|k| !owned[*k] && !pinned[*k]) {
            let part = *parts.entry(groups.of(k)).or_insert(sizes.len());
            if part == sizes.len() {
                sizes.push(0);
            }
            sizes[part] += 1;
        }
        let mut links = Vec::new();
        let mut looped = Vec::new();
        for (name, ends) in components.iter().zip(ends) {
            let mut ends: Vec<usize> = ends.into_iter().map(|k| groups.of(k)).collect();
            // Both ends at one part show as a single one, like an end at a reference.
            let several = ends.len() > 1;
            ends.sort_unstable();
            ends.dedup();
            match ends[..] {
                [a, b] => links.push(((*name).to_owned(), [parts[&a], parts[&b]])),
                [_] if several => looped.push((*name).to_owned()),
                _ => {}
            }
        }
        contracted(&sizes, links, looped)
    }
}

/// Joins the parts of each ring.
fn contracted(sizes: &[usize], links: Vec<(String, [usize; 2])>, mut looped: Vec<String>) -> Parts {
    let only = bridges(sizes.len(), &links);
    let mut groups = Groups::new(sizes.len());
    let mut left = Vec::new();
    for ((name, ends), only) in links.into_iter().zip(only) {
        if only {
            left.push((name, ends));
        } else {
            groups.join(&ends);
            looped.push(name);
        }
    }
    let mut numbers = vec![None; sizes.len()];
    let mut joined: Vec<usize> = Vec::new();
    let mut place = |part: usize| {
        let number = *numbers[groups.of(part)].get_or_insert(joined.len());
        if number == joined.len() {
            joined.push(0);
        }
        joined[number] += sizes[part];
        number
    };
    let places: Vec<usize> = (0..sizes.len()).map(&mut place).collect();
    let links = left.into_iter().map(|(name, ends)| (name, ends.map(|part| places[part])));
    Parts { links: links.collect(), sizes: joined, looped }
}

/// Which links of a network are the only way between their ends.
fn bridges(count: usize, links: &[(String, [usize; 2])]) -> Vec<bool> {
    let mut neighbours = vec![Vec::new(); count];
    for (k, (_, [a, b])) in links.iter().enumerate() {
        neighbours[*a].push((k, *b));
        neighbours[*b].push((k, *a));
    }
    // A tree through all parts, each with the link to its parent and its depth.
    let mut parents: Vec<Option<(usize, usize)>> = vec![None; count];
    let mut depths: Vec<Option<usize>> = vec![None; count];
    let mut tree = vec![false; links.len()];
    for root in 0..count {
        if depths[root].is_some() {
            continue;
        }
        depths[root] = Some(0);
        let mut queue = VecDeque::from([(root, 0)]);
        while let Some((part, depth)) = queue.pop_front() {
            for (link, other) in &neighbours[part] {
                if depths[*other].is_none() {
                    depths[*other] = Some(depth + 1);
                    parents[*other] = Some((*link, part));
                    tree[*link] = true;
                    queue.push_back((*other, depth + 1));
                }
            }
        }
    }
    // Every other link closes a ring with the tree. Links of a ring are left out at
    // most once, since `above` jumps over those that already are.
    let mut only = tree.clone();
    let mut above: Vec<usize> = (0..count).collect();
    let top = |above: &mut Vec<usize>, mut part: usize| {
        while above[part] != part {
            above[part] = above[above[part]];
            part = above[part];
        }
        part
    };
    for ((_, [a, b]), _) in links.iter().zip(&tree).filter(|(_, tree)| !**tree) {
        let (mut a, mut b) = (top(&mut above, *a), top(&mut above, *b));
        while a != b {
            if depths[a] < depths[b] {
                (a, b) = (b, a);
            }
            let Some((link, parent)) = parents[a] else { break };
            only[link] = false;
            above[a] = parent;
            a = top(&mut above, parent);
        }
    }
    only
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rings_have_no_single_way_through_them() {
        // A ring of 0, 1 and 2, a double way from 2 to 3, and a tail 3, 4, 5.
        let ends = [[0, 1], [1, 2], [2, 0], [2, 3], [3, 2], [3, 4], [5, 4], [0, 6]];
        let links: Vec<_> = ends.iter().map(|ends| (String::new(), *ends)).collect();
        let parts = contracted(&[1, 2, 3, 4, 5, 6, 7], links, Vec::new());
        assert_eq!(parts.links.len(), 3);
        assert_eq!(parts.looped.len(), 5);
        assert_eq!(parts.sizes, [10, 5, 6, 7]);
        assert_eq!(parts.pieces(&[true, false, false]), [17, 11]);
        assert_eq!(parts.pieces(&[false; 3]), [28]);
    }
}
