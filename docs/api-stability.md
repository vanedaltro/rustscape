# Stability of the public interface

The Rust crates follow [semantic versioning](https://semver.org) as Cargo understands it. A program that compiles with one release compiles with every later release that Cargo may choose for it:

| Release | Breaking changes may come with |
|---|---|
| 1.0.0 and later | the first number: 1.4 to 2.0 |
| 0.1 to 0.x | the second number: 0.3 to 0.4 |
| 0.0.x | each release |

## What is promised

The public items of the crates `rustscape`, `rustscape-analysis`, `rustscape-compile`, `rustscape-ir`, `rustscape-lang`, `rustscape-results`, `rustscape-solve` and `rustscape-units`. Most programs need only `rustscape::session`, which is meant to change least; the other crates are the layers under it.

Also promised are the codes of messages in [diagnostics.md](language/diagnostics.md), the names and defaults of options, and what the [command line](command-line.md) writes for programs.

Not promised are the texts of messages, the exact digits of results from one release to the next, the number of steps of a solver, and names with `#`, which are internal. The minimum version of Rust can rise in any release that is not a mere correction.

These changes are not breaking:

- A new field in a struct of options. Write options with `..Options::default()`.
- A new field, variant or method where the type is `#[non_exhaustive]`. The structs with results in `rustscape::session` are, because programs only read them.
- New items.

An item that will go is marked `#[deprecated]` with its replacement for at least one release first, unless it cannot be kept.

## How it is checked

`docs/api` has a listing of everything that was public in the last release, with one file for each crate. The first listing, 0.0.0, is the interface before any release.

```sh
cargo xtask api
```

The command lists the present interface with [cargo-public-api](https://github.com/cargo-public-api/cargo-public-api) and compares both. It needs nothing from crates.io about earlier releases. It fails if

- something is gone or its signature is another one,
- a type has lost a trait, such as `Send`,
- an enumeration has a new variant, a struct a new public field, or a trait a new member, and programs may have listed them completely,

and [api/breaking.md](api/breaking.md) does not name the change. The message has the lines to add there; each needs a reason, which should say what to do instead. A line for something that did not happen is an error too. `CI` runs the command for each pull request, and so does `cargo xtask check`.

The listing depends on the compiler, so its version is fixed in `xtask/src/api.rs`. `just setup` installs it.

To see it fail, change a signature, such as the argument of `Options::until` in `crates/rustscape/src/session/options.rs`, and run the command.

### Limits

The listing does not show everything. Reviewers look for these:

- a private field in a struct that had only public ones,
- a new method that makes a call ambiguous,
- another meaning with the same signature,
- types that lose a property with a feature other than the default ones.

A new member of a trait is always reported, although one with a default is harmless. Declare it and say so.

## Releases

[Making a release](releasing.md) has all steps. These concern the interface:

1. Set the version in `Cargo.toml`.
2. Run `cargo xtask api release`. It refuses a version that promises too much for the declared changes. Then it stores the new listing and empties the list of changes, which belongs into the release notes. It also stores the binary interface of the C library in `docs/api/rustscape-c.txt`, which has a [version of its own](bindings/c.md#structs-with-a-size).
3. Commit both.

The command publishes nothing.
