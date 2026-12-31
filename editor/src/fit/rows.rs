//! The question as lines with fields: uncertain parameters, and tables with what their
//! columns are.

use gpui::{
    AnyElement, Context, ElementId, FontWeight, IntoElement, SharedString, div, prelude::*, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::Input;
use gpui_component::{ActiveTheme as _, Selectable as _, Sizable as _, h_flex, v_flex};
use gpui_kit_assets::IconName;
use serde_json::{Value, json};

use super::answer::{Column, Table};
use super::question::Use;
use super::{COLUMNS, Field, FitView, PASTED, Sheet, Wish, pressed};
use crate::design::{Known, quantity};
use crate::form::{self, note};
use crate::results::number;

/// The most lines at the top of a table that can have the names.
const LINES: usize = 12;

/// Where a line is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Line {
    Vary(usize),
    Column(usize, usize),
}

fn id(what: &str, trial: usize, own: usize) -> ElementId {
    SharedString::from(format!("fit-{what}-{trial}-{own}")).into()
}

/// The variable or input that the name of a column looks like, or the time.
pub(super) fn proposed(column: &Column, all: &[Known]) -> Option<String> {
    let title = column.name.to_lowercase();
    let word = title.split(|own: char| !own.is_alphanumeric()).find(|own| !own.is_empty());
    let word = word.unwrap_or_default();
    let is_time = ["t", "time", "zeit", "temps", "tiempo"].contains(&word);
    if column.kind == "clock" || is_time && all.iter().all(|own| own.name != column.name) {
        return Some("time".to_owned());
    }
    let is_it = |own: &&Known| {
        let name = own.name.to_lowercase();
        name == title || name.rsplit('.').next().is_some_and(|own| own == title || own == word)
    };
    let found = all.iter().filter(is_it).min_by_key(|own| own.name.matches('.').count());
    found.map(|own| own.name.clone())
}

impl FitView {
    fn input(own: &Field, title: &'static str, hint: Option<&str>, wide: f32) -> gpui::Div {
        // A hint is drawn by the field only if it is empty.
        let input = Input::new(&own.input).small().aria_label(title);
        let input = match hint {
            Some(hint) => input.suffix(div().text_xs().opacity(0.7).child(hint.to_owned())),
            None => input,
        };
        div().flex_1().min_w(px(wide)).child(input)
    }

    fn words(text: impl Into<SharedString>) -> gpui::Div {
        div().flex_none().child(text.into())
    }

    /// The names for a field, if somebody writes there.
    fn offered(
        &self,
        line: Line,
        own: &Field,
        all: &[Known],
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.picking != Some(own.input.entity_id()) {
            return None;
        }
        let search = own.input.read(cx).value().trim().to_owned();
        let all = form::fitting(all, &search);
        // Without a letter, the key does not choose what nobody asked for.
        let first = all.first()?.name.clone();
        self.offers.replace(Some((line, (!search.is_empty()).then_some(first))));
        Some(form::offers(&all, &own.input, cx, |view, cx| {
            view.picking = None;
            view.changed(cx);
        }))
    }

    /// What is wrong with a line, unless somebody still chooses a name there.
    fn wrong(&self, line: Line, why: Option<String>, cx: &Context<Self>) -> Option<AnyElement> {
        let open = self.offers.borrow().as_ref().is_some_and(|own| own.0 == line);
        let danger = cx.theme().danger;
        let why = why.filter(|_| !open)?;
        Some(div().text_xs().text_color(danger).child(why).into_any_element())
    }

    /// A small button that puts a proposal into a field.
    fn proposal(
        id: ElementId,
        own: &Field,
        text: String,
        about: &'static str,
        cx: &mut Context<Self>,
    ) -> Button {
        let input = own.input.clone();
        Button::new(id).outline().xsmall().label(format!("{text}?")).tooltip(about).on_click(
            pressed(
                cx,
                Box::new(move |view, window, cx| {
                    input.update(cx, |own, cx| own.set_value(text.clone(), window, cx));
                    view.picking = None;
                    view.changed(cx);
                }),
            ),
        )
    }

    fn unknown(&self, number: usize, why: Option<String>, cx: &mut Context<Self>) -> AnyElement {
        let line = Line::Vary(number);
        let Some(own) = self.vary.get(number) else { return div().into_any_element() };
        let name = own.name.input.read(cx).value().trim().to_owned();
        let known = self.names.parameters.iter().find(|own| own.name == name);
        let unit = known.map(|own| own.unit.clone()).filter(|own| own != "1");
        let now = known.and_then(|own| own.value.map(|_| quantity(own.value, &own.unit)));
        let now = now.map(|own| note(format!("{own} in the model now"), cx).flex_none());
        let free: Vec<Known> =
            self.names.parameters.iter().filter(|own| !own.built).cloned().collect();
        let remove = Button::new(id("remove", 0, number))
            .ghost()
            .xsmall()
            .icon(IconName::Close)
            .accessibility_label("Leave this parameter out")
            .on_click(pressed(
                cx,
                Box::new(move |own, _, cx| {
                    own.vary.remove(number);
                    own.changed(cx);
                }),
            ));
        let first = h_flex()
            .gap_2()
            .child(Self::input(&own.name, "Name of a parameter", None, 110.0))
            .children(now)
            .child(remove);
        let second = h_flex()
            .gap_2()
            .child(Self::input(&own.low, "Lowest value, or nothing", None, 56.0))
            .child(Self::words("to"))
            .child(Self::input(&own.high, "Highest value, or nothing", None, 56.0))
            .children(unit.map(|own| note(own, cx).flex_none()))
            .child(Self::words("start at"))
            .child(Self::input(&own.from, "Where the search starts, or nothing", None, 56.0));
        let offered = self.offered(line, &own.name, &free, cx);
        let wrong = self.wrong(line, why, cx);
        v_flex()
            .gap_1()
            .pl_2()
            .border_l_2()
            .border_color(if wrong.is_some() { cx.theme().danger } else { cx.theme().border })
            .child(first)
            .children(offered)
            .child(second)
            .children(wrong)
            .into_any_element()
    }

    /// A menu for something about how a table is read. `None` leaves it to the engine.
    fn reading(
        &self,
        (trial, choice): (usize, &'static str),
        (table, found): (&Table, &str),
        all: &[(&str, Value)],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let given = self.trials.get(trial).and_then(|own| own.own.reading.get(choice));
        let is_asked = table.questions.iter().any(|own| own.choice == choice);
        let found = match (&table.trouble, is_asked) {
            (Some(_), _) => "not known".to_owned(),
            (None, true) => "asked below".to_owned(),
            (None, false) => format!("as found: {found}"),
        };
        let mut titles = vec![SharedString::from(found)];
        titles.extend(all.iter().map(|own| own.0.to_owned().into()));
        let now = given.map_or(titles[0].clone(), |given| {
            let known = all.iter().find(|own| {
                own.1 == *given || own.1.as_str() == given.as_str() && given.is_string()
            });
            known.map_or_else(|| given.to_string(), |own| own.0.to_owned()).into()
        });
        let values: Vec<Value> = all.iter().map(|own| own.1.clone()).collect();
        let name = SharedString::from(format!("fit-{choice}-{trial}"));
        form::menu(name.into(), now, titles, cx, move |own, number, _, cx| {
            let value = number.checked_sub(1).and_then(|own| values.get(own)).cloned();
            own.answer_reading(trial, choice, value, cx);
        })
    }

    /// Says how a table is read.
    pub(super) fn answer_reading(
        &mut self,
        trial: usize,
        choice: &str,
        value: Option<Value>,
        cx: &mut Context<Self>,
    ) {
        let Some(own) = self.trials.get_mut(trial) else { return };
        match value {
            Some(value) => drop(own.own.reading.insert(choice.to_owned(), value)),
            None => drop(own.own.reading.remove(choice)),
        }
        self.changed(cx);
    }

    /// How the table was understood, with menus to change it.
    fn understood(&self, trial: usize, table: &Table, cx: &mut Context<Self>) -> AnyElement {
        let separators = [
            ("semicolon", json!(";")),
            ("comma", json!(",")),
            ("tab", json!("tab")),
            ("spaces", json!("space")),
            ("bar", json!("|")),
        ];
        let found = |own: &str| {
            let known = separators.iter().find(|all| all.1 == own);
            known.map_or(own.to_owned(), |own| own.0.to_owned())
        };
        let separator =
            self.reading((trial, "separator"), (table, &found(&table.separator)), &separators, cx);
        let decimals = [("point", json!(".")), ("comma", json!(","))];
        let found = if table.decimal == "," { "comma" } else { "point" };
        let decimal = self.reading((trial, "decimal"), (table, found), &decimals, cx);
        let last = table.names_line.max(table.first_line).unwrap_or(1).min(LINES);
        let lines: Vec<String> = (1..=last).map(|own| format!("in line {own}")).collect();
        let mut names = vec![("none", json!(0))];
        names.extend(lines.iter().zip(1..).map(|(own, line)| (&**own, json!(line))));
        let found = table.names_line.map_or("none".to_owned(), |own| format!("in line {own}"));
        let names = self.reading((trial, "names"), (table, &found), &names, cx);
        let one = |title: &'static str, own: AnyElement| {
            h_flex().gap_1().child(note(title, cx)).child(own)
        };
        // Dates and times of the clock have no menu, since most tables have none.
        let given = self.trials.get(trial).map(|own| &own.own.reading);
        let mut others = Vec::new();
        for (number, choice) in ["dates", "clock"].into_iter().enumerate() {
            let Some(value) = given.and_then(|own| own.get(choice)?.as_str()) else { continue };
            let own = Button::new(id("reading", trial, number))
                .xsmall()
                .icon(IconName::Close)
                .label(format!("{choice}: {value}"))
                .tooltip("Take this answer back")
                .on_click(pressed(
                    cx,
                    Box::new(move |own, _, cx| {
                        own.answer_reading(trial, choice, None, cx);
                    }),
                ));
            others.push(own);
        }
        let all =
            [("Columns end with", separator), ("Decimals begin with", decimal), ("Names", names)];
        h_flex()
            .gap_x_3()
            .gap_y_1()
            .flex_wrap()
            .children(all.map(|(title, own)| one(title, own)))
            .children(others)
            .into_any_element()
    }

    /// Questions about what has two meanings, with buttons for the answers.
    fn questions(trial: usize, table: &Table, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut all = Vec::new();
        for (number, own) in table.questions.iter().enumerate() {
            let buttons = own.answers.iter().enumerate().map(|(k, text)| {
                let (choice, value) = (own.choice.clone(), text.clone());
                let shown = match &**text {
                    "," => "comma",
                    "." => "point",
                    own => own,
                };
                Button::new(id("answer", trial, 100 * number + k))
                    .xsmall()
                    .label(format!("{}: {shown}", own.choice))
                    .on_click(pressed(
                        cx,
                        Box::new(move |view, _, cx| {
                            view.answer_reading(trial, &choice, Some(json!(value)), cx);
                        }),
                    ))
            });
            let row = h_flex().gap_2().flex_wrap().children(buttons.collect::<Vec<_>>());
            let own = v_flex()
                .gap_1()
                .p_2()
                .rounded(cx.theme().radius)
                .bg(cx.theme().secondary)
                .child(div().child(own.message.clone()))
                .child(row);
            all.push(own.into_any_element());
        }
        all
    }

    /// What a column has, in a few words.
    fn contents(own: &Column) -> String {
        let shown = own.shown.first().map_or("", String::as_str);
        let mut text = match (&*own.kind, own.lowest, own.highest) {
            ("clock", ..) => format!("times from {shown}"),
            ("empty", ..) => "empty".to_owned(),
            (_, Some(low), Some(high)) => format!("{} to {}", number(low), number(high)),
            _ => format!("text, such as {shown}"),
        };
        for (count, what) in [(own.missing, "missing"), (own.unreadable, "cannot be read")] {
            if count > 0 {
                text = format!("{text}, {count} {what}");
            }
        }
        text
    }

    /// A column with what it is.
    fn column(
        &self,
        (trial, number): (usize, usize),
        (column, own): (&Column, &Use<Field>),
        (names, why): (&[Known], Option<String>),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let line = Line::Column(trial, number);
        let name = own.name.input.read(cx).value().trim().to_owned();
        let unit = own.unit.input.read(cx).value().trim().to_owned();
        let head = h_flex()
            .gap_2()
            .child(div().truncate().font_weight(FontWeight::MEDIUM).child(column.title.clone()))
            .child(note(Self::contents(column), cx).flex_none());
        let guess = proposed(column, names).filter(|_| name.is_empty()).map(|text| {
            let about = "The name of the column looks like this. Press to use it.";
            Self::proposal(id("guess", trial, number), &own.name, text, about, cx)
        });
        let stated = column.unit.as_deref().filter(|_| column.unit_is_stated && unit.is_empty());
        let maybe = column.unit.clone().filter(|_| !column.unit_is_stated && unit.is_empty());
        let maybe = maybe.filter(|_| !name.is_empty() && column.kind != "clock").map(|text| {
            let about = "The name of the column ends like this unit. Press if it is the unit.";
            Self::proposal(id("unit", trial, number), &own.unit, text, about, cx)
        });
        let is_input = self.names.inputs.iter().any(|own| own.name == name);
        let fields = h_flex()
            .gap_2()
            .flex_wrap()
            .child(Self::words("is"))
            .child(Self::input(&own.name, "Variable, input or time of this column", None, 110.0))
            .children(guess);
        let fields = if name.is_empty() {
            fields
        } else {
            fields
                .child(Self::words("in"))
                .child(Self::input(&own.unit, "Unit of the column", stated, 60.0).max_w(px(110.0)))
                .children(maybe)
                .when(name != "time" && !is_input, |row| {
                    row.child(Self::words("+-")).child(
                        Self::input(&own.deviation, "How large errors are, or nothing", None, 56.0)
                            .max_w(px(90.0)),
                    )
                })
        };
        let offered = self.offered(line, &own.name, names, cx);
        let wrong = self.wrong(line, why, cx);
        let border = match (&wrong, name.is_empty()) {
            (Some(_), _) => cx.theme().danger,
            (None, true) => cx.theme().border,
            (None, false) => cx.theme().primary,
        };
        v_flex()
            .gap_1()
            .pl_2()
            .border_l_2()
            .border_color(border)
            .child(head)
            .child(fields)
            .children(offered)
            .children(wrong)
            .into_any_element()
    }

    /// Fields for spans, values and texts that are gaps: all of them, or those with a text
    /// and the one where somebody writes.
    fn details(&self, number: usize, cx: &gpui::App) -> Vec<AnyElement> {
        let Some(sheet) = self.trials.get(number) else { return Vec::new() };
        let own = &sheet.own;
        let all = [
            ("Run begins at", &own.start, "a time of the table, or first"),
            ("Only check", &own.check, "8 .. 10 min; 20 min .."),
            ("Leave out", &own.leave_out, "0 .. 1 s; 5 .. 6 s"),
            ("Values here", &own.set, "start = 43 degC; load = 5 kg"),
            ("Gaps are", &own.missing, "-999; none"),
        ];
        let row = |(title, own, hint): (&'static str, &Field, &'static str)| {
            let is_empty = own.input.read(cx).value().is_empty();
            if is_empty && !sheet.more && self.picking != Some(own.input.entity_id()) {
                return None;
            }
            let field = Self::input(own, title, is_empty.then_some(hint), 100.0);
            let title = div().flex_none().w(px(96.0)).child(title);
            Some(h_flex().gap_2().child(title).child(field).into_any_element())
        };
        all.into_iter().filter_map(row).collect()
    }

    /// The name of a table, what it is for, and what can be done with it.
    fn heading(&self, number: usize, sheet: &Sheet, cx: &mut Context<Self>) -> AnyElement {
        let own = &sheet.own;
        let purposes: Vec<SharedString> = vec!["for the fit".into(), "only for checking".into()];
        let now: SharedString = purposes[usize::from(own.only_checks)].clone();
        let purpose =
            form::menu(id("use", number, 0), now, purposes, cx, move |own, way, _, cx| {
                if let Some(own) = own.trials.get_mut(number) {
                    own.own.only_checks = way == 1;
                }
                own.changed(cx);
            });
        let more = Button::new(id("more", number, 0))
            .ghost()
            .xsmall()
            .label("Spans and values")
            .selected(sheet.more)
            .tooltip(
                "When the run begins, what is left out or only checks, and values of this trial",
            )
            .on_click(pressed(
                cx,
                Box::new(move |own, _, cx| {
                    if let Some(own) = own.trials.get_mut(number) {
                        own.more = !own.more;
                    }
                    cx.notify();
                }),
            ));
        let remove = Button::new(id("close", number, 0))
            .ghost()
            .xsmall()
            .icon(IconName::Close)
            .accessibility_label("Leave this table out")
            .on_click(pressed(cx, Box::new(move |own, _, cx| own.remove_trial(number, cx))));
        let name =
            own.name.as_ref().map_or(own.file.clone(), |name| format!("{name}: {}", own.file));
        h_flex()
            .gap_2()
            .flex_wrap()
            .child(div().font_weight(FontWeight::SEMIBOLD).child(name))
            .child(purpose)
            .child(more)
            .children(own.file.starts_with(PASTED).then(|| self.keep(&own.file, cx)).flatten())
            .child(remove)
            .into_any_element()
    }

    fn trial(
        &self,
        number: usize,
        (columns, rest): (Vec<Option<String>>, Option<String>),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(sheet) = self.trials.get(number) else { return div().into_any_element() };
        let own = &sheet.own;
        let mut all = vec![self.heading(number, sheet, cx)];
        let danger = cx.theme().danger;
        let bad = |text: String| div().text_color(danger).child(text).into_any_element();
        all.extend(self.details(number, cx));
        match &sheet.table {
            _ if !self.is_there(own) => {
                let open = Button::new(id("open", number, 0))
                    .xsmall()
                    .label("Open it")
                    .on_click(pressed(cx, Box::new(|_, _, cx| cx.emit(Wish::Choose))));
                let text = "This table is not open. The editor does not keep measurements.";
                all.push(h_flex().gap_2().flex_wrap().child(text).child(open).into_any_element());
            }
            None => all.push(note("Reading the table", cx).into_any_element()),
            Some(table) => {
                if let Some(why) = &table.trouble {
                    all.push(bad(why.clone()));
                }
                let rows = table.rows;
                if rows > 0 {
                    let text = format!("{rows} rows in {}", table.encoding);
                    all.push(note(text, cx).into_any_element());
                }
                all.push(self.understood(number, table, cx));
                all.extend(Self::questions(number, table, cx));
                let time = ("time".to_owned(), "s".to_owned());
                let mut names = vec![Known { name: time.0, unit: time.1, ..Known::default() }];
                names.extend(self.names.inputs.iter().chain(&self.names.variables).cloned());
                let both = table.columns.iter().zip(&own.columns).zip(columns);
                for (k, (both, why)) in both.enumerate() {
                    all.push(self.column((number, k), both, (&names, why), cx));
                }
                if table.columns.len() > COLUMNS {
                    let text = format!(
                        "The table has {} columns, and the editor shows {COLUMNS} of them.",
                        table.columns.len()
                    );
                    all.push(note(text, cx).into_any_element());
                }
                for own in &table.notes {
                    all.push(note(own.clone(), cx).into_any_element());
                }
            }
        }
        for (k, own) in own.others.iter().enumerate() {
            let remove = Button::new(id("other", number, k))
                .ghost()
                .xsmall()
                .icon(IconName::Close)
                .accessibility_label("Leave this line out")
                .on_click(pressed(cx, Box::new(move |own, _, cx| own.remove_other(number, k, cx))));
            let text = note(format!("As in the file: {own}"), cx);
            all.push(h_flex().gap_2().child(text).child(remove).into_any_element());
        }
        // Nobody has made a mistake yet if nobody has said anything.
        let is_new = own.others.is_empty()
            && own.columns.iter().all(|own| own.name.input.read(cx).value().is_empty());
        let hint = "Say what the columns are. A name with a question mark is a proposal: press it \
                    to use it.";
        all.extend(rest.map(
            |own| {
                if is_new { note(hint, cx).into_any_element() } else { bad(own) }
            },
        ));
        v_flex().gap_2().children(all).into_any_element()
    }

    /// A button that saves a table which is in no file.
    fn keep(&self, file: &str, cx: &mut Context<Self>) -> Option<Button> {
        let (name, bytes) = (file.to_owned(), self.tables.get(file)?.bytes().to_vec());
        let own = Button::new(SharedString::from(format!("fit-save-{file}")))
            .ghost()
            .xsmall()
            .label("Save the table")
            .tooltip("The command needs it as a file beside the question");
        Some(own.on_click(pressed(
            cx,
            Box::new(move |_, _, cx| {
                cx.emit(Wish::Table(name.clone(), bytes.clone()));
            }),
        )))
    }

    /// Leaves out a line of the question that is about no column that is shown.
    pub(super) fn remove_other(&mut self, trial: usize, number: usize, cx: &mut Context<Self>) {
        if let Some(own) = self.trials.get_mut(trial)
            && number < own.own.others.len()
        {
            own.own.others.remove(number);
            self.changed(cx);
        }
    }

    pub(super) fn remove_trial(&mut self, number: usize, cx: &mut Context<Self>) {
        if number >= self.trials.len() {
            return;
        }
        let own = self.trials.remove(number).own.file;
        if self.trials.iter().all(|other| other.own.file != own) {
            self.tables.remove(&own);
        }
        self.changed(cx);
    }

    /// What is wrong with the lines: for each parameter, and for each trial its columns
    /// and the rest. Lines that are not used are in no question.
    #[expect(clippy::type_complexity, reason = "two lists")]
    pub(super) fn mistakes(
        &self,
        cx: &gpui::App,
    ) -> (Vec<Option<String>>, Vec<(Vec<Option<String>>, Option<String>)>) {
        let is_used = |own: &Field| !own.input.read(cx).value().trim().is_empty();
        let mut found = self.checks.vary.iter().cloned();
        let mut next = |own: &Field| is_used(own).then(|| found.next().flatten()).flatten();
        let vary = self.vary.iter().map(|own| next(&own.name)).collect();
        let trials = self.trials.iter().enumerate().map(|(number, sheet)| {
            let checks = self.checks.trials.get(number).cloned().unwrap_or_default();
            let mut found = checks.columns.into_iter();
            let mut next = |own: &Field| is_used(own).then(|| found.next().flatten()).flatten();
            let columns = sheet.own.columns.iter().map(|own| next(&own.name)).collect();
            // What is wrong with a table is also said where it is shown.
            let is_known = sheet.table.as_ref().is_none_or(|own| own.trouble.is_some())
                || !self.is_there(&sheet.own);
            let others = found.flatten().next();
            (columns, others.or(checks.rest).filter(|_| !is_known))
        });
        (vary, trials.collect())
    }

    /// All lines of the question.
    pub(super) fn question(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        self.offers.replace(None);
        let (vary, trials) = self.mistakes(cx);
        let head = |text: &'static str| div().font_weight(FontWeight::SEMIBOLD).child(text);
        let mut all = Vec::new();
        for (number, own) in trials.into_iter().enumerate() {
            all.push(self.trial(number, own, cx));
        }
        let add = Button::new("fit-add")
            .xsmall()
            .icon(IconName::Plus)
            .label("Parameter")
            .on_click(pressed(cx, Box::new(FitView::add_unknown)));
        all.push(
            h_flex()
                .pt_2()
                .justify_between()
                .child(head("Uncertain parameters"))
                .child(add)
                .into_any_element(),
        );
        if vary.is_empty() {
            let text = "What the measurement shall tell, with the range in which each value is. \
                        Without a range, any value is allowed.";
            all.push(note(text, cx).into_any_element());
        }
        for (number, why) in vary.into_iter().enumerate() {
            all.push(self.unknown(number, why, cx));
        }
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_columns_propose_variables() {
        let all = ["cell.surface", "surface", "chamber", "t1.T"];
        let all = all.map(|own| Known { name: own.to_owned(), ..Known::default() });
        let own = |name: &str, kind: &str| {
            let own = Column { name: name.to_owned(), kind: kind.to_owned(), ..Column::default() };
            proposed(&own, &all)
        };
        assert_eq!(own("surface_degC", "numbers").as_deref(), Some("surface"));
        assert_eq!(own("Chamber", "numbers").as_deref(), Some("chamber"));
        assert_eq!(own("time_s", "numbers").as_deref(), Some("time"));
        assert_eq!(own("when", "clock").as_deref(), Some("time"));
        assert_eq!(own("noise", "numbers"), None);
    }
}
