//! The question as lines with fields.

use std::rc::Rc;

use gpui::{
    AnyElement, Context, ElementId, FontWeight, IntoElement, SharedString, Window, div, prelude::*,
    px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::Input;
use gpui_component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit_assets::IconName;

use super::answer::{Known, quantity};
use super::problem::{Case, Choice, Goal, Kind, Limit, Measure, Over, Sign, Values, parts, usual};
use super::{DesignView, Field};

/// The most names that are proposed at once.
const MOST: usize = 8;

/// What names a field can have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Offer {
    /// What somebody can choose: parameters and inputs.
    Given,
    /// Also what the model computes.
    All,
}

/// Where a line is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Line {
    Vary(usize),
    Goal(usize),
    Limit(usize),
    Case(usize),
}

impl Line {
    /// A name for the elements of the line.
    fn id(self, what: &str) -> ElementId {
        let (list, number) = match self {
            Self::Vary(own) => ("vary", own),
            Self::Goal(own) => ("goal", own),
            Self::Limit(own) => ("limit", own),
            Self::Case(own) => ("case", own),
        };
        SharedString::from(format!("{list}-{number}-{what}")).into()
    }
}

/// How well a name fits to what somebody has written: the least is the best.
fn rank(name: &str, search: &str) -> Option<(bool, usize)> {
    let own = name.to_lowercase();
    let fits = search.to_lowercase().split_whitespace().all(|word| own.contains(word));
    // What is deep inside of parts comes later.
    fits.then(|| (!own.starts_with(&search.to_lowercase()), name.matches('.').count()))
}

impl DesignView {
    fn note(text: impl Into<SharedString>, cx: &Context<Self>) -> gpui::Div {
        div().text_xs().text_color(cx.theme().muted_foreground).child(text.into())
    }

    pub(super) fn soft(text: impl Into<SharedString>, cx: &Context<Self>) -> AnyElement {
        Self::note(text, cx).into_any_element()
    }

    pub(super) fn head(text: impl Into<SharedString>) -> gpui::Div {
        div().pt_2().font_weight(FontWeight::SEMIBOLD).child(text.into())
    }

    /// The names that fit to what a field has.
    pub(super) fn proposals(&self, search: &str, offer: Offer) -> Vec<Known> {
        let given = self.names.given();
        let variables = self.names.variables.iter().filter(|_| offer == Offer::All);
        // What a model computes is what it is measured by.
        let all: Vec<&Known> = match offer {
            Offer::Given => given.collect(),
            Offer::All => variables.chain(given).collect(),
        };
        if all.iter().any(|own| own.name == search) {
            return Vec::new();
        }
        let mut found: Vec<_> =
            all.into_iter().filter_map(|own| Some((rank(&own.name, search)?, own))).collect();
        found.sort_by_key(|own| own.0);
        found.into_iter().map(|own| own.1.clone()).collect()
    }

    /// A field for a value, with its title for those who do not see it.
    fn value(own: &Field, title: &'static str) -> gpui::Div {
        div().flex_1().min_w(px(56.0)).child(Input::new(&own.input).small().aria_label(title))
    }

    /// A field for a name.
    fn name(own: &Field, title: &'static str) -> gpui::Div {
        div().flex_1().min_w(px(110.0)).child(Input::new(&own.input).small().aria_label(title))
    }

    /// The names for a field, if somebody writes there.
    fn offered(
        &self,
        line: Line,
        own: &Field,
        offer: Offer,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.picking != Some(own.input.entity_id()) {
            return None;
        }
        let search = own.input.read(cx).value().trim().to_owned();
        let all = self.proposals(&search, offer);
        if all.is_empty() {
            return None;
        }
        // Without a letter, the key does not choose what nobody asked for.
        let first = all.first().filter(|_| !search.is_empty()).map(|own| own.name.clone());
        self.offers.replace(Some((line, first)));
        let more = all.len().saturating_sub(MOST);
        let (hover, soft) = (cx.theme().list_hover, cx.theme().muted_foreground);
        let row = |(number, name): (usize, &Known)| {
            let (input, own) = (own.input.clone(), name.name.clone());
            let value = match name.value {
                Some(_) => quantity(name.value, &name.unit),
                None if name.unit == "1" => String::new(),
                None => name.unit.clone(),
            };
            h_flex()
                .id(("name", number))
                .debug_selector({
                    let own = own.clone();
                    move || format!("offer-{own}")
                })
                .px_2()
                .h(px(22.0))
                .gap_2()
                .cursor_pointer()
                .hover(|own| own.bg(hover))
                .child(div().flex_1().min_w_0().truncate().child(name.name.clone()))
                .child(div().flex_none().text_xs().text_color(soft).child(value))
                .on_click(cx.listener(move |view, _, window, cx| {
                    input.update(cx, |field, cx| field.set_value(own.clone(), window, cx));
                    view.picking = None;
                    view.changed(cx);
                }))
        };
        let rows: Vec<_> = all.iter().take(MOST).enumerate().map(row).collect();
        let list = v_flex()
            .py_1()
            .border_1()
            .border_color(cx.theme().border)
            .rounded(cx.theme().radius)
            .children(rows)
            .when(more > 0, |own| {
                own.child(
                    Self::note(format!("And {more} more. Write a part of the name."), cx).px_2(),
                )
            });
        Some(list.into_any_element())
    }

    /// A menu with one choice.
    fn menu(
        id: ElementId,
        now: impl Into<SharedString>,
        all: Vec<SharedString>,
        cx: &mut Context<Self>,
        act: impl Fn(&mut Self, usize) + 'static,
    ) -> AnyElement {
        let (view, now, act) = (cx.weak_entity(), now.into(), Rc::new(act));
        Button::new(id)
            .small()
            .label(now.clone())
            .dropdown_caret(true)
            .dropdown_menu(move |menu, _, _| {
                all.iter().enumerate().fold(menu, |menu, (number, own)| {
                    let (view, act) = (view.clone(), act.clone());
                    let item = PopupMenuItem::new(own.clone()).checked(*own == now);
                    menu.item(item.on_click(move |_, _, cx| {
                        let _ = view.update(cx, |own, cx| {
                            act(own, number);
                            own.changed(cx);
                        });
                    }))
                })
            })
            .into_any_element()
    }

    fn remove(line: Line, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        Button::new(line.id("remove"))
            .ghost()
            .xsmall()
            .icon(IconName::Close)
            .tooltip("Leave this line out")
            .accessibility_label("Leave this line out")
            .on_click(cx.listener(move |own, _, _, cx| {
                match line {
                    Line::Vary(number) => drop(own.problem.vary.remove(number)),
                    Line::Goal(number) => drop(own.problem.goals.remove(number)),
                    Line::Limit(number) => drop(own.problem.limits.remove(number)),
                    Line::Case(number) => drop(own.problem.cases.remove(number)),
                }
                own.changed(cx);
            }))
    }

    /// A line with what is wrong about it.
    fn line(&self, line: Line, rows: Vec<AnyElement>, cx: &mut Context<Self>) -> AnyElement {
        let (list, number) = match line {
            Line::Vary(own) => (&self.checks.vary, own),
            Line::Goal(own) => (&self.checks.goals, own),
            Line::Limit(own) => (&self.checks.limits, own),
            Line::Case(own) => (&self.checks.cases, own),
        };
        // While somebody chooses a name, the line is not finished.
        let open = self.offers.borrow().as_ref().is_some_and(|own| own.0 == line);
        let wrong = list.get(number).cloned().flatten().filter(|_| !open);
        let danger = cx.theme().danger;
        h_flex()
            .items_start()
            .gap_1()
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .pl_2()
                    .border_l_2()
                    .border_color(if wrong.is_some() { danger } else { cx.theme().border })
                    .children(rows)
                    .children(wrong.map(|own| div().text_xs().text_color(danger).child(own))),
            )
            .child(Self::remove(line, cx))
            .into_any_element()
    }

    /// A text of a file that no fields can show.
    fn other(own: &Field, title: &'static str, cx: &Context<Self>) -> Vec<AnyElement> {
        vec![
            Input::new(&own.input).small().aria_label(title).into_any_element(),
            Self::soft("This line is as in the file.", cx),
        ]
    }

    fn words(text: &'static str) -> gpui::Div {
        div().flex_none().child(text)
    }

    /// The unit that a number without one has.
    fn unit_note(unit: Option<String>, cx: &Context<Self>) -> Option<AnyElement> {
        let unit = unit.filter(|own| own != "1")?;
        Some(Self::note(unit, cx).flex_none().into_any_element())
    }

    fn choice(&self, number: usize, cx: &mut Context<Self>) -> AnyElement {
        let line = Line::Vary(number);
        let Some(own) = self.problem.vary.get(number) else { return div().into_any_element() };
        let written = |own: &Field| own.input.read(cx).value().to_string();
        let rows = match own {
            Choice::Other(own) => Self::other(own, "What can change", cx),
            Choice::Parts(own) => {
                let (name, parts) = parts(own);
                vec![
                    div()
                        .child(format!("{name}: one of the parts {}", parts.join(", ")))
                        .into_any_element(),
                    Self::soft(
                        "Parts with several values are written in a file with the question.",
                        cx,
                    ),
                ]
            }
            Choice::Values { name, values, low, high, list, from } => {
                let known = self.names.find(written(name).trim()).cloned();
                let unit = own.unit(written, known.as_ref().map(|own| &*own.unit));
                let titles = Values::ALL.map(|own| own.title().into()).to_vec();
                let kinds =
                    Self::menu(line.id("values"), values.title(), titles, cx, move |own, kind| {
                        if let Some(Choice::Values { values, .. }) =
                            own.problem.vary.get_mut(number)
                        {
                            *values = Values::ALL[kind];
                        }
                    });
                let first =
                    h_flex().gap_2().child(Self::name(name, "Name of a parameter")).child(kinds);
                let second = h_flex().gap_2();
                let second = if *values == Values::List {
                    second.child(Self::value(list, "Values with commas between them"))
                } else {
                    second
                        .child(Self::value(low, "Lowest value"))
                        .child(Self::words("to"))
                        .child(Self::value(high, "Highest value"))
                };
                let second = second
                    .children(Self::unit_note(unit, cx))
                    .child(Self::words("start at"))
                    .child(Self::value(from, "Where the search starts, or nothing"));
                let now = known.map(|own| {
                    let value = own.value.map(|_| quantity(own.value, &own.unit));
                    let value = value.map(|own| format!("{own} in the model now."));
                    let built = own.built.then_some(
                        "It decides the shape of the model, so it needs whole numbers or a list.",
                    );
                    let own = value.into_iter().chain(built.map(str::to_owned));
                    Self::soft(own.collect::<Vec<_>>().join(" "), cx)
                });
                let mut rows = vec![first.into_any_element()];
                rows.extend(self.offered(line, name, Offer::Given, cx));
                rows.push(second.into_any_element());
                rows.extend(now);
                rows
            }
        };
        self.line(line, rows, cx)
    }

    /// The menu for the kind of a measure, and its fields.
    fn measure(
        &self,
        line: Line,
        own: &Measure<Field>,
        cx: &mut Context<Self>,
    ) -> (AnyElement, AnyElement, Option<AnyElement>) {
        let titles = Kind::ALL.map(|own| own.title().into()).to_vec();
        let kinds = Self::menu(line.id("kind"), own.kind.title(), titles, cx, move |own, kind| {
            let measure = match line {
                Line::Goal(number) => match own.problem.goals.get_mut(number) {
                    Some(Goal::Measured { measure, .. }) => measure,
                    _ => return,
                },
                Line::Limit(number) => match own.problem.limits.get_mut(number) {
                    Some(Limit::Measured { measure, .. }) => measure,
                    _ => return,
                },
                _ => return,
            };
            measure.kind = Kind::ALL[kind];
        });
        let name = own.name.input.read(cx).value().trim().to_owned();
        let level = own.kind.is_time().then(|| {
            h_flex()
                .flex_1()
                .gap_2()
                .child(Self::words("the value"))
                .child(Self::value(&own.level, "The value to reach"))
                .children(Self::unit_note(self.unit(&name), cx))
        });
        let fields = h_flex()
            .gap_2()
            .flex_wrap()
            .child(Self::name(&own.name, "Name of a variable"))
            .children(level);
        (kinds, fields.into_any_element(), self.offered(line, &own.name, Offer::All, cx))
    }

    /// The menu for the cases that count, if there are some.
    fn over(&self, line: Line, own: &Over, cx: &mut Context<Self>) -> Option<AnyElement> {
        let names = self.texts(cx).names();
        if names.is_empty() && *own == Over::All {
            return None;
        }
        let is_goal = matches!(line, Line::Goal(_));
        let title = move |own: &Over| match own {
            Over::All if is_goal => "in the worst case".to_owned(),
            Over::All => "in all cases".to_owned(),
            Over::Mean => "on average".to_owned(),
            Over::Case(name) => format!("in {name}"),
        };
        let mut all = vec![Over::All];
        all.extend(is_goal.then_some(Over::Mean));
        all.extend(names.into_iter().map(Over::Case));
        let titles = all.iter().map(|own| title(own).into()).collect();
        Some(Self::menu(line.id("over"), title(own), titles, cx, move |own, number| {
            let wanted = all[number].clone();
            match line {
                Line::Goal(at) => {
                    if let Some(Goal::Measured { over, .. }) = own.problem.goals.get_mut(at) {
                        *over = wanted;
                    }
                }
                Line::Limit(at) => {
                    if let Some(Limit::Measured { over, .. }) = own.problem.limits.get_mut(at) {
                        *over = wanted;
                    }
                }
                _ => {}
            }
        }))
    }

    fn goal(&self, number: usize, cx: &mut Context<Self>) -> AnyElement {
        let line = Line::Goal(number);
        let rows = match self.problem.goals.get(number) {
            None => return div().into_any_element(),
            Some(Goal::Other(own)) => Self::other(own, "Goal", cx),
            Some(Goal::Measured { largest, measure, over }) => {
                let ways = ["smallest", "largest"];
                let way = Self::menu(
                    line.id("way"),
                    ways[usize::from(*largest)],
                    ways.map(Into::into).to_vec(),
                    cx,
                    move |own, way| {
                        if let Some(Goal::Measured { largest, .. }) =
                            own.problem.goals.get_mut(number)
                        {
                            *largest = way == 1;
                        }
                    },
                );
                let (kinds, fields, offered) = self.measure(line, measure, cx);
                let over = self.over(line, over, cx);
                let first = h_flex().gap_2().flex_wrap().child(way).child(kinds).children(over);
                let mut rows = vec![first.into_any_element(), fields];
                rows.extend(offered);
                rows
            }
        };
        self.line(line, rows, cx)
    }

    fn limit(&self, number: usize, cx: &mut Context<Self>) -> AnyElement {
        let line = Line::Limit(number);
        let rows = match self.problem.limits.get(number) {
            None => return div().into_any_element(),
            Some(Limit::Other(own)) => Self::other(own, "Limit", cx),
            Some(Limit::Measured { measure, sign, low, high, within, over }) => {
                let titles = Sign::ALL.map(|own| own.title().into()).to_vec();
                let signs =
                    Self::menu(line.id("sign"), sign.title(), titles, cx, move |own, kind| {
                        if let Some(Limit::Measured { sign, .. }) =
                            own.problem.limits.get_mut(number)
                        {
                            *sign = Sign::ALL[kind];
                        }
                    });
                let (kinds, fields, offered) = self.measure(line, measure, cx);
                let over = self.over(line, over, cx);
                let unit = self
                    .unit(measure.name.input.read(cx).value().trim())
                    .map(|own| measure.kind.unit(&own));
                let last = if *sign == Sign::Between { high } else { low };
                let unit = usual(&last.input.read(cx).value(), unit.as_deref());
                let last = h_flex()
                    .gap_2()
                    .flex_wrap()
                    .child(signs)
                    .child(Self::value(low, "Value of the limit"));
                let last = if *sign == Sign::Between {
                    last.child(Self::words("and")).child(Self::value(high, "Highest value"))
                } else {
                    last
                };
                let last = last
                    .children(Self::unit_note(unit, cx))
                    .child(Self::words("within"))
                    .child(Self::value(within, "How far it may be beyond, or nothing"));
                let first = h_flex().gap_2().flex_wrap().child(kinds).children(over);
                let mut rows = vec![first.into_any_element(), fields];
                rows.extend(offered);
                rows.push(last.into_any_element());
                rows
            }
        };
        self.line(line, rows, cx)
    }

    fn case(&self, number: usize, cx: &mut Context<Self>) -> AnyElement {
        let line = Line::Case(number);
        let rows = match self.problem.cases.get(number) {
            None => return div().into_any_element(),
            Some(Case::Other(own)) => Self::other(own, "Case", cx),
            Some(Case::Values { name, values }) => {
                let more = Button::new(line.id("more"))
                    .ghost()
                    .xsmall()
                    .icon(IconName::Plus)
                    .label("Value")
                    .tooltip("Another parameter or input that this case gives a value")
                    .on_click(cx.listener(move |own, _, window, cx| {
                        own.add(
                            |problem, make| {
                                let (name, value) = (make(), make());
                                let id = name.input.entity_id();
                                if let Some(Case::Values { values, .. }) =
                                    problem.cases.get_mut(number)
                                {
                                    values.push((name, value));
                                }
                                id
                            },
                            window,
                            cx,
                        );
                    }));
                let first =
                    h_flex().gap_2().child(Self::name(name, "Name of the case")).child(more);
                let mut rows = vec![first.into_any_element()];
                for (place, (name, value)) in values.iter().enumerate() {
                    let unit = self.unit(name.input.read(cx).value().trim());
                    let remove = Button::new(line.id(&format!("remove-{place}")))
                        .ghost()
                        .xsmall()
                        .icon(IconName::Minus)
                        .accessibility_label("Leave this value out")
                        .on_click(cx.listener(move |own, _, _, cx| {
                            if let Some(Case::Values { values, .. }) =
                                own.problem.cases.get_mut(number)
                            {
                                values.remove(place);
                            }
                            own.changed(cx);
                        }));
                    let row = h_flex()
                        .gap_2()
                        .child(Self::name(name, "Name of a parameter or an input"))
                        .child(Self::words("="))
                        .child(Self::value(value, "Value in this case"))
                        .children(Self::unit_note(unit, cx))
                        .child(remove);
                    rows.push(row.into_any_element());
                    rows.extend(self.offered(line, name, Offer::Given, cx));
                }
                rows
            }
        };
        self.line(line, rows, cx)
    }

    /// A title with the button for another line, and what it is about.
    fn list(
        id: &'static str,
        [title, more, about]: [&'static str; 3],
        rows: Vec<AnyElement>,
        cx: &mut Context<Self>,
        act: fn(&mut Self, &mut Window, &mut Context<Self>),
    ) -> AnyElement {
        let is_empty = rows.is_empty();
        v_flex()
            .gap_2()
            .child(
                h_flex()
                    .pt_2()
                    .justify_between()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
                    .child(
                        Button::new(id)
                            .xsmall()
                            .icon(IconName::Plus)
                            .label(more)
                            .on_click(cx.listener(move |own, _, window, cx| act(own, window, cx))),
                    ),
            )
            .when(is_empty, |own| own.child(Self::note(about, cx)))
            .children(rows)
            .into_any_element()
    }

    pub(super) fn add_choice(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.add(
            |problem, make| {
                let name = make();
                let id = name.input.entity_id();
                let values = Values::default();
                let (low, high, list, from) = (make(), make(), make(), make());
                problem.vary.push(Choice::Values { name, values, low, high, list, from });
                id
            },
            window,
            cx,
        );
    }

    pub(super) fn add_goal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.add(
            |problem, make| {
                let measure = Measure { kind: Kind::End, name: make(), level: make() };
                let id = measure.name.input.entity_id();
                problem.goals.push(Goal::Measured { largest: false, measure, over: Over::All });
                id
            },
            window,
            cx,
        );
    }

    pub(super) fn add_limit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.add(
            |problem, make| {
                let measure = Measure { kind: Kind::Largest, name: make(), level: make() };
                let id = measure.name.input.entity_id();
                let (low, high, within) = (make(), make(), make());
                let (sign, over) = (Sign::default(), Over::All);
                problem.limits.push(Limit::Measured { measure, sign, low, high, within, over });
                id
            },
            window,
            cx,
        );
    }

    pub(super) fn add_case(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.add(
            |problem, make| {
                let name = make();
                let id = name.input.entity_id();
                problem.cases.push(Case::Values { name, values: vec![(make(), make())] });
                id
            },
            window,
            cx,
        );
    }

    /// All lines of the question.
    pub(super) fn question(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        self.offers.replace(None);
        let own = &self.problem;
        let counts = [own.vary.len(), own.goals.len(), own.limits.len(), own.cases.len()];
        let [vary, goals, limits, cases] = counts;
        let vary = (0..vary).map(|own| self.choice(own, cx)).collect();
        let goals = (0..goals).map(|own| self.goal(own, cx)).collect();
        let limits = (0..limits).map(|own| self.limit(own, cx)).collect();
        let cases = (0..cases).map(|own| self.case(own, cx)).collect();
        vec![
            Self::list(
                "add-choice",
                [
                    "What may change",
                    "Parameter",
                    "Parameters or inputs with the values that they may have.",
                ],
                vary,
                cx,
                Self::add_choice,
            ),
            Self::list(
                "add-goal",
                [
                    "Goals",
                    "Goal",
                    "What should be as small or as large as possible. With two goals, you get a curve of compromises.",
                ],
                goals,
                cx,
                Self::add_goal,
            ),
            Self::list(
                "add-limit",
                ["Limits", "Limit", "What must hold, such as the highest value of a variable."],
                limits,
                cx,
                Self::add_limit,
            ),
            Self::list(
                "add-case",
                [
                    "Cases",
                    "Case",
                    "Situations in which the design has to work, such as a heavy load. Without one, the model is as in the text.",
                ],
                cases,
                cx,
                Self::add_case,
            ),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::rank;

    #[test]
    fn names_that_begin_like_the_search_come_first() {
        let mut all = ["gear.motor.R", "motor.R", "R", "Roll", "gear.x"];
        all.sort_by_key(|own| rank(own, "r").unwrap_or((true, 9)));
        assert_eq!(all, ["R", "Roll", "motor.R", "gear.x", "gear.motor.R"]);
        assert_eq!((rank("gear.motor.R", "motor gear"), rank("x", "r")), (Some((true, 2)), None));
    }
}
