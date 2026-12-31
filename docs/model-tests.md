# Tests of models

A test says what must hold for a model: a limit, a curve that must stay as it was, or an error that has to happen. It stands in a file beside the model, `rustscape test` runs it, and a service such as GitHub Actions can do so for every change. `rustscape diff` shows [what a change did](#two-versions-of-a-model) to the parts and connections.

The examples on this page are complete, and the tests of rustscape run them.

## The first test

This model has the winding of a motor, which must not get too hot:

```scape
component motor
% The winding of a motor and how it is cooled
  parameters
    loss = {10, 'W'}; % Heat in the winding
  end
  components
    copper = foundation.thermal.sources.constant_heat_flow(Q0 = loss);
    winding = foundation.thermal.elements.mass( ...
        mass = {0.2, 'kg'}, sp_heat = {390, 'J/(kg*K)'}, T = {293.15, 'K'});
    surface = foundation.thermal.elements.convection( ...
        area = {100, 'cm^2'}, heat_tr_coeff = {40, 'W/(m^2*K)'});
    room = foundation.thermal.sources.constant_temperature;
  end
  connections
    connect(copper.B, winding.M, surface.A);
    connect(surface.B, room.B);
    connect(copper.A, room.A, *);
  end
end
```

The tests of `motor.scape` are in `motor.test.toml` in the same folder:

```toml
stop = "30 min"

[[test]]
name = "stays cool"
cases = ["light: loss = 10 W", "heavy: loss = 26 W"]
limits = [
  "max(winding.T) <= 80 degC",
  "reaches(winding.T, 40 degC) >= 1 min",
]

[[test]]
name = "warms up as before"
curves = ["winding.T within 0.1 K and 1 s"]

[[test]]
name = "needs a surface"
set = ["surface.area = 0 m^2"]
error = "assertion"
message = "area must be greater than 0"
```

The second test needs a curve that is not there yet. `--update` stores it:

```console
$ rustscape test --update --name "as before"
ok    motor.test.toml:12: warms up as before
      line 13: winding.T within 0.1 K and 1 s
        stored in `motor.test/warms-up-as-before.csv`

1 test: 1 passed, 0 failed
```

From now on, one command runs everything in this folder and the folders in it:

```console
$ rustscape test
ok    motor.test.toml:4: stays cool / light
FAIL  motor.test.toml:4: stays cool / heavy
      line 7: max(winding.T) <= 80 degC
        wanted at most 80 degC, but got 84.9936 degC at 1800 s
ok    motor.test.toml:12: warms up as before
ok    motor.test.toml:16: needs a surface

4 tests: 3 passed, 1 failed
```

The heavy load is too much. The report has the line of the limit, the value that came and when it came. The other tests run nevertheless.

## The file

`motor.test.toml` is about the component `motor` beside it. A file in the format [TOML](https://toml.io) has any number of tests, each below a line `[[test]]`:

| Key | Says |
|---|---|
| `name` | What the test is called. Each test of a file has another name |
| `cases` | Situations, such as `"heavy: loss = 26 W"`. The test runs once in each. A value can be that of a parameter or an input, and `"usual:"` changes nothing |
| `limits` | What must hold, see [limits](#limits) |
| `curves` | What must stay as it was stored, see [curves](#stored-curves) |
| `error`, `message` | The code of the [error](language/diagnostics.md) that must happen, and a part of its text. Such a test has no limits and curves |

These keys say how a test runs. Before the first `[[test]]`, they count for all tests of the file, and a test can say something else for itself:

| Key | Says | Default |
|---|---|---|
| `stop` | How long a run is, such as `"30 min"` | `"10 s"` |
| `set` | Values of parameters for all cases, as for `--set` | none |
| `component` | Another component than that of the name of the file | the name of the file |
| `interval` | The time between two values of a curve | a 200th of `stop` |
| `rtol`, `atol`, `max-step`, `method` | The accuracy and the method of the solver, as for `rustscape run` | as there |

`models`, `library` and `verilog` stand at the top as well. `models = ".."` says in which folder the names of components begin, if that is not the folder of the file. `library` and `verilog` are lists of paths, as for [the options](command-line.md) with these names. All paths are relative to the file.

Numbers need units, unless what they belong to has none. A mistake in the file, such as a name that the model does not have, is reported with its line and with similar names. The test then counts as one that could not run.

## Limits

A limit is a measure with a value: `max(winding.T) <= 80 degC`, `motor.w >= 170 rad/s`, or `light = 1 .. 2 V` for a range. ` within 0.1 V` at the end says how far it may be beyond. Without it, this is a hundred-thousandth of the limit in SI units, such as 3.5 mK for `80 degC`. ` in heavy` after everything else says that the limit counts only in this case. Values in the report have the unit of the limit.

Measures and limits are written as for the [search for the best design](command-line.md#the-best-design), so a limit can be copied from one to the other: `x` alone is the value at the end of the run, and there are `max`, `min`, `mean`, `integral`, `reaches`, `rises` and `falls`. They see the whole run, also between the recorded steps.

## Stored curves

`winding.T within 0.1 K and 1 s` compares a variable with the curve that was stored for it. A value may be 0.1 K away from any value that the stored curve has up to 1 s earlier or later. Without ` and 1 s`, times must be equal.

The tolerance in time is for steep places. If a switch closes a millisecond later, a voltage is far away for this millisecond although nothing is wrong. With a tolerance of 2 ms the test passes.

Curves are compared at their own times and not row by row, so a run in which the solver takes other steps passes. Between two recorded values, a curve counts as a straight line. After you change `interval`, store the curves again. If a curve leaves its band, the report has the first moment and the largest difference.

Which tolerance is safe? The last digits of a run differ between kinds of computers, and versions of rustscape may choose other steps. A difference like this is about as large as the tolerance of the solver, which is `1e-6` of the value by default. Let a curve have at least 1,000 times as much, that is 0.1 percent of its largest value, and let a curve with events have a tolerance in time too. A model whose motion is chaotic, such as a double pendulum, has no safe tolerance after a while: test its beginning, or a limit.

Files with curves are CSV in a folder with the name of the file with the tests, here `motor.test`. They belong into the repository, where a change of them can be seen. Nothing but `--update` writes them: it stores what is missing and what a run has left, and leaves the others alone. Look at the difference before you commit it. A stored curve that no test uses any more is named in the report.

## The command

| Command | Does |
|---|---|
| `rustscape test` | Runs all tests in this folder and the folders in it |
| `rustscape test models/motor.test.toml` | Runs the tests of one file; several files and folders are possible |
| `rustscape test --name heavy` | Only tests with this text in `FILE: TEST / CASE`; can be given several times |
| `rustscape test --list` | Shows the names without running anything |
| `rustscape test --update` | Stores curves |
| `rustscape test --format json` | Writes the report [for programs](command-line.md#json) |
| `rustscape test --junit results.xml` | Also writes JUnit XML, which most services read |
| `rustscape test --github` | Also writes notes for GitHub |

Tests run at the same time on all cores, or on as many as `--threads` says. The report is the same for any number.

| Exit code | Meaning |
|---|---|
| 0 | All tests passed |
| 1 | At least one test failed: something is not as it was wanted |
| 2 | There is no test, or an argument is wrong |
| 3 | No test failed, but at least one could not run, for example because of a mistake in its file or in the model |

## In an editor

The [model editor](model-editor.md#tests) shows the tests of a project, runs them, and draws the curve of a test that failed. It adds a first test to a model that has none.

[Other editors](editors.md#tests-of-models) show mistakes in files with tests while you type and failures at their lines, and Visual Studio Code has a command above each test that runs it.

Both have the report of `rustscape test`. The language server computes exactly the same numbers. In a browser, the last digits can differ.

## For every change on GitHub

This workflow runs the tests for every proposed change. Put it into `.github/workflows/models.yml`:

```text
name: models
on: [push, pull_request]
permissions:
  contents: read
jobs:
  test:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v7
        with:
          fetch-depth: 0
      # Install rustscape here, as docs/install.md describes.
      - name: Test the models
        run: rustscape test --github --junit results.xml
      - name: Show what changed
        if: github.event_name == 'pull_request' && !cancelled()
        env:
          BASE: ${{ github.event.pull_request.base.sha }}
        run: |
          mkdir -p changes
          git diff --name-only -z --diff-filter=AM "$BASE"...HEAD -- '*.scape' |
            while IFS= read -r -d '' file; do
              picture="changes/$(printf '%s' "$file" | tr '/' '-').svg"
              rustscape diff --from "$BASE" -o "$picture" -- "$file" || true
            done
      - uses: actions/upload-artifact@v7
        if: ${{ !cancelled() }}
        with:
          name: models
          path: |
            results.xml
            changes
```

With `--github`, a failed test appears at its line in the proposed change, with what was wanted and what came. GitHub shows only ten such notes for each step, so the whole report is in the log as well. The second step draws every changed model that uses no other file; a model with parts from the same folder needs the folder and its name, as in `rustscape diff --from "$BASE" models drives.winch`.

Other services read `results.xml`: each file with tests is a `testsuite`, a failed test has a `failure` and one that could not run an `error`.

## Two versions of a model

`rustscape diff` compares two versions of a component. In this older version, the surface was cooled less:

```console
$ rustscape diff old/motor.scape motor.scape
motor: 1 difference

parts
  changed surface (convection) [line 10]
    heat_tr_coeff: {25, 'W/(m^2*K)'} -> {40, 'W/(m^2*K)'}
```

With `-o changes.svg` it draws both versions in one picture, and `--from` reads the old one from a commit:

```text
rustscape diff --from HEAD motor.scape -o changes.svg
rustscape diff --from main --to my-branch models drives.winch
```

Each kind of difference has a sign and lines of its own, so nobody has to tell colours apart. What is the same is grey. The picture suits light and dark pages.

| Sign | Lines | Means |
|---|---|---|
| `+` | thick | New |
| `−` | dashed | Removed |
| `≠` | thick | Another component, other values, or a definition in the project that says something else. The old and the new values stand in the block |
| `~` | thin | Renamed: everything else of the part and its connections is equal, and no other part could be meant |
| `→` | dotted | Moved by [`at` or `turn`](packages.md#diagrams), which changes only the picture |

Parameters, equations and everything else without a block are listed below the picture. Parts and connections are compared by their names, and the rest by what it says. Spaces, comments and the order of declarations make no difference: if nothing else changed, the answer is that both versions are the same model. A part with a new name and a new value is one that was removed and one that is new, since nobody can know more.

Commits are only read. The files, the index and the branches of the repository stay as they are, and nothing is fetched. If the model belongs to a [package](packages.md), the rest of the package comes from the same commit, while other packages are the installed ones. Files that a model names, such as STEP files, are always those on the disk, and parts in Verilog or SPICE are not compared; the report names those that the model uses.

## In programs

`rustscape::session` has `run_tests`, `find_tests`, `Project::difference` and `Project::add_revision`. The [Python package](bindings/python.md#tests-of-models) has the same. Their results have the names, lines and numbers of the reports as values.

`TestBench` in Rust is for programs that show tests while somebody writes them. It runs one test at a time, also with texts that are in no file yet, looks for mistakes without a run, and gives the curve of a check. Texts of Verilog-A and netlists always count as they are stored.
