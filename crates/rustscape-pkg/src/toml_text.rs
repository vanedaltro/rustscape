//! Files in TOML with the place of everything in them, for messages.

use rustscape_ir::Diagnostic;
use toml::Spanned;
use toml::de::{DeTable, DeValue};

use crate::Outcome;
use crate::manifest::place;

/// A value of a file in TOML and where it stands.
#[derive(Debug, Clone, PartialEq)]
pub struct TomlItem {
    /// The value.
    pub value: TomlValue,
    /// The line, counted from one.
    pub line: u32,
    /// The column, counted in characters from one.
    pub column: u32,
}

/// What a value of a file in TOML is.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum TomlValue {
    /// A text.
    Text(String),
    /// A number, whole or not.
    Number(f64),
    /// `true` or `false`.
    Truth(bool),
    /// A list.
    List(Vec<TomlItem>),
    /// Names, each as an item with its own place, with their values. They are in
    /// the order of the file.
    Table(Vec<(TomlItem, TomlItem)>),
    /// A date or a time.
    Date(String),
}

impl TomlItem {
    /// The text, if it is one.
    #[must_use]
    pub fn text(&self) -> Option<&str> {
        match &self.value {
            TomlValue::Text(text) => Some(text),
            _ => None,
        }
    }

    /// Reads a file. `file` is its name in messages.
    ///
    /// # Errors
    ///
    /// Fails with the code `invalid-toml` and the place of the mistake if the text is
    /// not TOML.
    pub fn read(file: &str, text: &str) -> Outcome<Self> {
        let table = DeTable::parse(text).map_err(|error| {
            let offset = error.span().map_or(0, |span| span.start);
            let why = error.message().trim_end();
            Diagnostic::error("invalid-toml", format!("this file cannot be read: {why}"))
                .at(&place(file, text, offset), "here")
        })?;
        let lines = Lines::new(text);
        let span = table.span();
        Ok(lines.item(span.start, lines.table(table.get_ref())))
    }
}

/// Finds lines and columns quickly, also in a long file.
struct Lines<'t> {
    text: &'t str,
    starts: Vec<usize>,
}

impl<'t> Lines<'t> {
    fn new(text: &'t str) -> Self {
        let ends = text.match_indices('\n').map(|(end, _)| end + 1);
        Self { text, starts: std::iter::once(0).chain(ends).collect() }
    }

    fn item(&self, offset: usize, value: TomlValue) -> TomlItem {
        let line = self.starts.partition_point(|start| *start <= offset).max(1);
        let before = self.text.get(self.starts[line - 1]..offset).unwrap_or_default();
        let number = |count: usize| u32::try_from(count).unwrap_or(u32::MAX);
        TomlItem { value, line: number(line), column: number(before.chars().count() + 1) }
    }

    fn table(&self, table: &DeTable<'_>) -> TomlValue {
        let mut all: Vec<_> = table.iter().collect();
        all.sort_by_key(|(name, _)| name.span().start);
        let pair = |(name, value): (&Spanned<_>, &Spanned<DeValue<'_>>)| {
            let text: &std::borrow::Cow<'_, str> = name.get_ref();
            let name = self.item(name.span().start, TomlValue::Text(text.clone().into_owned()));
            (name, self.value(value))
        };
        TomlValue::Table(all.into_iter().map(pair).collect())
    }

    fn value(&self, value: &Spanned<DeValue<'_>>) -> TomlItem {
        let own = match value.get_ref() {
            DeValue::String(text) => TomlValue::Text(text.clone().into_owned()),
            DeValue::Integer(number) => {
                let whole = i64::from_str_radix(number.as_str(), number.radix());
                #[expect(clippy::cast_precision_loss, reason = "the nearest number is wanted")]
                TomlValue::Number(whole.map_or(f64::NAN, |own| own as f64))
            }
            DeValue::Float(number) => {
                TomlValue::Number(number.as_str().parse().unwrap_or(f64::NAN))
            }
            DeValue::Boolean(own) => TomlValue::Truth(*own),
            DeValue::Datetime(own) => TomlValue::Date(own.to_string()),
            DeValue::Array(list) => {
                TomlValue::List(list.iter().map(|own| self.value(own)).collect())
            }
            DeValue::Table(table) => self.table(table),
        };
        self.item(value.span().start, own)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_has_a_place() {
        let text = "stop = \"2 s\"\n\n[[test]]\nname = 'é'\nlimits = [\n  \"a\", \"b\",\n]\nrtol = 1e-8\nn = 1_0\n";
        let root = TomlItem::read("a.toml", text).unwrap();
        let TomlValue::Table(all) = &root.value else { panic!("{root:?}") };
        assert_eq!((all[0].0.text(), all[0].1.text()), (Some("stop"), Some("2 s")));
        let TomlValue::List(tests) = &all[1].1.value else { panic!("{all:?}") };
        let TomlValue::Table(own) = &tests[0].value else { panic!("{tests:?}") };
        let names: Vec<_> = own.iter().filter_map(|(name, _)| name.text()).collect();
        assert_eq!(names, ["name", "limits", "rtol", "n"]);
        let TomlValue::List(limits) = &own[1].1.value else { panic!("{own:?}") };
        assert_eq!((limits[1].line, limits[1].column), (6, 8));
        assert_eq!(own[2].1.value, TomlValue::Number(1e-8));
        assert_eq!(own[3].1.value, TomlValue::Number(10.0));
    }

    #[test]
    fn a_mistake_has_its_line() {
        let error = TomlItem::read("a.toml", "a = 1\nb = = 2\n").unwrap_err();
        assert_eq!(error.code.as_deref(), Some("invalid-toml"));
        assert!(error.to_string().contains("a.toml:2:"), "{error}");
        assert!(TomlItem::read("a.toml", "a = 1\na = 2\n").is_err());
    }
}
