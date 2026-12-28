//! Reading arguments and tables of options.

use mlua::{Function, MultiValue, Table, Value};

use super::failure::{Answer, wrong};
use super::object::{Class, Object};
use crate::nearest::nearest;

/// What a value is, for messages.
pub fn kind(value: &Value) -> String {
    match value {
        Value::Nil => "nil".into(),
        Value::Integer(number) => number.to_string(),
        Value::Number(number) => number.to_string(),
        Value::Boolean(value) => value.to_string(),
        Value::UserData(data) => match data.type_name() {
            Ok(name) => format!("a {}", name.to_string_lossy()),
            Err(_) => "a userdata".into(),
        },
        other => format!("a {}", other.type_name()),
    }
}

/// The value of a number. Texts are none.
pub fn to_number(value: &Value) -> Option<f64> {
    match value {
        #[expect(clippy::cast_precision_loss, reason = "Lua itself rounds large integers")]
        Value::Integer(number) => Some(*number as f64),
        Value::Number(number) => Some(*number),
        _ => None,
    }
}

/// A value with a description for messages, such as "the option `stop`".
pub struct Given {
    what: String,
    pub value: Value,
}

impl Given {
    pub fn new(what: impl Into<String>, value: Value) -> Self {
        Self { what: what.into(), value }
    }

    /// The error that something else was expected.
    pub fn refuse(&self, expected: &str) -> rustscape::Diagnostic {
        wrong(format!("{} must be {expected}, not {}", self.what, kind(&self.value)))
    }

    /// The same, or `None` for nil.
    pub fn optional(self) -> Option<Self> {
        (!self.value.is_nil()).then_some(self)
    }

    pub fn number(&self) -> Answer<f64> {
        Ok(to_number(&self.value).ok_or_else(|| self.refuse("a number"))?)
    }

    /// A whole number from zero on.
    pub fn whole(&self) -> Answer<u64> {
        let exact = match &self.value {
            Value::Integer(own) => u64::try_from(*own).ok(),
            #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "checked")]
            Value::Number(own) if (0.0..=2_f64.powi(53)).contains(own) && own.fract() == 0.0 => {
                Some(*own as u64)
            }
            _ => None,
        };
        Ok(exact.ok_or_else(|| self.refuse("a whole number from 0 on"))?)
    }

    pub fn count(&self) -> Answer<usize> {
        let fits = usize::try_from(self.whole()?);
        Ok(fits.map_err(|_| self.refuse("a smaller number"))?)
    }

    pub fn text(&self) -> Answer<String> {
        let Value::String(text) = &self.value else { return Err(self.refuse("a string").into()) };
        match text.to_str() {
            Ok(text) => Ok(text.to_owned()),
            Err(_) => Err(wrong(format!("{} is not valid UTF-8", self.what)).into()),
        }
    }

    pub fn boolean(&self) -> Answer<bool> {
        Ok(self.value.as_boolean().ok_or_else(|| self.refuse("true or false"))?)
    }

    pub fn function(&self) -> Answer<Function> {
        match &self.value {
            Value::Function(function) => Ok(function.clone()),
            _ => Err(self.refuse("a function").into()),
        }
    }

    pub fn object<T: Class>(&self) -> Answer<Object<T>> {
        Ok(Object::from(&self.value).ok_or_else(|| self.refuse(&format!("a {}", T::NAME)))?)
    }

    fn table(&self, expected: &str) -> Answer<&Table> {
        match &self.value {
            Value::Table(table) => Ok(table),
            _ => Err(self.refuse(expected).into()),
        }
    }

    /// A table with the keys 1, 2, 3 and so on, and its length.
    fn sequence(&self) -> Answer<(&Table, usize)> {
        let table = self.table("a list")?;
        let length = table.raw_len();
        let mut count = 0;
        table.for_each(|_: Value, _: Value| {
            count += 1;
            Ok(())
        })?;
        if count != length {
            let text = format!("{} must be a list without names and gaps", self.what);
            return Err(wrong(text).into());
        }
        Ok((table, length))
    }

    /// Reads the items of a list one after another. They must not be kept:
    /// `LuaJIT` has room for only about 8000 values that Rust refers to.
    pub fn list<T>(&self, read: impl Fn(&Self) -> Answer<T>) -> Answer<Vec<T>> {
        let (table, length) = self.sequence()?;
        let item = |k: usize| {
            let value = table.raw_get::<Value>(k)?;
            read(&Self::new(format!("item {k} of {}", self.what), value))
        };
        (1..=length).map(item).collect()
    }

    /// The items of a short list. Longer ones than `most` are refused, because
    /// many must not be kept; see [`list`](Self::list).
    pub fn items(&self, most: usize) -> Answer<Vec<Self>> {
        if self.sequence()?.1 > most {
            return Err(wrong(format!("{} has too many items", self.what)).into());
        }
        self.list(|item| Ok(Self::new(item.what.clone(), item.value.clone())))
    }

    pub fn texts(&self) -> Answer<Vec<String>> {
        self.list(Self::text)
    }

    pub fn numbers(&self) -> Answer<Vec<f64>> {
        let (table, length) = self.sequence()?;
        let item = |k: usize| {
            let value: Value = table.raw_get(k)?;
            let what = || format!("item {k} of {}", self.what);
            to_number(&value).map_or_else(|| Self::new(what(), value).number(), Ok)
        };
        (1..=length).map(item).collect()
    }

    /// Refuses a list with another length than wanted.
    pub fn check_length(&self, wanted: usize) -> Answer<()> {
        let (_, length) = self.sequence()?;
        if length != wanted {
            let items = if wanted == 1 { "item" } else { "items" };
            let text = format!("{} must have {wanted} {items}, not {length}", self.what);
            return Err(wrong(text).into());
        }
        Ok(())
    }

    /// A list of exactly two items.
    pub fn pair(&self) -> Answer<[Self; 2]> {
        self.check_length(2)?;
        let (table, _) = self.sequence()?;
        let item = |k: usize| -> Answer<Self> {
            Ok(Self::new(format!("item {k} of {}", self.what), table.raw_get(k)?))
        };
        Ok([item(1)?, item(2)?])
    }

    /// Reads names with values, one after another like [`list`](Self::list).
    /// The names are sorted, because the order in a table differs from run to
    /// run.
    pub fn named<T>(&self, mut read: impl FnMut(String, Self) -> Answer<T>) -> Answer<Vec<T>> {
        let table = self.table("a table")?;
        let mut names = Vec::new();
        for pair in table.pairs::<Value, Value>() {
            let (key, _) = pair?;
            names.push(Self::new(format!("a name in {}", self.what), key).text()?);
        }
        names.sort();
        let item = |name: String| {
            let value = table.raw_get(name.as_str())?;
            let given = Self::new(format!("`{name}` in {}", self.what), value);
            read(name, given)
        };
        names.into_iter().map(item).collect()
    }

    /// A table in which only some names have a meaning.
    pub fn fields(&self, known: &[&str]) -> Answer<Fields> {
        let found = self.named(|name, given| {
            if !known.contains(&name.as_str()) {
                let text = format!("`{name}` has no meaning in {}", self.what);
                let all = format!("there are `{}`", known.join("`, `"));
                let help = match nearest(&name, known) {
                    Some(meant) => format!("did you mean `{meant}`? {all}"),
                    None => all,
                };
                return Err(wrong(text).help(help).into());
            }
            Ok((name, given))
        })?;
        Ok(Fields { what: self.what.clone(), found })
    }
}

/// Options or other named values from a table.
pub struct Fields {
    what: String,
    found: Vec<(String, Given)>,
}

impl Fields {
    pub fn get(&self, name: &str) -> Option<&Given> {
        self.found.iter().find(|(own, _)| own == name).map(|(_, given)| given)
    }

    /// A value that must be there.
    pub fn need(&self, name: &str) -> Answer<&Given> {
        Ok(self.get(name).ok_or_else(|| wrong(format!("{} needs `{name}`", self.what)))?)
    }

    /// Reads a value into a place that has a default.
    pub fn read<T>(
        &self,
        name: &str,
        place: &mut T,
        read: impl FnOnce(&Given) -> Answer<T>,
    ) -> Answer<()> {
        if let Some(given) = self.get(name) {
            *place = read(given)?;
        }
        Ok(())
    }
}

/// The arguments of a call, which are read one after another.
pub struct Arguments {
    function: &'static str,
    values: MultiValue,
}

impl Arguments {
    /// Refuses more arguments than the function has: `advance_to(2, "ms")`
    /// would otherwise go to 2 s.
    pub fn new(function: &'static str, values: MultiValue, most: usize) -> Answer<Self> {
        if values.iter().skip(most).any(|value| !value.is_nil()) {
            return Err(wrong(format!("`{function}` has too many arguments")).into());
        }
        Ok(Self { function, values })
    }

    /// The next argument as it is.
    pub fn any(&mut self) -> Value {
        self.values.pop_front().unwrap_or_default()
    }

    /// The object that a method belongs to.
    pub fn this<T: Class>(&mut self) -> Answer<Object<T>> {
        let value = self.any();
        Ok(Object::from(&value).ok_or_else(|| {
            let text = format!(
                "`{}` is a method of a {}, not of {}",
                self.function,
                T::NAME,
                kind(&value)
            );
            wrong(text).help(format!("write a colon, as in `object:{}(...)`", self.function))
        })?)
    }

    /// The next argument with its name.
    pub fn next(&mut self, name: &str) -> Given {
        let what = format!("the argument `{name}` of `{}`", self.function);
        Given::new(what, self.any())
    }

    /// The next argument, if it is there.
    pub fn next_if(&mut self, name: &str) -> Option<Given> {
        self.next(name).optional()
    }

    /// The name of a unit, if there is one.
    pub fn unit(&mut self) -> Answer<Option<String>> {
        self.next_if("unit").map(|given| given.text()).transpose()
    }

    /// The last argument, a table of options.
    pub fn options(&mut self, known: &[&str]) -> Answer<Fields> {
        let what = format!("the options of `{}`", self.function);
        match self.any() {
            Value::Nil => Ok(Fields { what, found: Vec::new() }),
            value => Given::new(what, value).fields(known),
        }
    }
}
