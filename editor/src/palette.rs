//! The panel with all parts of the library and of the packages.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Bounds, ClickEvent, Context, Entity, EventEmitter, FontWeight, Render,
    Subscription, Window, canvas, div, point, prelude::*, px, uniform_list,
};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::{ActiveTheme as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit_assets::IconName;

use crate::catalogue::Catalogue;
use crate::diagram::{Dragged, Symbol, short, stroke, symbol};
use crate::engine::Entry;

/// The height of each line of the list.
const HIGH: f32 = 34.0;

/// What somebody does with a component.
pub enum Picked {
    /// Reads about it.
    Look(String),
    /// Wants it in the diagram.
    Add(String),
}

/// The folder and the folder in it that a component stands in, in words. Those
/// of the general library have a name without its own.
fn folders(area: &str) -> (String, String) {
    let own = area.strip_prefix("foundation.").unwrap_or(area);
    let (first, rest) = own.split_once('.').unwrap_or((own, ""));
    let words = |own: &str| {
        let text = own.replace('_', " ").replace('.', ", ");
        let mut letters = text.chars();
        letters.next().map_or_default(|own| own.to_uppercase().chain(letters).collect())
    };
    (words(first), words(rest))
}

/// How well a component belongs to a search, where the least is the best.
/// Each word has to be in its name, its folder or its description.
fn rank(search: &str, own: &Entry) -> Option<u8> {
    let search = search.to_lowercase();
    let name = own.name.to_lowercase().replace('_', " ");
    let title = own.title.to_lowercase();
    let last = short(&name).to_owned();
    let rank = |word: &str| {
        let word = word.replace('_', " ");
        let word = word.trim();
        if last == word || title == word {
            Some(0)
        } else if last.starts_with(word) || title.starts_with(word) {
            Some(1)
        } else if last.contains(word) || title.contains(word) {
            Some(2)
        } else if name.contains(word) || own.name.to_lowercase().contains(word) {
            Some(3)
        } else {
            own.description.to_lowercase().contains(word).then_some(4)
        }
    };
    // The whole search can be a name of several words.
    if rank(&search) == Some(0) {
        return Some(0);
    }
    search
        .split_whitespace()
        .map(|word| rank(word).map(|own| own + 1))
        .try_fold(1, |most, own| Some(most.max(own?)))
}

/// A line of the list.
#[derive(Clone, Debug, PartialEq)]
enum Row {
    /// A heading that cannot be closed.
    Title(&'static str),
    Folder {
        name: String,
        count: usize,
        open: bool,
    },
    Below(String),
    Part {
        own: Rc<Entry>,
        about: String,
    },
}

/// The components in each folder of each field.
type Folders = BTreeMap<String, BTreeMap<String, Vec<Rc<Entry>>>>;

/// The lines without a search: folders by field, first those of the general
/// library, with the parts of those that are open.
fn tree(entries: &[Rc<Entry>], open: &BTreeSet<String>) -> Vec<Row> {
    let mut all: [Folders; 2] = Default::default();
    for own in entries {
        let (first, second) = folders(&own.area);
        let is_package = usize::from(!own.name.starts_with("foundation."));
        let folder = all[is_package].entry(first).or_default().entry(second).or_default();
        folder.push(own.clone());
    }
    let mut rows = Vec::new();
    for (folders, title) in all.into_iter().zip(["Library", "Packages"]) {
        if folders.is_empty() {
            continue;
        }
        rows.push(Row::Title(title));
        for (name, inside) in folders {
            let count = inside.values().map(Vec::len).sum();
            let is_open = open.contains(&name);
            rows.push(Row::Folder { name, count, open: is_open });
            if !is_open {
                continue;
            }
            for (below, mut parts) in inside {
                if !below.is_empty() {
                    rows.push(Row::Below(below));
                }
                parts.sort_by(|a, b| a.title.cmp(&b.title));
                let part = |own: Rc<Entry>| {
                    let about = short(&own.name).to_owned();
                    Row::Part { own, about }
                };
                rows.extend(parts.into_iter().map(part));
            }
        }
    }
    rows
}

/// The lines of a search: the best first, each with its folder.
fn found(entries: &[Rc<Entry>], search: &str) -> Vec<Row> {
    let ranked = entries.iter().filter_map(|own| Some((rank(search, own)?, own)));
    let mut all: Vec<_> = ranked.collect();
    all.sort_by_key(|(rank, own)| (*rank, !own.name.starts_with("foundation."), own.title.len()));
    let part = |own: &Rc<Entry>| {
        let (first, second) = folders(&own.area);
        let about =
            if second.is_empty() { first } else { format!("{first}, {}", second.to_lowercase()) };
        Row::Part { own: own.clone(), about }
    };
    all.into_iter().map(|(_, own)| part(own)).collect()
}

/// A list of parts with a field to search in it.
pub struct Palette {
    catalogue: Entity<Catalogue>,
    search: Entity<InputState>,
    open: BTreeSet<String>,
    rows: Rc<Vec<Row>>,
    /// The component that was clicked last.
    picked: Option<String>,
    _heard: [Subscription; 2],
}

impl EventEmitter<Picked> for Palette {}

impl Palette {
    /// The palette with all parts.
    pub fn new(catalogue: Entity<Catalogue>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Find a part"));
        let heard = [
            cx.subscribe(&search, |own, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    own.update(cx);
                }
            }),
            cx.observe(&catalogue, |own, _, cx| own.update(cx)),
        ];
        let open = BTreeSet::new();
        Self { catalogue, search, open, rows: Rc::default(), picked: None, _heard: heard }
    }

    #[cfg(test)]
    pub fn search(&self) -> &Entity<InputState> {
        &self.search
    }

    #[cfg(test)]
    pub fn catalogue(&self) -> &Entity<Catalogue> {
        &self.catalogue
    }

    /// Makes the list again.
    pub fn update(&mut self, cx: &mut Context<Self>) {
        let entries: Vec<_> = self.catalogue.read(cx).entries().cloned().collect();
        let search = self.search.read(cx).value();
        self.rows = Rc::new(if search.trim().is_empty() {
            tree(&entries, &self.open)
        } else {
            found(&entries, search.trim())
        });
        cx.notify();
    }

    fn turn(&mut self, folder: &str, cx: &mut Context<Self>) {
        if !self.open.remove(folder) {
            self.open.insert(folder.to_owned());
        }
        self.update(cx);
    }

    fn row(&self, number: usize, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let soft = theme.muted_foreground;
        let line = h_flex().id(number).w_full().h(px(HIGH)).px_2().gap_2();
        match &self.rows[number] {
            Row::Title(own) => {
                line.items_end().pb_1().text_xs().text_color(soft).child(*own).into_any_element()
            }
            Row::Folder { name, count, open } => {
                let icon = if *open { IconName::ChevronDown } else { IconName::ChevronRight };
                let folder = name.clone();
                line.cursor_pointer()
                    .hover(|own| own.bg(theme.list_hover))
                    .child(Icon::new(icon).xsmall())
                    .child(div().flex_1().font_weight(FontWeight::SEMIBOLD).child(name.clone()))
                    .child(div().text_xs().text_color(soft).child(count.to_string()))
                    .on_click(cx.listener(move |own, _, _, cx| own.turn(&folder, cx)))
                    .into_any_element()
            }
            Row::Below(own) => line
                .pl_6()
                .items_end()
                .pb_1()
                .text_xs()
                .text_color(soft)
                .child(own.clone())
                .into_any_element(),
            Row::Part { own, about } => {
                let (name, title) = (own.name.clone(), own.title.clone());
                let is_picked = self.picked.as_ref() == Some(&name);
                let dragged = Dragged {
                    component: name.clone(),
                    title: title.clone(),
                    at: point(px(0.0), px(0.0)),
                };
                line.debug_selector(|| name.clone())
                    .cursor_grab()
                    .when(is_picked, |own| own.bg(theme.list_active))
                    .hover(|own| own.bg(theme.list_hover))
                    .child(icon(&name, cx))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .line_height(px(15.0))
                            .child(div().truncate().child(title))
                            .child(
                                div().truncate().text_xs().text_color(soft).child(about.clone()),
                            ),
                    )
                    .on_drag(dragged, |own, at, _, cx| cx.new(|_| Dragged { at, ..own.clone() }))
                    .on_click(cx.listener(move |own, event: &ClickEvent, _, cx| {
                        own.picked = Some(name.clone());
                        cx.emit(if event.click_count() == 2 {
                            Picked::Add(name.clone())
                        } else {
                            Picked::Look(name.clone())
                        });
                        cx.notify();
                    }))
                    .into_any_element()
            }
        }
    }
}

/// The symbol of a component, or an empty block, small enough for a line.
fn icon(component: &str, cx: &App) -> impl IntoElement + use<> {
    const SIZE: (f32, f32) = (34.0, 24.0);
    let (ink, soft) = (cx.theme().foreground, cx.theme().muted_foreground);
    let strokes = Symbol::of(component).map(symbol::strokes);
    let block = || vec![(-1.6, -1.1), (1.6, -1.1), (1.6, 1.1), (-1.6, 1.1), (-1.6, -1.1)];
    let ink = if strokes.is_some() { ink } else { soft };
    let strokes = strokes.unwrap_or_else(|| vec![block()]);
    let paint = move |bounds: Bounds<_>, (), window: &mut Window, _: &mut App| {
        for own in &strokes {
            let at = |(x, y): &(f32, f32)| bounds.center() + point(px(x * 6.0), px(y * 6.0));
            let corners: Vec<_> = own.iter().map(at).collect();
            stroke(&corners, 1.2, ink, window);
        }
    };
    canvas(|_, _, _| (), paint).flex_none().w(px(SIZE.0)).h(px(SIZE.1))
}

impl Render for Palette {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.catalogue.read(cx).state();
        let nothing = self.rows.is_empty() && state.is_none();
        let theme = cx.theme();
        let soft = theme.muted_foreground;
        let view = cx.weak_entity();
        let list = uniform_list("parts", self.rows.len(), move |range, _, cx| {
            let rows = view.update(cx, |own, cx| range.map(|row| own.row(row, cx)).collect());
            rows.unwrap_or_default()
        });
        let note = |own: String| div().px_3().pb_2().text_xs().text_color(soft).child(own);
        v_flex()
            .size_full()
            .bg(theme.sidebar)
            .child(
                h_flex().p_2().child(
                    Input::new(&self.search)
                        .small()
                        .cleanable(true)
                        .prefix(Icon::new(IconName::Search).small().text_color(soft)),
                ),
            )
            .when(nothing, |own| {
                own.child(note("No part has these words in its name or description.".to_owned()))
            })
            .child(div().flex_1().min_h_0().text_sm().child(list.size_full()))
            // Below, since the list must not jump when it goes away.
            .children(state.map(|own| note(own.to_string()).pt_1()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, title: &str, description: &str) -> Rc<Entry> {
        let area = name.rsplit_once('.').unwrap().0.to_owned();
        let (name, title) = (name.to_owned(), title.to_owned());
        let description = description.to_owned();
        Rc::new(Entry { name, title, description, area, ..Entry::default() })
    }

    fn some() -> Vec<Rc<Entry>> {
        vec![
            entry("battery.balancing.bleed_resistor", "Bleed resistor for balancing", ""),
            entry("electrical.semiconductors.diode", "Power diode", "Loses heat in its resistance"),
            entry(
                "foundation.electrical.elements.resistor",
                "Resistor",
                "All power turns into heat",
            ),
            entry("foundation.electrical.sources.dc_voltage", "Constant voltage source", ""),
        ]
    }

    #[test]
    fn parts_are_found_by_name_field_and_description() {
        let names = |search: &str| -> Vec<String> {
            let name = |own: Row| match own {
                Row::Part { own, .. } => short(&own.name).to_owned(),
                other => panic!("{other:?}"),
            };
            found(&some(), search).into_iter().map(name).collect()
        };
        assert_eq!(names("resistor"), ["resistor", "bleed_resistor"]);
        assert_eq!(names("HEAT"), ["resistor", "diode"]);
        assert_eq!(names("dc_voltage"), ["dc_voltage"]);
        assert_eq!(names("dc voltage"), ["dc_voltage"]);
        assert_eq!(names("source electrical"), ["dc_voltage"]);
        assert_eq!(names("spring"), Vec::<String>::new());
    }

    #[test]
    fn folders_have_the_fields_and_the_library_is_first() {
        let rows = tree(&some(), &BTreeSet::from(["Battery".to_owned()]));
        let text: Vec<String> = rows
            .iter()
            .map(|own| match own {
                Row::Title(own) => (*own).to_owned(),
                Row::Folder { name, count, .. } => format!("{name} {count}"),
                Row::Below(own) => own.clone(),
                Row::Part { own, .. } => own.title.clone(),
            })
            .collect();
        let packages = ["Battery 1", "Balancing", "Bleed resistor for balancing", "Electrical 1"];
        assert_eq!(text[..3], ["Library", "Electrical 2", "Packages"]);
        assert_eq!(text[3..], packages);
        assert_eq!(folders("foundation.isothermal_liquid.elements").0, "Isothermal liquid");
    }
}
