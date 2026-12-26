//! Faults that somebody chooses for the next run.
//!
//! They belong to the run and not to the text, so choosing one is no change of
//! the model. The engine says which faults the parts can have, also those deep
//! inside of a part. The wire at any port can open too, without a statement.

use std::collections::BTreeMap;

use gpui::{App, FontWeight};
use gpui::{
    Context, Entity, Render, SharedString, Subscription, Task, Window, div, prelude::*, px,
};
use gpui_component::checkbox::Checkbox;
use gpui_component::input::{Input, InputState};
use gpui_component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};

use crate::diagram::{Chosen, DiagramView};
use crate::document::{Document, News};
use crate::engine::{self, Fault, Question, SheetBlock, read_answer};

/// Fields for one fault. They stay when the fault is no longer wanted, so that
/// nobody has to write the values again.
struct Choice {
    wanted: bool,
    /// The names of what can be given, with the fields.
    fields: Vec<(String, Entity<InputState>)>,
}

/// The faults of the open model and those that are chosen.
pub struct Faults {
    document: Entity<Document>,
    diagram: Entity<DiagramView>,
    /// What the parts of the model can have, and the text that this is about.
    known: Vec<Fault>,
    asked: Option<String>,
    /// Why nobody knows the faults of the present text.
    trouble: Option<SharedString>,
    asking: Task<()>,
    /// The selected part.
    block: Option<SheetBlock>,
    choices: BTreeMap<String, Choice>,
    _heard: [Subscription; 2],
}

/// The text that chooses a fault, as after `--fault`.
fn written(name: &str, values: &[(String, String)]) -> String {
    let given = values.iter().filter(|own| !own.1.is_empty());
    let given: Vec<String> = given.map(|(name, value)| format!("{name} = {value}")).collect();
    if given.is_empty() {
        return name.to_owned();
    }
    // A fault of a wire has its port in brackets already.
    match name.strip_suffix(')') {
        Some(open) => format!("{open}, {})", given.join(", ")),
        None => format!("{name}({})", given.join(", ")),
    }
}

/// The part of the model that has a fault.
pub fn part(name: &str) -> &str {
    let inner = name.split_once('(').map_or(name, |own| own.1);
    inner.split('.').next().unwrap_or(inner)
}

/// The wire at a port as something that can open.
fn opening(port: &str) -> Fault {
    let field = |name: &str, text: &str, value: &str| engine::Field {
        name: name.to_owned(),
        text: text.to_owned(),
        value: value.to_owned(),
        ..engine::Field::default()
    };
    Fault {
        name: format!("open({port})"),
        text: "The wire at this port opens".to_owned(),
        grows: false,
        parameters: vec![field(
            "leakage",
            "What the open wire still lets through",
            "nearly nothing",
        )],
    }
}

impl Faults {
    pub fn new(
        document: Entity<Document>,
        diagram: Entity<DiagramView>,
        cx: &mut Context<Self>,
    ) -> Self {
        let heard = [
            cx.subscribe(&diagram, |own, _, _: &Chosen, cx| own.follow(cx)),
            cx.subscribe(&document, |own, _, news, cx| {
                if matches!(news, News::Messages) {
                    own.look(cx);
                }
            }),
        ];
        Self {
            document,
            diagram,
            known: Vec::new(),
            asked: None,
            trouble: None,
            asking: Task::ready(()),
            block: None,
            choices: BTreeMap::new(),
            _heard: heard,
        }
    }

    fn follow(&mut self, cx: &mut Context<Self>) {
        let (mut parts, others) = self.diagram.read(cx).chosen();
        // The parts of another component have other names in the model.
        let is_own = self.document.read(cx).shown().is_none();
        self.block = if parts.len() == 1 && others == 0 && is_own { parts.pop() } else { None };
        self.look(cx);
        cx.notify();
    }

    /// Asks for the faults if somebody looks at a part and the text is another one.
    fn look(&mut self, cx: &mut Context<Self>) {
        let document = self.document.read(cx);
        if self.block.is_none()
            || !document.is_checked()
            || self.asked.as_deref() == Some(document.now())
        {
            return;
        }
        let text = document.now().to_owned();
        let helper = document.helper().clone();
        self.asked = Some(text.clone());
        let wanted = helper.update(cx, |own, cx| own.ask(Question::Faults { text }, cx));
        self.asking = cx.spawn(async move |own, cx| {
            let answer = wanted.await.ok();
            let _ = own.update(cx, |own, cx| {
                let answer = answer.map(|own| read_answer::<engine::Faults>(&own));
                match answer {
                    Some(Ok(answer)) if answer.ok => {
                        own.known = answer.all;
                        own.trouble = None;
                    }
                    Some(Ok(answer)) => {
                        let why = answer.messages.into_iter().next().map(|own| own.text);
                        own.trouble = Some(why.unwrap_or_default().into());
                    }
                    Some(Err(why)) => own.trouble = Some(why.into()),
                    None => {
                        // The next look tries again.
                        own.asked = None;
                        own.trouble = Some("The engine gave no answer".into());
                    }
                }
                cx.notify();
            });
        });
    }

    /// The names of the chosen faults.
    pub fn chosen(&self) -> Vec<String> {
        self.choices.iter().filter(|own| own.1.wanted).map(|own| own.0.clone()).collect()
    }

    /// The chosen faults with their values, as the engine reads them.
    pub fn texts(&self, cx: &App) -> Vec<String> {
        let wanted = self.choices.iter().filter(|own| own.1.wanted);
        let text = |(name, own): (&String, &Choice)| {
            let value = |own: &Entity<InputState>| own.read(cx).value().trim().to_owned();
            let values: Vec<_> =
                own.fields.iter().map(|(name, own)| (name.clone(), value(own))).collect();
            written(name, &values)
        };
        wanted.map(text).collect()
    }

    /// Chooses no fault any more.
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        for own in self.choices.values_mut() {
            own.wanted = false;
        }
        cx.notify();
    }

    /// Chooses a fault for the next run, or not.
    pub fn choose(
        &mut self,
        fault: &Fault,
        wanted: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let choice = self.choices.entry(fault.name.clone()).or_insert_with(|| {
            let mut field = |name: &str, hint: String| {
                let input = cx.new(|cx| InputState::new(window, cx).placeholder(hint));
                (name.to_owned(), input)
            };
            let mut fields =
                vec![field("from", "the start".into()), field("until", "the end".into())];
            if fault.grows {
                fields.push(field("growth", "at once".into()));
            }
            let own = fault.parameters.iter().map(|own| field(&own.name, own.value.clone()));
            fields.extend(own);
            Choice { wanted, fields }
        });
        choice.wanted = wanted;
        cx.notify();
    }

    /// Whether the faults of the present text are known.
    #[cfg(test)]
    pub fn known(&self, cx: &App) -> Option<&[Fault]> {
        let is_known = self.asked.as_deref() == Some(self.document.read(cx).now());
        (is_known && !self.known.is_empty()).then_some(&self.known)
    }

    /// Writes into a field of a chosen fault.
    #[cfg(test)]
    pub fn write(
        &mut self,
        fault: &str,
        name: &str,
        value: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let fields = &self.choices[fault].fields;
        let field = &fields.iter().find(|own| own.0 == name).unwrap().1;
        field.update(cx, |own, cx| own.set_value(value.to_owned(), window, cx));
    }

    /// The faults that the selected part can have.
    fn offered(&self) -> Vec<Fault> {
        let Some(block) = &self.block else { return Vec::new() };
        let stated = self.known.iter().filter(|own| part(&own.name) == block.name);
        let ports = block.ports.iter().filter(|own| own.role == "node" && own.domain.is_some());
        let open = ports.map(|own| opening(&format!("{}.{}", block.name, own.name)));
        stated.cloned().chain(open).collect()
    }

    fn row(&self, fault: &Fault, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let (soft, line) = (theme.muted_foreground, theme.danger);
        let choice = self.choices.get(&fault.name).filter(|own| own.wanted);
        // The part is in the title of the panel.
        let prefix = format!("{}.", part(&fault.name));
        let name = fault.name.strip_prefix(&prefix).unwrap_or(&fault.name).to_owned();
        let about = |name: &str| match name {
            "from" => ("Begins at".to_owned(), "A time such as 10 ms, or a condition".to_owned()),
            "until" => ("Ends at".to_owned(), "A time or a condition".to_owned()),
            "growth" => ("Grows over".to_owned(), "The time until it is complete".to_owned()),
            name => {
                let own = fault.parameters.iter().find(|own| own.name == name);
                (name.to_owned(), own.map_or_default(|own| own.text.clone()))
            }
        };
        let fields = choice.into_iter().flat_map(|own| &own.fields).map(|(name, input)| {
            let (title, text) = about(name);
            v_flex()
                .child(
                    h_flex()
                        .gap_2()
                        .child(div().w(px(72.0)).flex_none().truncate().child(title.clone()))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(Input::new(input).small().aria_label(title)),
                        ),
                )
                .when(!text.is_empty(), |own| {
                    own.child(div().text_xs().text_color(soft).child(text))
                })
        });
        let fields: Vec<_> = fields.collect();
        let own = fault.clone();
        v_flex()
            .gap_1()
            .child(
                Checkbox::new(SharedString::from(fault.name.clone()))
                    .small()
                    .label(name)
                    .checked(choice.is_some())
                    .on_click(cx.listener(move |view, wanted, window, cx| {
                        view.choose(&own, *wanted, window, cx);
                    })),
            )
            .child(div().text_xs().text_color(soft).child(fault.text.clone()))
            .when(choice.is_some(), |own| {
                let list = v_flex().gap_1().pl_2().border_l_2().border_color(line).children(fields);
                own.child(list)
            })
    }
}

impl Render for Faults {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let offered = self.offered();
        let theme = cx.theme();
        let (soft, line) = (theme.muted_foreground, theme.border);
        let note = |own: String| div().text_xs().text_color(soft).child(own);
        let trouble = self.trouble.clone().map(|own| {
            note(format!(
                "These are the faults of an earlier text, since this one has a mistake. {own}"
            ))
        });
        let rows: Vec<_> = offered.iter().map(|own| self.row(own, cx)).collect();
        if rows.is_empty() {
            return div();
        }
        v_flex()
            .gap_2()
            .pt_2()
            .border_t_1()
            .border_color(line)
            .text_sm()
            .child(div().font_weight(FontWeight::SEMIBOLD).child("Faults"))
            .child(note("The next run shows what they change. The text stays as it is.".into()))
            .children(trouble)
            .children(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faults_are_written_as_the_engine_reads_them() {
        let value = |name: &str, value: &str| (name.to_owned(), value.to_owned());
        let given = [value("from", "10 ms"), value("until", ""), value("factor", "5")];
        assert_eq!(written("lamp.worn", &given), "lamp.worn(from = 10 ms, factor = 5)");
        assert_eq!(written("lamp.worn", &given[1..2]), "lamp.worn");
        assert_eq!(written("open(coil.p)", &given[..1]), "open(coil.p, from = 10 ms)");
        assert_eq!(written("open(coil.p)", &[]), "open(coil.p)");
        for own in ["bridge.leg_1.dead", "open(bridge.p)", "touch(bridge.p, b.n)"] {
            assert_eq!(part(own), "bridge");
        }
    }
}
