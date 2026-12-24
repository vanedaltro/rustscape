//! Objects of the engine as userdata of Lua.

use std::cell::{Cell, Ref, RefCell};
use std::marker::PhantomData;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};

use mlua::{
    AnyUserData, Function, IntoLuaMulti, Lua, Table, UserData, UserDataFields, UserDataRef, Value,
};

use super::arguments::Arguments;
use super::call::{function, prelude};
use super::failure::{Answer, wrong};

/// A type of objects.
pub trait Class: Sized + 'static {
    /// What it is called in messages.
    const NAME: &'static str;
    /// Whether it has a length and can be indexed.
    const IS_LIST: bool = false;

    /// Adds the methods.
    fn add_methods(methods: &Methods<Self>) -> mlua::Result<()>;

    /// The object as text.
    fn describe(&self) -> String;

    /// The number of items of a list.
    fn length(&self) -> Answer<usize> {
        Ok(0)
    }

    /// What a key that is not a method stands for.
    fn item(&self, _: &Lua, _: &Value) -> Answer<Value> {
        Ok(Value::Nil)
    }
}

/// An object, which can be released before Lua collects it.
pub struct Handle<T> {
    value: RefCell<Option<T>>,
    /// A panic left it in an unknown state.
    is_broken: Cell<bool>,
}

impl<T> Handle<T> {
    fn new(value: T) -> Self {
        Self { value: RefCell::new(Some(value)), is_broken: Cell::new(false) }
    }

    fn read(&self) -> Answer<Ref<'_, T>>
    where
        T: Class,
    {
        check(self.is_broken.get(), T::NAME)?;
        let value = self.value.try_borrow().map_err(|_| busy(T::NAME))?;
        Ok(Ref::filter_map(value, Option::as_ref).map_err(|_| closed(T::NAME))?)
    }

    fn guarded<R>(&self, compute: impl FnOnce() -> Answer<R>) -> Answer<R> {
        catch_unwind(AssertUnwindSafe(compute)).unwrap_or_else(|panic| {
            self.is_broken.set(true);
            resume_unwind(panic)
        })
    }
}

fn check(is_broken: bool, name: &str) -> Answer<()> {
    if is_broken {
        let text = format!("the {name} cannot be used after an internal error");
        return Err(wrong(text).help("make a new one").into());
    }
    Ok(())
}

fn busy(name: &str) -> rustscape::Diagnostic {
    wrong(format!("the {name} is computing"))
        .help("a function that it calls cannot use it; use only the arguments")
}

fn closed(name: &str) -> rustscape::Diagnostic {
    wrong(format!("the {name} cannot be used after `close`"))
}

/// An object as an argument of a call.
pub struct Object<T: 'static> {
    pub data: AnyUserData,
    handle: UserDataRef<Handle<T>>,
}

impl<T: Class> Object<T> {
    pub fn from(value: &Value) -> Option<Self> {
        let Value::UserData(data) = value else { return None };
        let handle = data.borrow::<Handle<T>>().ok()?;
        Some(Self { data: data.clone(), handle })
    }

    /// The value for reading. Several calls can do this at the same time.
    pub fn value(&self) -> Answer<Ref<'_, T>> {
        self.handle.read()
    }

    /// The object without a reference of Lua, of which `LuaJIT` allows only
    /// about 8000. Something else must keep the functions that belong to it.
    pub fn into_held(self) -> Held<T> {
        Held(self.handle)
    }

    /// Reads the object.
    pub fn read<R>(&self, compute: impl FnOnce(&T) -> Answer<R>) -> Answer<R> {
        let value = self.value()?;
        self.handle.guarded(|| compute(&value))
    }

    /// Changes the object. Nothing else can use it until this ends.
    pub fn change<R>(&self, compute: impl FnOnce(&mut T) -> Answer<R>) -> Answer<R> {
        check(self.handle.is_broken.get(), T::NAME)?;
        let mut value = self.handle.value.try_borrow_mut().map_err(|_| busy(T::NAME))?;
        let value = value.as_mut().ok_or_else(|| closed(T::NAME))?;
        self.handle.guarded(|| compute(value))
    }

    fn close(&self) -> Answer<()> {
        let mut value = self.handle.value.try_borrow_mut().map_err(|_| busy(T::NAME))?;
        *value = None;
        // Functions of the program are kept there.
        self.data.set_nth_user_value(1, Value::Nil)?;
        Ok(self.data.set_nth_user_value(2, Value::Nil)?)
    }

    fn describe(&self) -> String {
        match self.handle.value.try_borrow() {
            _ if self.handle.is_broken.get() => format!("rustscape {} (broken)", T::NAME),
            Err(_) => format!("rustscape {} (computing)", T::NAME),
            Ok(value) => match value.as_ref() {
                Some(value) => format!("rustscape {} {}", T::NAME, value.describe()),
                None => format!("rustscape {} (closed)", T::NAME),
            },
        }
    }
}

/// One of many objects of a call.
pub struct Held<T: 'static>(UserDataRef<Handle<T>>);

impl<T: Class> Held<T> {
    pub fn value(&self) -> Answer<Ref<'_, T>> {
        self.0.read()
    }
}

/// Gives an object to Lua.
pub fn create<T: Class>(lua: &Lua, value: T) -> Answer<AnyUserData> {
    Ok(lua.create_userdata(Handle::new(value))?)
}

/// Collects the methods of a class.
pub struct Methods<'a, T> {
    lua: &'a Lua,
    table: Table,
    class: PhantomData<T>,
}

impl<T: Class> Methods<'_, T> {
    /// A method that needs the whole object.
    pub fn object<R: IntoLuaMulti>(
        &self,
        name: &'static str,
        most: usize,
        call: impl Fn(&Lua, &Object<T>, &mut Arguments) -> Answer<R> + 'static,
    ) -> mlua::Result<()> {
        let method = function(self.lua, name, most + 1, move |lua, arguments| {
            let object = arguments.this::<T>()?;
            call(lua, &object, arguments)
        })?;
        self.table.raw_set(name, method)
    }

    /// A method that only reads.
    pub fn read<R: IntoLuaMulti>(
        &self,
        name: &'static str,
        most: usize,
        call: impl Fn(&Lua, &T, &mut Arguments) -> Answer<R> + 'static,
    ) -> mlua::Result<()> {
        self.object(name, most, move |lua, object, arguments| {
            object.read(|own| call(lua, own, arguments))
        })
    }

    /// A method that changes the object.
    pub fn change<R: IntoLuaMulti>(
        &self,
        name: &'static str,
        most: usize,
        call: impl Fn(&Lua, &mut T, &mut Arguments) -> Answer<R> + 'static,
    ) -> mlua::Result<()> {
        self.object(name, most, move |lua, object, arguments| {
            object.change(|own| call(lua, own, arguments))
        })
    }
}

/// What `object.key` gives.
fn index<T: Class>(lua: &Lua) -> mlua::Result<Value> {
    let methods = Methods { lua, table: lua.create_table()?, class: PhantomData::<T> };
    methods.object("close", 0, |_, object, _| object.close())?;
    if !T::IS_LIST {
        T::add_methods(&methods)?;
        return Ok(Value::Table(methods.table));
    }
    methods.table.raw_set("each", prelude::<Function>(lua, "each")?)?;
    T::add_methods(&methods)?;
    let item = function(lua, "[]", 2, |lua, arguments| {
        let object = arguments.this::<T>()?;
        let key = arguments.any();
        object.read(|own| own.item(lua, &key))
    })?;
    prelude::<Function>(lua, "index")?.call((methods.table, item))
}

impl<T: Class> UserData for Handle<T> {
    fn add_fields<F: UserDataFields<Self>>(fields: &mut F) {
        fields.add_meta_field("__name", format!("rustscape.{}", T::NAME));
        fields.add_meta_field_with("__index", index::<T>);
        fields.add_meta_field_with("__tostring", |lua| {
            function(lua, "tostring", 1, |_, arguments| Ok(arguments.this::<T>()?.describe()))
        });
        // For `local name <close> = ...` of Lua 5.4.
        fields.add_meta_field_with("__close", |lua| {
            function(lua, "close", 2, |_, arguments| arguments.this::<T>()?.close())
        });
        if T::IS_LIST {
            // Some versions of Lua give the object twice.
            fields.add_meta_field_with("__len", |lua| {
                function(lua, "#", 2, |_, arguments| arguments.this::<T>()?.read(T::length))
            });
        }
    }
}
