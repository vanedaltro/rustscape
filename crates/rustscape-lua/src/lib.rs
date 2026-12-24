//! The Lua module of rustscape, for Lua 5.4 and `LuaJIT`.
//!
//! `docs/bindings/lua.md` describes how to build and use it. The module exists
//! only with one of the features `lua54` and `luajit`; otherwise this crate is
//! empty and needs no Lua.

#[cfg(any(feature = "lua54", feature = "luajit"))]
mod module;
#[cfg(any(feature = "lua54", feature = "luajit", test))]
mod nearest;

#[cfg(any(feature = "lua54", feature = "luajit"))]
pub use module::luaopen_rustscape;
