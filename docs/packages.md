# Packages of models

A package is a directory with models that other projects can use. It has a file `rustscape.toml` with its name, its version and the packages that it needs itself. A project that uses packages is described in the same way, so every project can become a package.

A package has only models, pages and data. Nothing in it is run when it is installed, and native code that somebody put in is never loaded; `rustscape package` tells you which files those are.

## Use a package

Name it in the `rustscape.toml` of your project:

```toml
[package]
name = "lab"
version = "0.1.0"

[dependencies]
pumps = { version = "1.2", path = "../pumps" }
```

Then install it:

```console
$ rustscape package install
pumps 1.2.0 (new) from path ../pumps
```

From now on, all models of the project can use it, as in `valve = pumps.valve;`. `rustscape run . lab.bench` finds the models of the project and those of its packages.

`install` writes `rustscape.lock` with the exact versions, their sources and checksums. Keep this file with your project: everybody who installs with it gets the same packages. The directory `.rustscape` has the installed copies. It can be deleted at any time and does not belong in a repository. A store of `git` in it that rustscape did not make is deleted, because it could start programs.

| Command | Does |
|---|---|
| `rustscape package install` | Installs the versions of the lock file, and chooses versions only for what is not in it |
| `rustscape package install --locked` | The same, but fails if the lock file does not suit `rustscape.toml` |
| `rustscape package update [NAME ...]` | Chooses the newest versions that fit |
| `rustscape package list` | Compares the installed packages with their checksums and lists them |

These commands use the network only for sources that are on it, and never with `--offline`. No other command uses it: `run` and the others tell you if something has to be installed first.

## Where packages come from

There is no central registry. Each dependency names its source:

```toml
[dependencies]
valves = { version = "1.2", path = "../valves" }
seals = { version = "1", archive = "https://example.org/seals-1.0.0.tar.gz" }
gears = { version = ">=1, <3", archive = "../shelf" }
motors = { version = "0.4", git = "https://example.org/motors.git" }
```

| Source | Meaning |
|---|---|
| `path` | A directory, which is used where it is. After a change in it, `rustscape package update NAME` accepts the new content |
| `archive` | A `.tar` or `.tar.gz` file, an address of one, or a directory with archives such as `gears-1.4.0.tar.gz`. `sha256` can give the checksum of the file. ZIP files are not supported |
| `git` | A repository. Tags such as `v1.2.0` are the versions. `rev` names a branch, tag or commit instead, and `directory` a package within the repository |

Addresses on the web begin with `https://`, or with `ssh://` for Git. Repositories need the program `git`, and archives on the web need `curl`.

## Versions

Versions are [semantic](https://semver.org): `"1.2"` means 1.2.0 or later, but below 2.0.0. There is one version of each package in a project. If no version suits everybody, nothing is installed, and the message shows who needs what:

```text
error[version-conflict]: no version of `seals` suits all packages that need it:
  lab 0.1.0 -> pumps 3.0.0 needs seals ^2
  lab 0.1.0 -> valves 1.0.0 needs seals ^1
  help: its source has 2.0.0, 1.0.0
```

A package whose content does not have the checksum of the lock file is refused, whether it was just fetched or changed after it was installed.

## Make a package

```text
pumps/
  rustscape.toml
  models/pumps/valve.scape      pumps.valve
  models/pumps/gear/ring.scape  pumps.gear.ring
  examples/half.scape
  docs/start.md
```

The models lie in a directory with the name of the package. The name has small letters, digits and `_`.

| Entry of `[package]` | Meaning |
|---|---|
| `name`, `version` | Required |
| `description`, `license` | Shown on the reference pages |
| `models`, `examples`, `docs` | Other names for these directories |

## Reference pages

`rustscape doc` writes a page for each area of a package into `reference`, or another directory with `--output`. The pages are Markdown and have, for every public component, its ports, parameters, units and equations, and a diagram if it consists of parts. Domains, functions and enumerations have entries too. Everything comes from the source: the first comment line below the header is the title, the next ones the description, and comments behind members describe them.

```matlab
component valve
% Valve
% Lets a flow pass in proportion to its opening.
  parameters
    largest = {3, 'l/s'};   % Flow when open
  end
```

Pages in `docs` are added as they are. Links can name a file, a heading, or a component, as in `[a valve](pumps.valve)`.

Examples say how long they run and what comes out. The last digit of the number says how exact it has to be:

```matlab
component half
% A valve that is half open
% Run: 1 s
% Expect: valve.flow = 0.0015 m^3/s
```

Every link in the package is checked and every example is run. If a link leads nowhere or an example gives another result, `rustscape doc` fails and writes nothing. Links to the web are only listed. `rustscape doc --check` writes nothing and fails if the pages are not those of the current source, which suits automatic checks. This includes pages about something that the package does not have any more; `rustscape doc` names them, and you delete them.

## Diagrams

```sh
rustscape diagram . lab.bench -o bench.svg
```

This draws the parts of a component and their connections, with a colour for each domain. Parts that consist of others are closed boxes; `--levels 2` opens them once. A picture with several levels can have 20,000 parts.

Parts are placed by their connections. If you know better, end the comment behind a part with its column and row:

```matlab
components
    hand = foundation.signal.sources.constant(c = 0.5);   % at(1, 1)
    valve = pumps.valve;                                  % at(2, 1)
end
```

Such a hint at the end of a comment says something about the picture only and is no part of the description. There are two, each at most once and in any order:

| Hint | Meaning |
|---|---|
| `at(COLUMN, ROW)` | Its place, counted from zero from the left and from the top; both are below 1,000 |
| `turn(DEGREES)` | Turned clockwise by 90, 180 or 270 degrees |

They work behind parts, behind the nodes, inputs and outputs of the component itself, and behind the bodies and joints of a mechanism, as in `% Main pump turn(180) at(2, 1)`. The pictures of `rustscape diagram` have ports only at the left and right, so `turn(180)` exchanges the sides there, and 90 and 270 degrees show only in editors that turn blocks. Without `turn`, a block has its sides exchanged if it is easier to reach that way.

`rustscape::diagram` also changes models through their diagram: `Sheet` knows where each block, connection and value stands in the text, and turns an action such as adding, connecting or turning into small edits of that text. Everything else in the text stays as it is.

## In Rust

`rustscape::session` has the same: `install_packages`, `installed_packages`, `Project::open_package`, `package_pages` and `Project::diagram`. `Model::diagram` draws a model that is there already, also one that was built in Rust with `Model::built`. The network is used only if `Install::network` is true, which it is not by default.
