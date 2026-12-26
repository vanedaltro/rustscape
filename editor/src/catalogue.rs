//! All components that there are to build with.
//!
//! The engine describes them in pages. To find the units it compiles each one,
//! which takes seconds for all of them, so a page is asked for only when
//! nothing else is.

use std::collections::BTreeMap;
use std::rc::Rc;

use gpui::{Context, Entity, SharedString, Task};

use crate::engine::{Entry, Helper, Page, Question, read_answer};

/// How many components a question asks for. What somebody does in the window
/// waits for the answer. But the engine reads the whole library again for each
/// question, so that pages of one component would take five times as long.
const COUNT: usize = 10;

/// What the engine has described up to now.
pub struct Catalogue {
    entries: BTreeMap<String, Rc<Entry>>,
    total: Option<usize>,
    trouble: Option<SharedString>,
    _loading: Task<()>,
}

/// Where the pages begin, after the first question said how many components
/// there are. The names have the order of the alphabet, and the general library
/// is behind the first packages, so the first half comes last.
fn begins(total: usize) -> impl Iterator<Item = usize> {
    let middle = total / COUNT / 2 * COUNT;
    (middle..total).step_by(COUNT).chain((0..middle).step_by(COUNT))
}

async fn page(
    helper: &Entity<Helper>,
    from: usize,
    count: usize,
    cx: &mut gpui::AsyncApp,
) -> Result<Page, String> {
    let wanted = helper.update(cx, |own, cx| own.ask(Question::Catalogue { from, count }, cx));
    match wanted.await {
        Ok(answer) => read_answer(&answer),
        Err(_) => Err("The engine did not say which parts there are".to_owned()),
    }
}

impl Catalogue {
    /// Begins to ask for all components.
    pub fn new(helper: Entity<Helper>, cx: &mut Context<Self>) -> Self {
        let loading = cx.spawn(async move |own, cx| {
            let mut total = page(&helper, 0, 0, cx).await.map(|own| own.total);
            // An engine that has ended starts again with the next question.
            if total.is_err() {
                total = page(&helper, 0, 0, cx).await.map(|own| own.total);
            }
            let total = match total {
                Ok(total) => total,
                Err(trouble) => {
                    let _ = own.update(cx, |own, cx| {
                        own.trouble = Some(trouble.into());
                        cx.notify();
                    });
                    return;
                }
            };
            for from in begins(total) {
                let found = page(&helper, from, COUNT.min(total - from), cx).await;
                let told = own.update(cx, |own, cx| {
                    own.total = Some(total);
                    match found {
                        Ok(found) => own.take(found.components),
                        Err(trouble) => own.trouble = Some(trouble.into()),
                    }
                    cx.notify();
                });
                if told.is_err() {
                    return;
                }
            }
        });
        Self { entries: BTreeMap::new(), total: None, trouble: None, _loading: loading }
    }

    fn take(&mut self, new: Vec<Entry>) {
        self.entries.extend(new.into_iter().map(|own| (own.name.clone(), Rc::new(own))));
    }

    /// What is known about a component, by its full name.
    pub fn get(&self, name: &str) -> Option<&Rc<Entry>> {
        self.entries.get(name)
    }

    /// All that are known, in the order of their names.
    pub fn entries(&self) -> impl Iterator<Item = &Rc<Entry>> {
        self.entries.values()
    }

    /// Whether all of them are here.
    pub fn is_whole(&self) -> bool {
        self.total == Some(self.entries.len())
    }

    /// How far it is, or why something is missing.
    pub fn state(&self) -> Option<SharedString> {
        if self.is_whole() {
            return None;
        }
        self.trouble.clone().or_else(|| {
            Some(match self.total {
                None => "Loading the library".into(),
                Some(total) => format!("{} of {total} parts are loaded", self.entries.len()).into(),
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_component_is_asked_for_once() {
        for total in [0, 1, COUNT, 7 * COUNT + 3, 511] {
            let mut all: Vec<usize> =
                begins(total).flat_map(|own| own..total.min(own + COUNT)).collect();
            all.sort_unstable();
            assert_eq!(all, (0..total).collect::<Vec<_>>());
        }
    }
}
