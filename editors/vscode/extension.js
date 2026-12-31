// Starts the language server and connects it with the editor.

"use strict";

const fs = require("node:fs");
const path = require("node:path");
const vscode = require("vscode");
const { LanguageClient } = require("vscode-languageclient/node");

const SECTION = "rustscape";

/** Texts of the library, which are in the server and not on a disk. */
const SCHEME = "rustscape";

let client;

/** The program of the setting, that in the extension, or that on the `PATH`. */
function program(context) {
  const chosen = vscode.workspace.getConfiguration(SECTION).get("server.path");
  if (chosen) {
    return chosen;
  }
  const name = process.platform === "win32" ? "rustscape-lsp.exe" : "rustscape-lsp";
  const own = path.join(context.extensionPath, "bin", name);
  return fs.existsSync(own) ? own : name;
}

/**
 * Libraries of native code. They go to the server only here, never with the
 * settings, which can come from the folder that is open. The scope `machine`
 * of the setting means that the editor takes it from the user alone.
 */
function libraries() {
  const paths = vscode.workspace.getConfiguration(SECTION).get("osdiLibraries") ?? [];
  return paths.flatMap((path) => ["--osdi", path]);
}

async function start(context) {
  const command = program(context);
  client = new LanguageClient(
    SECTION,
    "Rustscape",
    { command, args: ["--stdio", ...libraries()] },
    {
      documentSelector: [
        ...["scape", "verilog-a"].flatMap((language) => [
          { scheme: "file", language },
          { scheme: SCHEME, language },
        ]),
        // Tests beside models, whatever the editor calls the language of such files.
        { scheme: "file", pattern: "**/*.test.toml" },
      ],
      initializationOptions: vscode.workspace.getConfiguration(SECTION),
      synchronize: { configurationSection: SECTION },
    },
  );
  try {
    await client.start();
  } catch (error) {
    client = undefined;
    const hint = "Install `rustscape-lsp` or set `rustscape.server.path`.";
    // Not awaited: the message stays until somebody closes it.
    vscode.window.showErrorMessage(`Cannot start \`${command}\`: ${error.message ?? error}. ${hint}`);
  }
}

async function stop() {
  const old = client;
  client = undefined;
  await old?.stop();
}

async function activate(context) {
  const texts = {
    async provideTextDocumentContent(uri) {
      const text = await client?.sendRequest("rustscape/text", { uri: uri.toString() });
      return text ?? undefined;
    },
  };
  const restart = async () => {
    await stop();
    await start(context);
  };
  // The client makes `rustscape.runTests` itself, as a command of the server.
  const runTests = () => {
    const file = vscode.window.activeTextEditor?.document.uri;
    return file && vscode.commands.executeCommand("rustscape.runTests", file.toString());
  };
  context.subscriptions.push(
    vscode.workspace.registerTextDocumentContentProvider(SCHEME, texts),
    vscode.commands.registerCommand("rustscape.restart", restart),
    vscode.commands.registerCommand("rustscape.runTestsOfFile", runTests),
    vscode.workspace.onDidChangeConfiguration((change) => {
      const settings = ["server.path", "osdiLibraries"];
      if (settings.some((name) => change.affectsConfiguration(`${SECTION}.${name}`))) {
        return restart();
      }
    }),
  );
  await start(context);
}

module.exports = { activate, deactivate: stop };
