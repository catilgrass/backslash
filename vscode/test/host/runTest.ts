import * as assert from "node:assert/strict";
import * as fs from "node:fs";
import * as path from "node:path";
import * as vscode from "vscode";

interface HostResult {
  ok: boolean;
  error?: string;
  checks?: string[];
  diagnostics?: string[];
  symbols?: string[];
  hover?: string;
  definitionLine?: number;
  references?: number;
  completionLabels?: string[];
  dirty?: boolean;
  formattedText?: string;
}

function sleep(milliseconds: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, milliseconds));
}

async function waitFor<T>(
  description: string,
  probe: () => T | undefined | Promise<T | undefined>,
  timeoutMilliseconds = 20000,
): Promise<T> {
  const deadline = Date.now() + timeoutMilliseconds;
  while (Date.now() < deadline) {
    const value = await probe();
    if (value !== undefined) {
      return value;
    }
    await sleep(100);
  }
  throw new Error(`timeout waiting for ${description}`);
}

function positionOf(text: string, needle: string): vscode.Position {
  const offset = text.indexOf(needle);
  assert.notEqual(offset, -1, `missing ${needle}`);
  const before = text.slice(0, offset).split(/\r?\n/);
  return new vscode.Position(before.length - 1, before[before.length - 1].length);
}

function applyTextEdits(text: string, edits: readonly vscode.TextEdit[]): string {
  const lineStarts = [0];
  for (let index = 0; index < text.length; index += 1) {
    if (text[index] === "\n") {
      lineStarts.push(index + 1);
    }
  }
  const offsetOf = (position: vscode.Position): number =>
    (lineStarts[position.line] ?? text.length) + position.character;
  const ordered = [...edits].sort(
    (left, right) => offsetOf(right.range.start) - offsetOf(left.range.start),
  );
  let result = text;
  for (const edit of ordered) {
    const start = offsetOf(edit.range.start);
    const end = offsetOf(edit.range.end);
    result = result.slice(0, start) + edit.newText + result.slice(end);
  }
  return result;
}

export async function run(): Promise<void> {
  const root = vscode.workspace.workspaceFolders?.[0]?.uri.fsPath;
  assert.ok(root, "host test needs a workspace folder");
  const directory = path.join(root, ".cache", "backslash", "tmp", "lsp-host");
  fs.mkdirSync(directory, { recursive: true });
  const resultPath = path.join(directory, "result.json");
  const file = path.join(directory, "live.bsl");
  const uri = vscode.Uri.file(file);
  const invalid = 'namespace live;\nfn main() {\n    raw { /return 1; };\n}\n';
  const valid =
    'namespace live;\nuse std.exe;\nconst LIMIT = 2;\nfn helper(a: Int) -> Int {\n    let b = a + LIMIT;\n    return b;\n}\nfn main() {\n    let x = helper(LIMIT);\n    let y = x + 1;\n    tellraw(@a, "ok");\n}\n';
  const result: HostResult = { ok: false };
  try {
    fs.writeFileSync(file, invalid, "utf8");
    const extension = vscode.extensions.getExtension("backslash-dev.backslash-vscode");
    assert.ok(extension, "extension is not installed in the development host");
    await extension.activate();
    const document = await vscode.workspace.openTextDocument(uri);
    const editor = await vscode.window.showTextDocument(document);
    const initial = await waitFor("live diagnostic", () => {
      const diagnostics = vscode.languages.getDiagnostics(uri);
      return diagnostics.length > 0 ? diagnostics : undefined;
    });
    result.diagnostics = initial.map((diagnostic) => String(diagnostic.code));
    assert.ok(initial.some((diagnostic) => diagnostic.code === "BSL3104"));
    const edited = await editor.edit((builder) =>
      builder.replace(
        new vscode.Range(0, 0, document.lineCount, 0),
        valid,
      ),
    );
    assert.equal(edited, true);
    result.dirty = document.isDirty;
    assert.equal(document.isDirty, true);
    await waitFor("diagnostics cleared", () => {
      const diagnostics = vscode.languages.getDiagnostics(uri);
      return diagnostics.length === 0 ? true : undefined;
    });
    const symbols = await waitFor("document symbols", async () => {
      const provider = await vscode.commands.executeCommand<vscode.DocumentSymbol[]>(
        "vscode.executeDocumentSymbolProvider",
        uri,
      );
      return provider.length > 0 ? provider : undefined;
    });
    result.symbols = symbols.map((symbol) => symbol.name);
    assert.ok(result.symbols.includes("helper"));
    assert.ok(result.symbols.includes("main"));

    const helperPosition = positionOf(valid, "helper(LIMIT)");
    const hover = await waitFor("hover", async () => {
      const providers = await vscode.commands.executeCommand<vscode.Hover[]>(
        "vscode.executeHoverProvider",
        uri,
        helperPosition,
      );
      return providers.length > 0 ? providers : undefined;
    });
    result.hover = hover
      .flatMap((provider) => provider.contents)
      .map((content) =>
        typeof content === "string"
          ? content
          : "value" in content
            ? content.value
            : String(content),
      )
      .join("\n");
    assert.ok(result.hover.includes("fn helper(a: Int) -> Int"));

    const definitions = await waitFor("definition", async () => {
      const found = await vscode.commands.executeCommand<(vscode.Location | vscode.LocationLink)[]>(
        "vscode.executeDefinitionProvider",
        uri,
        helperPosition,
      );
      return found.length > 0 ? found : undefined;
    });
    const definition = definitions[0];
    const definitionRange = "targetRange" in definition ? definition.targetRange : definition.range;
    result.definitionLine = definitionRange.start.line;
    assert.equal(definitionRange.start.line, 3);

    const references = await waitFor("references", async () => {
      const found = await vscode.commands.executeCommand<vscode.Location[]>(
        "vscode.executeReferenceProvider",
        uri,
        helperPosition,
      );
      return found.length > 0 ? found : undefined;
    });
    result.references = references.length;
    assert.ok(references.length >= 2);

    const completionPosition = new vscode.Position(9, 4);
    const completion = await waitFor("completion", async () => {
      const list = await vscode.commands.executeCommand<vscode.CompletionList>(
        "vscode.executeCompletionItemProvider",
        uri,
        completionPosition,
      );
      return list.items.length > 0 ? list : undefined;
    });
    result.completionLabels = completion.items.map((item) =>
      typeof item.label === "string" ? item.label : item.label.label,
    );
    assert.ok(result.completionLabels.includes("x"));
    assert.ok(result.completionLabels.includes("helper"));
    assert.ok(result.completionLabels.includes("LIMIT"));

    const highlights = await waitFor("document highlights", async () => {
      const found = await vscode.commands.executeCommand<vscode.DocumentHighlight[]>(
        "vscode.executeDocumentHighlights",
        uri,
        helperPosition,
      );
      return found.length >= 2 ? found : undefined;
    });
    assert.ok(highlights.length >= 2);

    const selections = await waitFor("selection ranges", async () => {
      const found = await vscode.commands.executeCommand<vscode.SelectionRange[]>(
        "vscode.executeSelectionRangeProvider",
        uri,
        [helperPosition],
      );
      return found.length > 0 ? found : undefined;
    });
    assert.ok(selections[0].parent !== undefined);

    const signaturePosition = new vscode.Position(
      helperPosition.line,
      helperPosition.character + "helper(".length,
    );
    const signature = await waitFor("signature help", async () => {
      const help = await vscode.commands.executeCommand<vscode.SignatureHelp | undefined>(
        "vscode.executeSignatureHelpProvider",
        uri,
        signaturePosition,
        ",",
      );
      return help !== undefined && help.signatures.length > 0 ? help : undefined;
    });
    assert.ok(signature.signatures[0].label.includes("helper(a: Int)"));
    assert.equal(signature.signatures[0].parameters?.length, 1);

    const folding = await waitFor("folding ranges", async () => {
      const found = await vscode.commands.executeCommand<vscode.FoldingRange[]>(
        "vscode.executeFoldingRangeProvider",
        uri,
      );
      return found.length > 0 ? found : undefined;
    });
    assert.ok(folding.length > 0);

    const formatting = await waitFor("formatting edits", async () => {
      const edits = await vscode.commands.executeCommand<vscode.TextEdit[] | undefined>(
        "vscode.executeFormatDocumentProvider",
        uri,
        { tabSize: 2, insertSpaces: true },
      );
      return edits !== undefined && edits.length > 0 ? edits : undefined;
    });
    result.formattedText = applyTextEdits(valid, formatting);
    assert.ok(result.formattedText.includes("  let b = a + LIMIT;"));

    const workspaceSymbols = await waitFor("workspace symbols", async () => {
      const found = await vscode.commands.executeCommand<vscode.SymbolInformation[]>(
        "vscode.executeWorkspaceSymbolProvider",
        "helper",
      );
      return found.length > 0 ? found : undefined;
    });
    assert.ok(workspaceSymbols.some((symbol) => symbol.name === "helper"));

    const quickFile = path.join(directory, "quick.bsl");
    const quickUri = vscode.Uri.file(quickFile);
    fs.writeFileSync(quickFile, 'namespace quick;\nfn main() {\n    tellraw(@a, "bad");\n}\n', "utf8");
    const quickDocument = await vscode.workspace.openTextDocument(quickUri);
    await vscode.window.showTextDocument(quickDocument);
    const quickDiagnostic = await waitFor("missing import diagnostic", () => {
      const diagnostic = vscode.languages
        .getDiagnostics(quickUri)
        .find((entry) => entry.code === "BSL3006");
      return diagnostic;
    });
    const quickFixes = await waitFor("quick fix action", async () => {
      const found = await vscode.commands.executeCommand<vscode.CodeAction[]>(
        "vscode.executeCodeActionProvider",
        quickUri,
        quickDiagnostic.range,
        vscode.CodeActionKind.QuickFix.value,
      );
      return found.some((action) => action.title === "Add `use std.exe`") ? found : undefined;
    });
    const quickFix = quickFixes.find((action) => action.title === "Add `use std.exe`");
    assert.ok(quickFix?.edit !== undefined && (quickFix.edit.entries().length ?? 0) > 0);

    result.checks = [
      "didOpen live diagnostic BSL3104",
      "unsaved didChange clears diagnostics",
      "native document symbols",
      "hover signature",
      "definition to helper line",
      "references >= 2",
      "contextual completion",
      "document highlights",
      "selection ranges",
      "signature help",
      "folding ranges",
      "format document",
      "workspace symbols",
      "missing-import quick fix",
    ];
    result.ok = true;
    await vscode.commands.executeCommand("workbench.action.closeAllEditors");
  } catch (error) {
    result.error = error instanceof Error ? error.stack ?? error.message : String(error);
    throw error;
  } finally {
    fs.writeFileSync(resultPath, `${JSON.stringify(result, null, 2)}\n`, "utf8");
  }
}
