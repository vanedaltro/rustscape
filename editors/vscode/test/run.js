// Runs the tests inside of an editor with settings of its own:
//
//   VSCODE=path/to/the/program RUSTSCAPE_LSP=path/to/rustscape-lsp npm test
//
// With EXTENSION=file.vsix it tests a package instead of this directory.

"use strict";

const { spawnSync } = require("node:child_process");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");

const { VSCODE: editor, RUSTSCAPE_LSP: server, EXTENSION: extension } = process.env;
if (!editor) {
  console.error("set VSCODE to the program of the editor");
  process.exit(2);
}
// Short, because the editor puts a socket into it.
const place = fs.mkdtempSync(path.join(fs.realpathSync(os.tmpdir()), "rs-"));
const own = [`--user-data-dir=${place}/user`, `--extensions-dir=${place}/extensions`];
const project = path.join(place, "project");
fs.cpSync(path.join(__dirname, "project"), project, { recursive: true });
fs.mkdirSync(path.join(place, "user", "User"), { recursive: true });
const settings = {
  ...(server && { "rustscape.server.path": path.resolve(server) }),
  "telemetry.telemetryLevel": "off",
  "update.mode": "none",
};
fs.writeFileSync(path.join(place, "user", "User", "settings.json"), JSON.stringify(settings));

let tested = path.dirname(__dirname);
if (extension) {
  // A package is a ZIP file with the extension in one directory.
  const unpacked = path.join(place, "unpacked");
  fs.mkdirSync(unpacked);
  const file = path.resolve(extension);
  // Windows has no `unzip`, but its own `tar` reads such files.
  const [program, args] =
    process.platform === "win32"
      ? [path.join(process.env.SystemRoot, "System32", "tar.exe"), ["-xf", file, "-C", unpacked]]
      : ["unzip", ["-q", file, "-d", unpacked]];
  const done = spawnSync(program, args, { stdio: "inherit" });
  if (done.status !== 0) {
    process.exit(2);
  }
  tested = path.join(unpacked, "extension");
}
const { status } = spawnSync(
  editor,
  [
    ...own,
    "--disable-extensions",
    "--disable-gpu",
    "--disable-updates",
    "--disable-workspace-trust",
    "--skip-release-notes",
    "--skip-welcome",
    `--extensionDevelopmentPath=${tested}`,
    `--extensionTestsPath=${path.join(__dirname, "suite.js")}`,
    project,
  ],
  { stdio: "inherit", timeout: 120_000 },
);
try {
  fs.rmSync(place, { recursive: true, force: true, maxRetries: 5 });
} catch {
  // Programs of the editor can still be ending.
}
process.exit(status ?? 1);
