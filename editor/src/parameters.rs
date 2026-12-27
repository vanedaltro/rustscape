//! The panel with the parameters of the selected part, and with what the library
//! says about a component.
//!
//! A value goes into the text as soon as its line is left or Enter is pressed.
//! The engine checks it, and what it says stands below the field. If another
//! part is selected by then, the diagram says it beside the part.

use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Context, Entity, EventEmitter, Focusable as _, FontWeight, Render,
    SharedString, Subscription, Window, div, prelude::*, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::{ActiveTheme as _, Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit_assets::IconName;
use serde_json::{Value, json};

use crate::catalogue::Catalogue;
use crate::diagram::{Chosen, DiagramView, short};
use crate::document::{Document, News};
use crate::engine::{Entry, Field, SheetBlock};
use crate::faults::Faults;

/// Somebody wants a component in the diagram.
pub struct Wanted(pub String);

/// The unit in the kind of a parameter: `6 by 2 array V` has it at the end.
fn unit(kind: &str) -> &str {
    match kind {
        "any" | "text" | "true or false" => "",
        _ => kind.split_once(" array").map_or(kind, |(_, own)| own.trim()),
    }
}

/// The parts of a value as it is written: `{12, 'V'}` has a unit.
fn split(value: &str) -> (String, String) {
    let whole = || (value.to_owned(), String::new());
    let Some(inner) = value.strip_prefix('{').and_then(|own| own.strip_suffix('}')) else {
        return whole();
    };
    let Some((number, unit)) = inner.rsplit_once(',') else { return whole() };
    let unit = unit.trim();
    let quoted = |mark| unit.strip_prefix(mark).and_then(|own| own.strip_suffix(mark));
    match quoted('\'').or_else(|| quoted('"')) {
        Some(unit) if !number.contains(['{', '}']) => (number.trim().to_owned(), unit.to_owned()),
        _ => whole(),
    }
}

/// Whether a value consists of numbers only. Anything else has its own unit.
fn is_number(value: &str) -> bool {
    let known = |own: char| own.is_ascii_digit() || "+-.eE[],; \t".contains(own);
    value.chars().all(known) && value.contains(|own: char| own.is_ascii_digit())
}

/// The values that somebody can choose from, as they are written in a text.
fn choices(field: &Field) -> Vec<String> {
    if field.kind == "true or false" {
        return vec!["true".to_owned(), "false".to_owned()];
    }
    field.choices.iter().map(|own| format!("{}.{own}", field.kind)).collect()
}

/// A value in one line, for places where nobody writes.
fn plain(value: &str) -> String {
    value.replace("...", " ").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A default value with its unit.
fn standard(field: &Field) -> String {
    // The kind of a choice is its list, and no unit.
    if !field.choices.is_empty() {
        return short(&field.value).to_owned();
    }
    format!("{} {}", plain(&field.value), unit(&field.kind)).trim().to_owned()
}

/// The paragraphs of a description, which is a comment with short lines. A line
/// that begins with a heading such as `Equations:`, with a mark or with a space
/// begins a paragraph too.
fn paragraphs(text: &str) -> Vec<String> {
    let mut all = vec![String::new()];
    for line in text.lines() {
        let word = line.split(' ').next().unwrap_or_default();
        let is_new = word.ends_with(':') && word.starts_with(char::is_uppercase)
            || line.starts_with([' ', '-', '*']);
        match all.last_mut() {
            Some(last) if !is_new && !line.is_empty() => {
                if !last.is_empty() {
                    last.push(' ');
                }
                last.push_str(line);
            }
            _ => all.push(line.to_owned()),
        }
    }
    all.retain(|own| !own.is_empty());
    all
}

/// A value and its unit, as they are written.
type Pair = (String, String);

/// What the fields show for a value of the text.
fn shown(given: Option<&Pair>) -> Pair {
    let (value, unit) = given.cloned().unwrap_or_default();
    (if value.contains('\n') { plain(&value) } else { value }, unit)
}

/// A parameter with its fields.
struct Line {
    field: Field,
    /// Its value and unit in the text, or nothing if the default holds.
    given: Option<Pair>,
    value: Entity<InputState>,
    unit: Entity<InputState>,
    /// What stands in both fields as long as nobody writes there.
    filled: Pair,
    /// What stood there when the last change was asked for. It can have been
    /// refused.
    asked: Option<Pair>,
    /// That change, until it has its answer.
    number: Option<u64>,
    trouble: Option<SharedString>,
    _heard: [Subscription; 2],
}

impl Line {
    fn written(&self, cx: &App) -> Pair {
        let text = |own: &Entity<InputState>| own.read(cx).value().trim().to_owned();
        (text(&self.value), text(&self.unit))
    }

    /// Whether the value has several lines in the text, which a field cannot show.
    fn is_long(&self) -> bool {
        self.given.as_ref().is_some_and(|own| own.0.contains('\n'))
    }

    /// Takes the value that is in the text now. What somebody has written since
    /// the last change was asked for stays in the fields.
    fn take(&mut self, given: Option<Pair>, window: &mut Window, cx: &mut App) {
        let is_touched = self.written(cx) != *self.asked.as_ref().unwrap_or(&self.filled);
        self.filled = shown(given.as_ref());
        self.given = given;
        (self.asked, self.trouble) = (None, None);
        if !is_touched {
            self.fill(self.filled.clone(), window, cx);
        }
    }

    fn fill(&self, (value, unit): Pair, window: &mut Window, cx: &mut App) {
        self.value.update(cx, |own, cx| own.set_value(value, window, cx));
        self.unit.update(cx, |own, cx| own.set_value(unit, window, cx));
    }
}

/// The panel.
pub struct Parameters {
    document: Entity<Document>,
    diagram: Entity<DiagramView>,
    catalogue: Entity<Catalogue>,
    /// The faults of the same part, below its parameters.
    faults: Entity<Faults>,
    /// The part whose parameters are shown.
    block: Option<SheetBlock>,
    /// How many things are selected.
    count: usize,
    /// Whether the catalogue knew the part when the lines were made.
    known: bool,
    lines: Vec<Line>,
    /// Changes without an answer whose lines are gone: their numbers with the
    /// names of the part and the parameter.
    left: Vec<(u64, String, String)>,
    /// The component from the palette that is shown.
    about: Option<String>,
    _heard: [Subscription; 3],
}

impl EventEmitter<Wanted> for Parameters {}

impl Parameters {
    pub fn new(
        document: Entity<Document>,
        diagram: Entity<DiagramView>,
        catalogue: Entity<Catalogue>,
        faults: Entity<Faults>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let heard = [
            cx.subscribe_in(&diagram, window, |own, _, _: &Chosen, window, cx| {
                own.follow(window, cx);
            }),
            cx.subscribe_in(&document, window, |own, _, news, _, cx| {
                own.hear(news, cx);
            }),
            cx.observe_in(&catalogue, window, |own, _, window, cx| {
                if !own.known {
                    own.follow(window, cx);
                }
                cx.notify();
            }),
        ];
        Self {
            document,
            diagram,
            catalogue,
            faults,
            block: None,
            count: 0,
            known: true,
            lines: Vec::new(),
            left: Vec::new(),
            about: None,
            _heard: heard,
        }
    }

    /// Shows what the library says about a component.
    pub fn show(&mut self, component: String, cx: &mut Context<Self>) {
        self.about = Some(component);
        cx.notify();
    }

    fn hear(&mut self, news: &News, cx: &mut Context<Self>) {
        let ended = match news {
            News::Done { number, .. } => Some((number, None)),
            News::Refused { number, why } => Some((number, Some(why.clone()))),
            // What stands in a field belongs to the text that is open now.
            News::Leaving => {
                self.commit_all(cx);
                return;
            }
            News::Messages | News::Diagram | News::Find(_) | News::Opened | News::Said(_) => None,
        };
        let Some((number, trouble)) = ended else {
            cx.notify();
            return;
        };
        if let Some(own) = self.lines.iter_mut().find(|own| own.number == Some(*number)) {
            (own.number, own.trouble) = (None, trouble);
        } else if let Some(place) = self.left.iter().position(|own| own.0 == *number) {
            let (_, block, name) = self.left.remove(place);
            if let Some(why) = trouble {
                let why = format!("{name} of {block} was not changed. {why}");
                self.diagram.update(cx, |own, cx| own.tell(&block, why.into(), cx));
            }
        }
        cx.notify();
    }

    /// Takes what is selected in the diagram now.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (mut parts, others) = self.diagram.read(cx).chosen();
        self.count = parts.len() + others;
        if self.count > 0 {
            self.about = None;
        }
        let new = if self.count == 1 { parts.pop() } else { None };
        let is_same = match (&self.block, &new) {
            // Own components can get other parameters.
            (Some(own), Some(new)) => {
                own.name == new.name && own.component == new.component && self.is_listed(new, cx)
            }
            (None, None) => true,
            _ => false,
        };
        if !is_same {
            self.leave(cx);
        }
        if !is_same || !self.known {
            let fields = new.as_ref().map_or_default(|own| self.fields(own, cx));
            // When the catalogue arrives, somebody may be writing in one of them.
            let mut old = std::mem::take(&mut self.lines);
            let line = |field: Field| match old.iter().position(|own| own.field.name == field.name)
            {
                Some(place) => Self::described(old.swap_remove(place), field, window, cx),
                None => Self::line(field, window, cx),
            };
            self.lines = fields.into_iter().map(line).collect();
        }
        self.block = new;
        let settings = self.block.as_ref().map_or_default(|own| own.settings.clone());
        for own in &mut self.lines {
            let given = settings.iter().find(|given| given.name == own.field.name);
            let given = given.map(|own| split(&own.value));
            if own.given != given {
                own.take(given, window, cx);
            }
        }
        cx.notify();
    }

    /// Whether the lines are those of the parameters that an own component has now.
    fn is_listed(&self, block: &SheetBlock, cx: &App) -> bool {
        self.document
            .read(cx)
            .entry(&block.component)
            .is_none_or(|own| own.parameters.iter().eq(self.lines.iter().map(|own| &own.field)))
    }

    /// Writes everything into the text that stands in the fields.
    pub fn commit_all(&mut self, cx: &mut Context<Self>) {
        for number in 0..self.lines.len() {
            self.commit(number, false, cx);
        }
    }

    /// Gives up the lines of the part. Nothing that somebody has written is lost.
    fn leave(&mut self, cx: &mut Context<Self>) {
        let Some(block) = self.block.as_ref().map(|own| own.name.clone()) else { return };
        let sheet = self.document.read(cx).sheet();
        if sheet.is_some_and(|own| own.blocks.iter().any(|own| own.name == block)) {
            self.commit_all(cx);
        }
        for own in self.lines.drain(..) {
            self.left.extend(own.number.map(|number| (number, block.clone(), own.field.name)));
        }
    }

    /// The parameters of a part, or as long as nobody knows them those that the
    /// text sets.
    fn fields(&mut self, block: &SheetBlock, cx: &App) -> Vec<Field> {
        if let Some(own) = &block.fields {
            self.known = true;
            return own.clone();
        }
        let entry = self.entry(&block.component, cx);
        self.known = entry.is_some() || self.catalogue.read(cx).is_whole();
        if let Some(own) = entry {
            return own.parameters.clone();
        }
        let field = |name: &String| Field {
            name: name.clone(),
            kind: "any".to_owned(),
            ..Field::default()
        };
        block.settings.iter().map(|own| field(&own.name)).collect()
    }

    /// What is known about a component, of the library or an own one.
    fn entry(&self, name: &str, cx: &App) -> Option<Rc<Entry>> {
        let own = self.document.read(cx).entry(name);
        own.or_else(|| self.catalogue.read(cx).get(name)).cloned()
    }

    fn line(field: Field, window: &mut Window, cx: &mut Context<Self>) -> Line {
        let hint = plain(&field.value);
        let value = cx.new(|cx| InputState::new(window, cx).placeholder(hint));
        let hint = unit(&field.kind).to_owned();
        let unit = cx.new(|cx| InputState::new(window, cx).placeholder(hint));
        let heard = [&value, &unit].map(|input| {
            cx.subscribe_in(input, window, |own, input, event, window, cx| {
                let is_it = |own: &Line| own.value == *input || own.unit == *input;
                let Some(number) = own.lines.iter().position(is_it) else { return };
                let line = &own.lines[number];
                match event {
                    InputEvent::PressEnter { .. } => own.commit(number, true, cx),
                    // From the value to its unit, somebody is still in the line.
                    InputEvent::Blur
                        if ![&line.value, &line.unit]
                            .iter()
                            .any(|own| own.focus_handle(cx).is_focused(window)) =>
                    {
                        own.commit(number, false, cx);
                    }
                    _ => {}
                }
            })
        });
        Line {
            field,
            given: None,
            value,
            unit,
            filled: Pair::default(),
            asked: None,
            number: None,
            trouble: None,
            _heard: heard,
        }
    }

    /// A line whose parameter the catalogue has described by now.
    fn described(mut own: Line, field: Field, window: &mut Window, cx: &mut App) -> Line {
        let hints = [plain(&field.value), unit(&field.kind).to_owned()];
        for (input, hint) in [&own.value, &own.unit].into_iter().zip(hints) {
            input.update(cx, |own, cx| own.set_placeholder(hint, window, cx));
        }
        own.field = field;
        own
    }

    /// Writes what stands in the fields of a line into the text. What was
    /// refused is tried `again` only if somebody wants it.
    fn commit(&mut self, number: usize, again: bool, cx: &mut Context<Self>) {
        let Some(own) = self.lines.get_mut(number).filter(|own| !own.is_long()) else { return };
        let written = own.written(cx);
        if own.number.is_none() && written == own.filled {
            (own.asked, own.trouble) = (None, None);
            cx.notify();
            return;
        }
        if own.asked.as_ref() == Some(&written) && (own.number.is_some() || !again) {
            return;
        }
        let (value, mut unit_text) = written;
        if !value.is_empty() {
            if unit_text.is_empty() && is_number(&value) {
                unit(&own.field.kind).clone_into(&mut unit_text);
            }
            self.set(number, Some((value, unit_text)), cx);
            return;
        }
        // Only the unit was changed: the default value gets it.
        let default = plain(&own.field.value);
        let is_unit = !unit_text.is_empty() && own.given.is_none();
        if is_unit && !is_number(&default) {
            own.trouble = Some("Write a value for this unit".into());
            cx.notify();
            return;
        }
        self.set(number, is_unit.then_some((default, unit_text)), cx);
    }

    /// Asks for a value with its unit, or for the default.
    fn set(&mut self, number: usize, value: Option<Pair>, cx: &mut Context<Self>) {
        let (Some(block), Some(own)) = (&self.block, self.lines.get_mut(number)) else { return };
        own.trouble = None;
        cx.notify();
        if value.is_none() && own.given.is_none() && own.number.is_none() {
            own.asked = None;
            return;
        }
        let mut action = json!({"act": "set", "block": block.name, "parameter": own.field.name});
        if let Some((value, unit)) = value {
            action["value"] = Value::from(value);
            if !unit.is_empty() {
                action["unit"] = Value::from(unit);
            }
        }
        own.asked = Some(own.written(cx));
        own.number = Some(self.document.update(cx, |own, cx| own.change(vec![action.into()], cx)));
    }

    /// Goes back to the default of a parameter.
    fn reset(&mut self, number: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(own) = self.lines.get(number) else { return };
        // A value that was refused goes away, and the field is empty at once.
        own.fill(Pair::default(), window, cx);
        self.set(number, None, cx);
    }

    #[cfg(test)]
    pub fn write(
        &mut self,
        name: &str,
        value: &str,
        unit: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let number = self.lines.iter().position(|own| own.field.name == name).unwrap();
        let own = &self.lines[number];
        own.value.update(cx, |own, cx| own.set_value(value.to_owned(), window, cx));
        own.unit.update(cx, |own, cx| own.set_value(unit.to_owned(), window, cx));
        self.commit(number, false, cx);
    }

    #[cfg(test)]
    pub fn reset_named(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let number = self.lines.iter().position(|own| own.field.name == name).unwrap();
        self.reset(number, window, cx);
    }

    /// The name of the part, and each parameter with its value in the text and
    /// what is wrong with it.
    #[cfg(test)]
    #[expect(clippy::type_complexity, reason = "only for tests")]
    pub fn read(
        &self,
    ) -> (Option<String>, Vec<(Field, Option<(String, String)>, Option<SharedString>)>) {
        let line = |own: &Line| (own.field.clone(), own.given.clone(), own.trouble.clone());
        (self.block.as_ref().map(|own| own.name.clone()), self.lines.iter().map(line).collect())
    }

    /// What the check of the text says about the value of a parameter.
    fn said(&self, name: &str, cx: &App) -> Option<SharedString> {
        let document = self.document.read(cx);
        let set = self.block.as_ref()?.settings.iter().find(|own| own.name == name)?;
        if !document.is_current() {
            return None;
        }
        let (start, end) = set.value_span;
        let is_here = |own: &crate::engine::Message| {
            own.span.is_some_and(|(from, to)| start <= from && to <= end)
        };
        document.messages().into_iter().find(is_here).map(|own| own.text.into())
    }

    fn choice(&self, number: usize, open: bool, cx: &mut Context<Self>) -> AnyElement {
        let own = &self.lines[number];
        let now = own.given.as_ref().map(|own| own.0.clone());
        let label = now.as_deref().map_or_else(
            || format!("{} (default)", short(&own.field.value)),
            |own| short(own).to_owned(),
        );
        let (all, view) = (choices(&own.field), cx.weak_entity());
        Button::new(("choice", number))
            .small()
            .label(label)
            .dropdown_caret(true)
            .disabled(!open)
            .dropdown_menu(move |menu, _, _| {
                all.iter().fold(menu, |menu, own| {
                    let (view, value) = (view.clone(), own.clone());
                    let is_now = now.as_ref() == Some(own);
                    menu.item(PopupMenuItem::new(short(own).to_owned()).checked(is_now).on_click(
                        move |_, _, cx| {
                            let value = Some((value.clone(), String::new()));
                            let _ = view.update(cx, |own, cx| {
                                own.set(number, value, cx);
                            });
                        },
                    ))
                })
            })
            .into_any_element()
    }

    fn row(&self, number: usize, open: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let own = &self.lines[number];
        let field = &own.field;
        let open = open && !own.is_long();
        let input = if choices(field).is_empty() {
            let has_unit = !matches!(&*field.kind, "" | "text") && !field.kind.ends_with(" array");
            h_flex()
                .flex_1()
                .min_w_0()
                .gap_1()
                .child(div().flex_1().min_w_0().child(
                    Input::new(&own.value).small().disabled(!open).aria_label(field.text.clone()),
                ))
                .when(has_unit, |row| {
                    let input = Input::new(&own.unit).small().disabled(!open).aria_label("Unit");
                    row.child(div().w(px(72.0)).flex_none().child(input))
                })
                .into_any_element()
        } else {
            div().flex_1().child(self.choice(number, open, cx)).into_any_element()
        };
        let back = own.given.is_some() || own.trouble.is_some();
        let trouble = own.trouble.clone().or_else(|| self.said(&field.name, cx));
        let title = if field.text.is_empty() { &field.name } else { &field.text };
        let theme = cx.theme();
        v_flex()
            .gap_1()
            .child(div().text_sm().child(title.clone()))
            .child(
                h_flex().gap_1().child(input).child(
                    Button::new(("default", number))
                        .ghost()
                        .xsmall()
                        .icon(IconName::Undo)
                        .tooltip("Back to the default")
                        .disabled(!open || !back)
                        .on_click(cx.listener(move |own, _, window, cx| {
                            own.reset(number, window, cx);
                        })),
                ),
            )
            .child(div().text_xs().text_color(theme.muted_foreground).truncate().child(
                if field.value.is_empty() {
                    field.name.clone()
                } else {
                    format!("{}, default {}", field.name, standard(field))
                },
            ))
            .when(own.is_long(), |row| {
                row.child(div().text_xs().child("It has several lines. Change it in the text."))
            })
            .children(trouble.map(|own| div().text_xs().text_color(theme.danger).child(own)))
    }

    /// Everything that the library says about a component.
    fn documentation(entry: &Entry, with_parameters: bool, cx: &App) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let (soft, mono) = (theme.muted_foreground, theme.mono_font_family.clone());
        let head = |own: &'static str| div().pt_2().font_weight(FontWeight::SEMIBOLD).child(own);
        let line = |name: &str, more: String| {
            h_flex()
                .items_start()
                .gap_2()
                .text_xs()
                .child(div().flex_none().font_family(mono.clone()).child(name.to_owned()))
                .child(div().flex_1().min_w_0().text_color(soft).child(more))
        };
        let port = |own: &Field| {
            let what = match &*own.role {
                "node" => short(&own.kind).to_owned(),
                role => role.to_owned(),
            };
            line(&own.name, what)
        };
        let parameter = |own: &Field| line(&own.name, format!("{}: {}", own.text, standard(own)));
        let paragraphs = paragraphs(&entry.description).into_iter().map(|own| div().child(own));
        v_flex()
            .gap_1()
            .text_sm()
            .children(paragraphs.collect::<Vec<_>>())
            .when(!entry.ports.is_empty(), |own| {
                own.child(head("Ports")).children(entry.ports.iter().map(port).collect::<Vec<_>>())
            })
            .when(with_parameters && !entry.parameters.is_empty(), |own| {
                let all: Vec<_> = entry.parameters.iter().map(parameter).collect();
                own.child(head("Parameters")).children(all)
            })
    }

    fn head(title: &str, below: String, cx: &App) -> impl IntoElement + use<> {
        let theme = cx.theme();
        v_flex().child(div().font_weight(FontWeight::SEMIBOLD).child(title.to_owned())).child(
            div()
                .text_xs()
                .font_family(theme.mono_font_family.clone())
                .text_color(theme.muted_foreground)
                .child(below),
        )
    }

    fn part(&self, block: &SheetBlock, cx: &mut Context<Self>) -> AnyElement {
        let entry = self.entry(&block.component, cx);
        let open = self.document.read(cx).is_changeable() && block.fixed.is_none();
        let title = entry.as_ref().map_or_else(|| short(&block.component), |own| &own.title);
        let head = Self::head(title, format!("{} = {}", block.name, block.component), cx);
        let rows: Vec<_> = (0..self.lines.len()).map(|own| self.row(own, open, cx)).collect();
        let nothing = rows.is_empty();
        let soft = cx.theme().muted_foreground;
        let note = |own: String| div().text_xs().text_color(soft).child(own);
        v_flex()
            .gap_3()
            .child(head)
            .children(block.locked.clone().map(note))
            .when(!self.known, |own| own.child(note("Its parameters are being loaded.".to_owned())))
            .when(nothing && self.known, |own| own.child(note("It has no parameters.".to_owned())))
            .children(rows)
            .child(self.faults.clone())
            .children(entry.map(|own| {
                v_flex()
                    .pt_2()
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .child(Self::documentation(&own, false, cx))
            }))
            .into_any_element()
    }

    fn component(&self, entry: &Entry, cx: &mut Context<Self>) -> AnyElement {
        let name = entry.name.clone();
        let open = self.document.read(cx).is_changeable();
        v_flex()
            .gap_2()
            .child(Self::head(&entry.title, entry.name.clone(), cx))
            .child(
                h_flex().child(
                    Button::new("add")
                        .small()
                        .icon(IconName::Plus)
                        .label("Add to the diagram")
                        .disabled(!open)
                        .on_click(cx.listener(move |_, _, _, cx| cx.emit(Wanted(name.clone())))),
                ),
            )
            .child(Self::documentation(entry, true, cx))
            .into_any_element()
    }
}

impl Render for Parameters {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let about = self.about.as_ref().and_then(|own| self.catalogue.read(cx).get(own).cloned());
        let content = if let Some(own) = about {
            self.component(&own, cx)
        } else if let Some(own) = self.block.clone() {
            self.part(&own, cx)
        } else {
            let text = match self.count {
                0 | 1 => "Select a part to see its parameters.".to_owned(),
                count => {
                    format!("{count} things are selected. Select one part to see its parameters.")
                }
            };
            div().text_sm().text_color(cx.theme().muted_foreground).child(text).into_any_element()
        };
        let theme = cx.theme();
        v_flex()
            .size_full()
            .bg(theme.sidebar)
            .child(v_flex().size_full().p_3().overflow_y_scrollbar().child(content))
    }
}

#[cfg(test)]
mod whole;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_have_their_unit_apart() {
        let split = |own| {
            let (value, unit) = split(own);
            format!("{value}|{unit}")
        };
        assert_eq!(split("{12, 'V'}"), "12|V");
        assert_eq!(split("{[1, 2; 3, 4], \"kg*m^2\"}"), "[1, 2; 3, 4]|kg*m^2");
        assert_eq!(split("supply"), "supply|");
        for own in ["{1, 'A'} * {2, 'B'}", "{1, 2}", "{}"] {
            assert_eq!(split(own), format!("{own}|"));
        }
    }

    #[test]
    fn lines_of_a_paragraph_are_joined() {
        let text =
            "Stores energy. A\nresistance.\n\nAssumptions: it is\nconstant.\nEquations: v\n  i";
        let all =
            ["Stores energy. A resistance.", "Assumptions: it is constant.", "Equations: v", "  i"];
        assert_eq!(paragraphs(text), all);
    }

    #[test]
    fn only_numbers_get_the_usual_unit() {
        for own in ["12", "-1e-3", "[1, 2; 3.5, 4]"] {
            assert!(is_number(own), "{own}");
        }
        for own in ["supply", "2*x", "{1, 'V'}", "", "e", "inf"] {
            assert!(!is_number(own), "{own}");
        }
        assert_eq!(
            ["V", "6 by 2 array V", "1 by 3 array", "any", ""].map(unit),
            ["V", "V", "", "", ""]
        );
    }

    #[test]
    fn fields_offer_what_is_allowed() {
        let field = |kind: &str, list: &[&str]| Field {
            kind: kind.to_owned(),
            value: "x.model.fast".to_owned(),
            choices: list.iter().map(|own| (*own).to_owned()).collect(),
            ..Field::default()
        };
        assert_eq!(choices(&field("true or false", &[])), ["true", "false"]);
        assert_eq!(standard(&field("x.model", &["fast", "exact"])), "fast");
        assert_eq!(
            choices(&field("x.model", &["fast", "exact"])),
            ["x.model.fast", "x.model.exact"]
        );
        assert_eq!(
            standard(&Field {
                value: "[ ...\n  1, 2]".into(),
                kind: "1 by 2 array V".into(),
                ..Field::default()
            }),
            "[ 1, 2] V"
        );
    }
}
