//! What the text editor offers at a place: completion and documentation.

use std::cell::RefCell;
use std::rc::Rc;

use futures::FutureExt as _;
use futures::future::{LocalBoxFuture, Shared};
use gpui::{App, Result, Task, WeakEntity, Window, px};
use gpui_component::input::{
    CompletionMenuOptions, CompletionProvider, EditorState, HoverProvider, Rope, RopeExt as _,
    highlight_contains,
};
use lsp_types::{
    CompletionContext, CompletionItem, CompletionResponse, CompletionTextEdit,
    CompletionTriggerKind, Hover, HoverContents, MarkupContent, MarkupKind, Range as Lines,
    TextEdit,
};

use super::Document;
use crate::engine::{About, Message, Proposals, Question, Subject, read_answer};

/// Gives a text editor its help, which it asks for by itself.
pub fn attach(editor: &mut EditorState, document: &WeakEntity<Document>) {
    let help = editor.lsp_mut();
    help.completion_provider =
        Some(Rc::new(Completion { document: document.clone(), known: RefCell::default() }));
    help.hover_provider = Some(Rc::new(Documentation { document: document.clone() }));
    help.completion_menu = CompletionMenuOptions { max_width: px(420.0) };
    help.set_completion_highlighter(Rc::new(highlight_contains));
}

/// Asks the engine, unless the document is gone.
fn ask<A: serde::de::DeserializeOwned + 'static>(
    document: &WeakEntity<Document>,
    text: String,
    question: impl FnOnce(Subject) -> Question,
    cx: &mut App,
) -> Option<impl Future<Output = Option<A>> + 'static> {
    let document = document.upgrade().filter(|own| !own.read(cx).is_test())?;
    let question = question(Subject { text, ..document.read(cx).subject() });
    let helper = document.read(cx).helper.clone();
    let wanted = helper.update(cx, |own, cx| own.ask(question, cx));
    Some(async move { read_answer(&wanted.await.ok()?).ok() })
}

/// All proposals for a place, which arrive later.
type Found = Shared<LocalBoxFuture<'static, Option<Rc<Vec<CompletionItem>>>>>;

/// The proposals of the last word. They stay the same while somebody writes
/// it, so the menu follows each letter at once.
struct Known {
    before: String,
    after: String,
    items: Found,
}

struct Completion {
    document: WeakEntity<Document>,
    known: RefCell<Option<Known>>,
}

impl Completion {
    fn items(&self, text: &str, word: usize, at: usize, cx: &mut App) -> Option<Found> {
        let (before, after) = (&text[..word], &text[at..]);
        if let Some(own) = &*self.known.borrow()
            && own.before == before
            && own.after == after
            && !matches!(own.items.peek(), Some(None))
        {
            return Some(own.items.clone());
        }
        let question = |subject| Question::Complete { subject, at };
        let answer = ask::<Proposals>(&self.document, text.to_owned(), question, cx)?;
        let items = async move { Some(Rc::new(answer.await?.items)) }.boxed_local().shared();
        *self.known.borrow_mut() = Some(Known {
            before: before.to_owned(),
            after: after.to_owned(),
            items: items.clone(),
        });
        Some(items)
    }
}

impl CompletionProvider for Completion {
    fn completions(
        &self,
        text: &Rope,
        offset: usize,
        trigger: CompletionContext,
        _: &mut Window,
        cx: &mut App,
    ) -> Task<Result<CompletionResponse>> {
        let none = || Task::ready(Ok(CompletionResponse::Array(Vec::new())));
        let whole = text.to_string();
        let start = word_before(&whole[..offset]);
        let asked = trigger.trigger_kind == CompletionTriggerKind::INVOKED;
        if !asked && !is_wanted(&whole[..offset]) {
            return none();
        }
        let Some(items) = self.items(&whole, start, offset, cx) else { return none() };
        let word = whole[start..offset].to_owned();
        let lines = Lines::new(text.offset_to_position(start), text.offset_to_position(offset));
        let fit = move |items: &[CompletionItem]| {
            CompletionResponse::Array(fitting(items, &word, asked, lines))
        };
        // Without a pause, the menu does not disappear between two letters.
        if let Some(Some(items)) = items.peek() {
            return Task::ready(Ok(fit(items)));
        }
        cx.spawn(async move |_| Ok(fit(&items.await.unwrap_or_default())))
    }

    fn is_completion_trigger(&self, _: usize, new: &str, _: &mut App) -> bool {
        // One letter by a key. What is pasted needs no completion.
        let mut letters = new.chars();
        letters.next().is_some_and(|own| is_word(own) || own == '.') && letters.next().is_none()
    }
}

fn is_word(letter: char) -> bool {
    letter.is_ascii_alphanumeric() || letter == '_'
}

/// Where the word at the end of a text begins.
fn word_before(text: &str) -> usize {
    text.trim_end_matches(is_word).len()
}

/// Whether a menu helps after this text without being asked for: in a word and
/// after the point of a name, but not in a number.
fn is_wanted(text: &str) -> bool {
    let start = word_before(text);
    if start < text.len() {
        return !text[start..].starts_with(|own: char| own.is_ascii_digit());
    }
    let Some(before) = text.strip_suffix('.') else { return false };
    let name = &before[word_before(before)..];
    name.starts_with(|own: char| own.is_ascii_alphabetic()) || before.ends_with(')')
}

/// The proposals that have a word in them, first those that begin with it. Each
/// one replaces the word, which stands at `lines`.
///
/// A menu takes the key for a new line. So there is none after a word that is
/// complete, unless somebody has asked for it.
fn fitting(items: &[CompletionItem], word: &str, asked: bool, lines: Lines) -> Vec<CompletionItem> {
    if !asked && items.iter().any(|own| own.label == word) {
        return Vec::new();
    }
    let small = word.to_lowercase();
    let rank = |own: &CompletionItem| {
        let label = own.label.to_lowercase();
        if own.label.starts_with(word) {
            Some(0)
        } else if label.starts_with(&small) {
            Some(1)
        } else {
            label.contains(&small).then_some(2)
        }
    };
    let mut found: Vec<_> = items.iter().filter_map(|own| Some((rank(own)?, own))).collect();
    found.sort_by_key(|own| own.0);
    let replacing = |own: &CompletionItem| {
        let mut own = own.clone();
        let new = own.insert_text.take().unwrap_or_else(|| own.label.clone());
        own.text_edit = Some(CompletionTextEdit::Edit(TextEdit::new(lines, new)));
        own
    };
    found.into_iter().map(|own| replacing(own.1)).collect()
}

struct Documentation {
    document: WeakEntity<Document>,
}

impl HoverProvider for Documentation {
    fn hover(
        &self,
        text: &Rope,
        offset: usize,
        _: &mut Window,
        cx: &mut App,
    ) -> Task<Result<Option<Hover>>> {
        if text.char_at(offset).is_none_or(char::is_whitespace) {
            return Task::ready(Ok(None));
        }
        let question = |subject| Question::Describe { subject, at: offset };
        let Some(answer) = ask::<About>(&self.document, text.to_string(), question, cx) else {
            return Task::ready(Ok(None));
        };
        let text = text.clone();
        cx.spawn(async move |_| {
            let Some(About { span: Some((start, end)), text: Some(value) }) = answer.await else {
                return Ok(None);
            };
            let place = |at| text.offset_to_position(at);
            Ok(Some(Hover {
                contents: HoverContents::Markup(MarkupContent {
                    kind: MarkupKind::Markdown,
                    value,
                }),
                range: Some(Lines::new(place(start), place(end))),
            }))
        })
    }
}

/// A message in Markdown. Its text has names in backticks and is plain besides.
pub fn marked(message: &Message) -> String {
    let mut own = plain(&message.text);
    if let Some(help) = &message.help {
        own.push_str("\n\n");
        own.push_str(&plain(help));
    }
    own
}

fn plain(text: &str) -> String {
    let mut own = String::with_capacity(text.len());
    let mut code = false;
    for letter in text.chars() {
        if letter == '`' {
            code = !code;
        } else if !code && matches!(letter, '*' | '_' | '[' | ']' | '<' | '>' | '#' | '\\') {
            own.push('\\');
        }
        own.push(letter);
    }
    own
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menus_open_in_names_but_not_in_numbers() {
        for text in ["re", "a = foundation.", "x_1", "cell(2)."] {
            assert!(is_wanted(text), "{text}");
        }
        for text in ["", "{12", "{12.", "a ", "1e3", "a..", "'"] {
            assert!(!is_wanted(text), "{text}");
        }
    }

    #[test]
    fn proposals_replace_the_word_and_the_best_are_first() {
        let item = |label: &str, insert: Option<&str>| CompletionItem {
            label: label.to_owned(),
            insert_text: insert.map(str::to_owned),
            ..CompletionItem::default()
        };
        let items = [
            item("thermistor", None),
            item("Resistor", None),
            item("resistor", Some("resistor()")),
            item("diode", None),
        ];
        let labels = |word, asked| {
            let found = fitting(&items, word, asked, Lines::default());
            found.into_iter().map(|own| own.label).collect::<Vec<_>>()
        };
        assert_eq!(labels("is", false), ["thermistor", "Resistor", "resistor"]);
        assert_eq!(labels("res", false), ["resistor", "Resistor"]);
        // The key for a new line stays one behind a complete word.
        assert_eq!(labels("diode", false), [""; 0]);
        assert_eq!(labels("diode", true), ["diode"]);
        assert_eq!(labels("", false).len(), 4);
        let found = fitting(&items, "resi", false, Lines::default());
        let Some(CompletionTextEdit::Edit(edit)) = &found[0].text_edit else { panic!() };
        assert_eq!((&*edit.new_text, &found[0].insert_text), ("resistor()", &None));
    }

    #[test]
    fn messages_are_no_markdown_by_accident() {
        assert_eq!(plain("`a_b` * c_d"), "`a_b` \\* c\\_d");
    }
}
