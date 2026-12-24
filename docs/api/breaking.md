# Breaking changes since the last release

Each line names one change as `cargo xtask api` prints it, with a reason and
what to do instead. A release empties the list and moves it into its notes. The
rules are in [api-stability.md](../api-stability.md).

- `- impl core::panic::unwind_safe::RefUnwindSafe for rustscape_solve::tape::Tape`: a tape can hold native code of any accelerator. Wrap it in `AssertUnwindSafe` to use it after a caught panic.
- `- impl core::panic::unwind_safe::UnwindSafe for rustscape_solve::tape::Tape`: the same.
- `+ pub rustscape_analysis::Experiment::prepare: core::option::Option<rustscape_analysis::Prepare>`: simulation units need a companion in every run of a study. Make an experiment with `Experiment::new`, or add `prepare: None`.
