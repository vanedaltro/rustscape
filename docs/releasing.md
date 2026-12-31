# Making a release

For those who publish rustscape. The files of a release are built, tested and collected by one workflow, which publishes nothing. Another one publishes exactly these files, after the owner has confirmed it.

## Once, before the first release

Only the owner can do this:

1. At GitHub, below Settings, Environments, make the environment `release`. Add yourself as a required reviewer, and allow only tags `v*`. **Without a reviewer GitHub would not ask anybody**, so the workflow looks for one first and stops if there is none. Do not put the secrets below at the level of the repository.
2. Accounts, and what the environment needs of them:

| Place | What to do there | In the environment `release` |
|---|---|---|
| crates.io | A token that may add and update crates | Secret `CARGO_REGISTRY_TOKEN` |
| PyPI | A trusted publisher for the project `rustscape`: this repository, workflow `publish.yml`, environment `release` | nothing |
| LuaRocks | A key for uploads | Secret `LUAROCKS_API_KEY` |
| Marketplace of Visual Studio Code | Nothing for 0.1.0: the job `marketplace` in `publish.yml` is turned off. Later, a publisher with the name in `editors/vscode/package.json`, `rustscape`. If the name is taken, change it there | nothing. Tokens for all organisations [end on 27 January 2027](https://code.visualstudio.com/api/working-with-extensions/publishing-extension), so the job has to change first |

Look whether the names of the crates are still free: `cargo xtask release publish` lists them.

## Before each release

1. Set the version in `Cargo.toml`, also for the crates below `[workspace.dependencies]`, in `editor/Cargo.toml`, and in `package.json` and `package-lock.json` of `editors/vscode`. Run `cargo update --workspace --offline` here and in `editor`. `cargo xtask release check` says what was forgotten.
2. Bring [the notes](release-notes.md) up to date, first of all the known mistakes. After a trial that passed on all systems, correct what they say about workflows that have not run, and what [editors](editors.md#visual-studio-code) says about systems that were not tried.
3. Try the files. In the page of the workflow **Release** at GitHub, choose "Run workflow". It takes the place of a tag and publishes nothing. The artifact `files-of-release` has all files with `SHA256SUMS`.

## On the day

1. Change the wording of all pages. For 0.1.0, nothing says before that day that somebody can install it. This changes the README, the website, the documentation and the texts of the packages at once:

   ```sh
   cargo xtask release wording              # shows what changes
   cargo xtask release wording 2027-01-31   # changes it, with this day
   ```

2. Store the interface that later releases are compared with, as [the page about it](api-stability.md#releases) says: `cargo xtask api release`.
3. Commit, and wait until the checks have passed. The pages say now that files are there, so do the next steps soon, and push to `main` only together with the tag.
4. Set the tag, which starts the workflow **Release**: `git tag v0.1.0`, then push it. The workflow refuses a tag that is not the version, texts that are not changed, and an old interface.
5. Look at the run and its files. Try some of them on a computer of your own.
6. Start the workflow **Publish** on the tag, with the version and the number of that run, which is in its address. Confirm it when GitHub asks: first for the crates, and when all of them are there, for the other places. It verifies the checksums and uploads these files.
7. Read the draft of the release at GitHub, which has the files and `SHA256SUMS`, and publish it. From then on, the commands in [installing](install.md) work.

For later releases there is nothing in the list of wordings, unless somebody makes a new one in `xtask/src/release/wording.toml`.

## If publishing stops

Start it again with the same values. Each part first asks what is there already, and goes on after that. The crates go up one after the other, each after those that it needs; crates.io lets somebody add only a few new names at once, so the first release can take some hours. **A version at crates.io or PyPI can never be replaced.** If a file is wrong, stop, and make a new version.

By hand, with the files of the run in a folder and on the commit of the tag:

```sh
cargo xtask release verify FOLDER
cargo xtask release publish FOLDER                       # says what would happen
cargo xtask release publish FOLDER --confirm 0.1.0       # uploads the crates
```

The script sends a crate only if Cargo makes the same file from the checkout as the one that was tested.

## On your own computer

These commands make the files for the present system, below `target/release-files`:

```sh
cargo xtask release crates        # all crates, each built from its packed file
cargo xtask release programs      # the command line and the language server
cargo xtask release library       # C and C++
cargo xtask release lua lua5.4    # the module for this Lua
cargo xtask release rockspec      # the description for LuaRocks
cargo xtask editor program        # the model editor
just python                       # the wheel, below target/python/wheels
just editor                       # the extension for Visual Studio Code
```

`sh xtask/try/programs.sh ARCHIVE`, `library.sh` and `lua.sh` beside it try a packed file as somebody else would, without Rust.

## Licences

Every archive has a file with the licences of all crates in it. The command line and the C library contain one crate, and the model editor for the desktop about 40, whose packages have no file with their licence, although they name it. For these, the file has the standard text of the licence with the authors from the manifest, and says openly that rustscape put it there and where the source is. A crate with another licence than MIT or Apache 2.0 and without a file ends the build.
