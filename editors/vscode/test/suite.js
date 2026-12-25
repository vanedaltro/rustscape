// Runs inside of the editor.

"use strict";

const assert = require("node:assert/strict");
const vscode = require("vscode");

async function until(what, check) {
  for (let left = 300; left > 0; left -= 1) {
    const found = await check();
    if (found) {
      return found;
    }
    await new Promise((resolve) => setTimeout(resolve, 100));
  }
  throw new Error(`waited in vain for ${what}`);
}

function find(document, text) {
  const start = document.getText().indexOf(text);
  assert.notEqual(start, -1);
  return document.positionAt(start);
}

async function run() {
  const folder = vscode.workspace.workspaceFolders[0].uri;
  const load = vscode.Uri.joinPath(folder, "load.scape");
  const bench = vscode.Uri.joinPath(folder, "bench.scape");
  const document = await vscode.workspace.openTextDocument(load);
  assert.equal(document.languageId, "scape");
  const window = await vscode.window.showTextDocument(document);

  // A mistake in units shows while typing, at the expression.
  const place = find(document, "v ==");
  await window.edit((edit) => edit.insert(place, "i + "));
  const [message] = await until("a message", () => {
    const list = vscode.languages.getDiagnostics(load);
    return list.length > 0 && list;
  });
  assert.equal(message.code, "unit-mismatch");
  assert.match(message.message, /`A`/);
  assert.match(message.message, /`V`/);
  assert.equal(message.range.start.line, place.line);
  await window.edit((edit) => edit.delete(new vscode.Range(place, place.translate(0, 4))));
  await until("the message to go", () => vscode.languages.getDiagnostics(load).length === 0);

  // Programs in Verilog-AMS have messages as well.
  const compare = vscode.Uri.joinPath(folder, "compare.vams");
  const program = await vscode.workspace.openTextDocument(compare);
  assert.equal(program.languageId, "verilog-a");
  const other = await vscode.window.showTextDocument(program);
  const word = find(program, "level, 1");
  await other.edit((edit) => edit.insert(word, "x"));
  const [unknown] = await until("a message about the program", () => {
    const list = vscode.languages.getDiagnostics(compare);
    return list.length > 0 && list;
  });
  assert.equal(unknown.code, "unknown-name");
  await other.edit((edit) => edit.delete(new vscode.Range(word, word.translate(0, 1))));
  await until("that message to go", () => vscode.languages.getDiagnostics(compare).length === 0);

  // The folder names a library of native code in its settings, without effect.
  const settings = vscode.workspace.getConfiguration("rustscape");
  assert.deepEqual(settings.get("osdiLibraries"), []);

  const ask = (command, ...rest) => vscode.commands.executeCommand(command, ...rest);
  const name = find(document, "rating;");
  const hovers = await ask("vscode.executeHoverProvider", load, name);
  const shown = hovers.flatMap((hover) => hover.contents.map((part) => part.value)).join("\n");
  assert.match(shown, /Unit: `kOhm`/);
  const list = await ask("vscode.executeCompletionItemProvider", load, name);
  assert.ok(list.items.some((item) => (item.label.label ?? item.label) === "rating"));
  const places = await ask("vscode.executeReferenceProvider", load, name);
  assert.equal(places.length, 3);
  const edits = await ask("vscode.executeFormatDocumentProvider", load, { tabSize: 2, insertSpaces: true });
  assert.ok(edits === undefined || Array.isArray(edits));

  // The library has texts, though it is not on the disk.
  const user = await vscode.workspace.openTextDocument(bench);
  const target = await ask("vscode.executeDefinitionProvider", bench, find(user, "reference;"));
  assert.equal(target[0].uri.scheme, "rustscape");
  const text = await vscode.workspace.openTextDocument(target[0].uri);
  assert.equal(text.getText(target[0].range), "reference");
  assert.equal(text.languageId, "scape");

  const change = await ask("vscode.executeDocumentRenameProvider", load, name, "resistance");
  assert.ok(await vscode.workspace.applyEdit(change));
  assert.ok(user.getText().includes("load(resistance = {1, 'Ohm'})"));
  assert.ok(document.getText().includes("v == i*resistance;"));
  assert.ok(!document.getText().includes("rating"));

  // After a new start, the server knows the texts that are not saved.
  await ask("rustscape.restart");
  const again = await ask("vscode.executeReferenceProvider", load, find(document, "resistance;"));
  assert.equal(again.length, 3);
  assert.deepEqual(vscode.languages.getDiagnostics().flatMap(([, found]) => found), []);
  await vscode.workspace.saveAll();
  console.log("the extension works");
}

module.exports = { run };
