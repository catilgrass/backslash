import * as path from "node:path";
import { execFile, spawn, type ChildProcessWithoutNullStreams } from "node:child_process";
import { statSync } from "node:fs";
import * as vscode from "vscode";

import { byteSpanToRange } from "./coordinates";
import {
  LSP_CONFIGURATION_KEYS,
  LspMessageParser,
  LspSession,
  encodeLspMessage,
  lspConfigurationChanged,
  lspCompletionTextEdit,
  workspaceFileChangeType,
  type WorkspaceFileChangeKind,
  type LspMessage,
} from "./lsp";
import { parseJsonLines, type DiagnosticRecord, type SummaryRecord } from "./protocol";
import { discoverBsc, discoverLsp, resolveOutputDirectory, workingDirectory } from "./settings";
import {
  DocumentSession,
  type BuildOutcome,
  type CheckOutcome,
  type RequestIdentity,
} from "./session";

const MAX_BUFFER = 8 * 1024 * 1024;
const sessions = new Map<string, DocumentSession>();
let diagnosticCollection: vscode.DiagnosticCollection;
let outputChannel: vscode.OutputChannel;
let statusItem: vscode.StatusBarItem;
const lspHandles = new Map<string, LspHandle>();
const reportedLspIssues = new Set<string>();
const SEMANTIC_TOKEN_TYPES = [
  "namespace",
  "function",
  "variable",
  "parameter",
  "property",
  "keyword",
  "string",
  "number",
];
const SEMANTIC_TOKEN_MODIFIERS: string[] = [];

interface ProcessResult {
  exitCode: number;
  stdout: string;
  stderr: string;
  launchError?: string;
}

interface CommandContext {
  bscPath: string;
  cwd: string;
  outputDirectory: string | undefined;
}

interface LspContext {
  key: string;
  lspPath: string;
  cwd: string;
  rootUri: string | undefined;
}

interface LspHandle {
  key: string;
  process: ChildProcessWithoutNullStreams;
  session: LspSession;
  parser: LspMessageParser;
  ready: Promise<boolean>;
  announced: Set<string>;
  failed: boolean;
}

type MachineRun =
  | { ok: true; diagnostics: DiagnosticRecord[]; summary: SummaryRecord }
  | { ok: false; reason: string };

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

function isFile(candidate: string): boolean {
  try {
    return statSync(candidate).isFile();
  } catch {
    return false;
  }
}

function pathDirectories(): string[] {
  const raw = process.env.PATH ?? process.env.Path ?? "";
  return raw.split(path.delimiter).filter((entry) => entry.length > 0);
}

function ensureSession(document: vscode.TextDocument): DocumentSession {
  const key = document.uri.toString();
  const text = document.getText();
  let session = sessions.get(key);
  if (session === undefined) {
    session = new DocumentSession(key, document.version, text);
    sessions.set(key, session);
  } else if (session.version !== document.version || session.text !== text) {
    session.edit(document.version, text);
    diagnosticCollection.delete(document.uri);
  }
  return session;
}

function showIssue(prefix: string, message: string): void {
  outputChannel.appendLine(`${prefix}: ${message}`);
  void vscode.window.showErrorMessage(`Backslash: ${message}`, "Show Output").then((choice) => {
    if (choice === "Show Output") {
      outputChannel.show(true);
    }
  });
}

function ensureTrusted(): boolean {
  if (vscode.workspace.isTrusted) {
    return true;
  }
  outputChannel.appendLine("command refused: workspace is not trusted; bsc was not executed");
  void vscode.window.showWarningMessage("Backslash: this workspace is not trusted; bsc was not executed.");
  return false;
}

function documentFor(resource: vscode.Uri | undefined): vscode.TextDocument | undefined {
  let document: vscode.TextDocument | undefined;
  if (resource !== undefined) {
    const key = resource.toString();
    document = vscode.workspace.textDocuments.find((candidate) => candidate.uri.toString() === key);
  }
  document ??= vscode.window.activeTextEditor?.document;
  if (document === undefined || document.languageId !== "backslash") {
    void vscode.window.showWarningMessage("Backslash: open a .bsl file first.");
    return undefined;
  }
  return document;
}

function refreshStatus(): void {
  const document = vscode.window.activeTextEditor?.document;
  if (document === undefined || document.languageId !== "backslash") {
    statusItem.hide();
    return;
  }
  const session = ensureSession(document);
  statusItem.text = `Backslash: ${session.status}`;
  statusItem.tooltip = "Click to check the current backslash snapshot";
  statusItem.show();
}

function contextFor(document: vscode.TextDocument): CommandContext {
  const folder = vscode.workspace.getWorkspaceFolder(document.uri);
  const folderPath = folder?.uri.fsPath;
  const config = vscode.workspace.getConfiguration("backslash", document.uri);
  const configured = config.get<string>("bscPath", "");
  const configuredOutput = config.get<string>("outputDirectory", "");
  const discovery = discoverBsc(
    configured,
    folderPath,
    pathDirectories(),
    process.platform,
    isFile,
  );
  if (!discovery.ok || discovery.path === undefined) {
    throw new Error(discovery.message ?? "cannot resolve the bsc executable");
  }
  const cwd = workingDirectory(document.uri.fsPath, folderPath);
  return {
    bscPath: discovery.path,
    cwd,
    outputDirectory: resolveOutputDirectory(configuredOutput, cwd),
  };
}

function reportLspIssue(key: string, message: string): void {
  const marker = `${key}\u0000${message}`;
  if (reportedLspIssues.has(marker)) {
    return;
  }
  reportedLspIssues.add(marker);
  outputChannel.appendLine(`bsc-lsp unavailable: ${message}`);
}

function lspContextFor(document: vscode.TextDocument): LspContext {
  const folder = vscode.workspace.getWorkspaceFolder(document.uri);
  const folderPath = folder?.uri.fsPath;
  const config = vscode.workspace.getConfiguration("backslash", document.uri);
  const configuredBsc = config.get<string>("bscPath", "");
  const bsc = discoverBsc(configuredBsc, folderPath, pathDirectories(), process.platform, isFile);
  const configuredLsp = config.get<string>("lspPath", "");
  const lsp = discoverLsp(
    configuredLsp,
    bsc.ok ? bsc.path : undefined,
    folderPath,
    pathDirectories(),
    process.platform,
    isFile,
  );
  if (!lsp.ok || lsp.path === undefined) {
    throw new Error(lsp.message ?? "cannot resolve the bsc-lsp executable");
  }
  const cwd = workingDirectory(document.uri.fsPath, folderPath);
  return {
    key: `${process.platform}|${lsp.path}|${cwd}`,
    lspPath: lsp.path,
    cwd,
    rootUri: folder?.uri.toString(),
  };
}

function asRecord(value: unknown): Record<string, unknown> | undefined {
  return value !== null && typeof value === "object" && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : undefined;
}

function asNumber(value: unknown): number | undefined {
  return typeof value === "number" && Number.isFinite(value) ? value : undefined;
}

function lspRange(value: unknown): vscode.Range | undefined {
  const range = asRecord(value);
  const start = asRecord(range?.start);
  const end = asRecord(range?.end);
  if (start === undefined || end === undefined) {
    return undefined;
  }
  const startLine = asNumber(start.line);
  const startCharacter = asNumber(start.character);
  const endLine = asNumber(end.line);
  const endCharacter = asNumber(end.character);
  if (
    startLine === undefined ||
    startCharacter === undefined ||
    endLine === undefined ||
    endCharacter === undefined ||
    startLine < 0 ||
    startCharacter < 0 ||
    endLine < 0 ||
    endCharacter < 0
  ) {
    return undefined;
  }
  return new vscode.Range(startLine, startCharacter, endLine, endCharacter);
}

function applyLspDiagnostics(value: unknown): void {
  const params = asRecord(value);
  const uri = params?.uri;
  if (typeof uri !== "string") {
    return;
  }
  const raw = Array.isArray(params?.diagnostics) ? params.diagnostics : undefined;
  if (raw === undefined) {
    return;
  }
  const diagnostics: vscode.Diagnostic[] = [];
  for (const item of raw) {
    const record = asRecord(item);
    if (record === undefined || typeof record.message !== "string") {
      continue;
    }
    const range = lspRange(record.range);
    if (range === undefined) {
      continue;
    }
    const severityValue = asNumber(record.severity);
    const severity =
      severityValue === 1
        ? vscode.DiagnosticSeverity.Error
        : severityValue === 2
          ? vscode.DiagnosticSeverity.Warning
          : severityValue === 3
            ? vscode.DiagnosticSeverity.Information
            : severityValue === 4
              ? vscode.DiagnosticSeverity.Hint
              : vscode.DiagnosticSeverity.Error;
    const diagnostic = new vscode.Diagnostic(range, record.message, severity);
    if (typeof record.code === "string" || typeof record.code === "number") {
      diagnostic.code = record.code;
    }
    diagnostic.source = typeof record.source === "string" ? record.source : "backslash";
    diagnostics.push(diagnostic);
  }
  diagnosticCollection.set(vscode.Uri.parse(uri), diagnostics);
}

function initializeLsp(handle: LspHandle, context: LspContext): Promise<boolean> {
  return (async () => {
    try {
      const result = await handle.session.request("initialize", {
        processId: process.pid,
        rootUri: context.rootUri ?? null,
        capabilities: {
          general: { positionEncodings: ["utf-16"] },
          textDocument: {
            documentSymbol: { hierarchicalDocumentSymbolSupport: true },
            publishDiagnostics: { relatedInformation: false, versionSupport: true },
          },
        },
      });
      const capabilities = asRecord(asRecord(result)?.capabilities);
      if (capabilities === undefined) {
        throw new Error("initialize response has no capabilities");
      }
      handle.session.notify("initialized", {});
      return true;
    } catch (error) {
      handle.failed = true;
      const reason = errorMessage(error);
      reportLspIssue(handle.key, reason);
      handle.process.kill();
      return false;
    }
  })();
}

function startLsp(context: LspContext): LspHandle | undefined {
  let child: ChildProcessWithoutNullStreams;
  try {
    child = spawn(context.lspPath, [], {
      cwd: context.cwd,
      stdio: ["pipe", "pipe", "pipe"],
      windowsHide: true,
    });
  } catch (error) {
    reportLspIssue(context.key, errorMessage(error));
    return undefined;
  }
  const session = new LspSession((message) => {
    child.stdin.write(encodeLspMessage(message));
  });
  const handle: LspHandle = {
    key: context.key,
    process: child,
    session,
    parser: new LspMessageParser(),
    ready: Promise.resolve(false),
    announced: new Set<string>(),
    failed: false,
  };
  session.onNotification((message: LspMessage) => {
    if (message.method === "textDocument/publishDiagnostics") {
      applyLspDiagnostics(message.params);
      return;
    }
    if (message.method === "window/showMessage") {
      const params = asRecord(message.params);
      const text = typeof params?.message === "string" ? params.message : undefined;
      if (text === undefined) {
        return;
      }
      const type = asNumber(params?.type);
      if (type === 1) {
        void vscode.window.showErrorMessage(text);
      } else if (type === 2) {
        void vscode.window.showWarningMessage(text);
      } else if (type === 3) {
        void vscode.window.showInformationMessage(text);
      }
    }
  });
  child.stdout.on("data", (chunk: Buffer) => {
    try {
      for (const message of handle.parser.push(chunk)) {
        session.handle(message);
      }
    } catch (error) {
      handle.failed = true;
      reportLspIssue(context.key, errorMessage(error));
      child.kill();
    }
  });
  child.stderr.on("data", (chunk: Buffer) => {
    const text = chunk.toString("utf8").trimEnd();
    if (text.length > 0) {
      outputChannel.appendLine(`[bsc-lsp] ${text}`);
    }
  });
  child.on("error", (error) => {
    handle.failed = true;
    session.failPending(error.message);
    reportLspIssue(context.key, error.message);
  });
  child.on("exit", (code, signal) => {
    handle.failed = true;
    session.failPending(`bsc-lsp exited (${code ?? signal ?? "unknown"})`);
    if (code !== null && code !== 0) {
      outputChannel.appendLine(`bsc-lsp exited with code ${code}`);
    }
    for (const uri of handle.announced) {
      diagnosticCollection.delete(vscode.Uri.parse(uri));
    }
    handle.announced.clear();
    if (lspHandles.get(context.key) === handle) {
      lspHandles.delete(context.key);
    }
  });
  handle.ready = initializeLsp(handle, context);
  return handle;
}

function announceDocument(handle: LspHandle, document: vscode.TextDocument): void {
  const uri = document.uri.toString();
  if (handle.announced.has(uri)) {
    handle.session.notify("textDocument/didChange", {
      textDocument: { uri, version: document.version },
      contentChanges: [{ text: document.getText() }],
    });
  } else {
    handle.announced.add(uri);
    handle.session.notify("textDocument/didOpen", {
      textDocument: {
        uri,
        languageId: "backslash",
        version: document.version,
        text: document.getText(),
      },
    });
  }
}

async function syncLspDocument(document: vscode.TextDocument): Promise<LspHandle | undefined> {
  if (document.languageId !== "backslash") {
    return undefined;
  }
  if (!vscode.workspace.isTrusted) {
    reportLspIssue("trust", "workspace is not trusted; bsc-lsp was not started");
    return undefined;
  }
  const enabled = vscode.workspace
    .getConfiguration("backslash", document.uri)
    .get<boolean>("lsp.enabled", true);
  if (!enabled) {
    return undefined;
  }
  let context: LspContext;
  try {
    context = lspContextFor(document);
  } catch (error) {
    reportLspIssue(document.uri.toString(), errorMessage(error));
    return undefined;
  }
  let handle = lspHandles.get(context.key);
  if (handle === undefined) {
    handle = startLsp(context);
    if (handle === undefined) {
      return undefined;
    }
    lspHandles.set(context.key, handle);
  }
  const ready = await handle.ready;
  if (!ready || handle.failed) {
    return undefined;
  }
  announceDocument(handle, document);
  return handle;
}

function closeLspDocument(document: vscode.TextDocument): void {
  const uri = document.uri.toString();
  for (const handle of lspHandles.values()) {
    if (handle.announced.delete(uri)) {
      handle.session.notify("textDocument/didClose", { textDocument: { uri } });
    }
  }
}

function stopAllLsp(reason: string): void {
  const handles = [...lspHandles.values()];
  lspHandles.clear();
  for (const handle of handles) {
    handle.failed = true;
    handle.session.failPending(reason);
    for (const uri of handle.announced) {
      diagnosticCollection.delete(vscode.Uri.parse(uri));
    }
    handle.announced.clear();
    handle.process.kill();
  }
}

function notifyWorkspaceFileChange(uri: vscode.Uri, kind: WorkspaceFileChangeKind): void {
  const type = workspaceFileChangeType(kind);
  for (const handle of lspHandles.values()) {
    handle.session.notify("workspace/didChangeWatchedFiles", {
      changes: [{ uri: uri.toString(), type }],
    });
  }
}

function lspSymbolKind(kind: number): vscode.SymbolKind {
  return kind >= 1 && kind <= 26 ? (kind - 1) : vscode.SymbolKind.Variable;
}

function lspDocumentSymbols(value: unknown): vscode.DocumentSymbol[] {
  if (!Array.isArray(value)) {
    return [];
  }
  const symbols: vscode.DocumentSymbol[] = [];
  for (const item of value) {
    const record = asRecord(item);
    if (record === undefined || typeof record.name !== "string") {
      continue;
    }
    const range = lspRange(record.range);
    const selectionRange = lspRange(record.selectionRange);
    const kind = asNumber(record.kind);
    if (range === undefined || selectionRange === undefined || kind === undefined) {
      continue;
    }
    const detail = typeof record.detail === "string" ? record.detail : "";
    const symbol = new vscode.DocumentSymbol(
      record.name,
      detail,
      lspSymbolKind(kind),
      range,
      selectionRange,
    );
    symbol.children = lspDocumentSymbols(record.children);
    symbols.push(symbol);
  }
  return symbols;
}

async function provideLspDocumentSymbols(
  document: vscode.TextDocument,
): Promise<vscode.DocumentSymbol[]> {
  const handle = await syncLspDocument(document);
  if (handle === undefined) {
    return [];
  }
  try {
    const result = await handle.session.request("textDocument/documentSymbol", {
      textDocument: { uri: document.uri.toString() },
    });
    return lspDocumentSymbols(result);
  } catch (error) {
    reportLspIssue(`documentSymbol:${handle.key}`, errorMessage(error));
    return [];
  }
}

async function lspDocumentRequest(
  document: vscode.TextDocument,
  method: string,
  params: Record<string, unknown>,
): Promise<unknown> {
  const handle = await syncLspDocument(document);
  if (handle === undefined) {
    return undefined;
  }
  try {
    return await handle.session.request(method, {
      textDocument: { uri: document.uri.toString() },
      ...params,
    });
  } catch (error) {
    reportLspIssue(`${method}:${handle.key}`, errorMessage(error));
    return undefined;
  }
}

function lspLocations(value: unknown): vscode.Location[] {
  const raw = Array.isArray(value) ? value : value === null || value === undefined ? [] : [value];
  const locations: vscode.Location[] = [];
  for (const item of raw) {
    const record = asRecord(item);
    const uri = record?.uri;
    const range = lspRange(record?.range);
    if (typeof uri !== "string" || range === undefined) {
      continue;
    }
    locations.push(new vscode.Location(vscode.Uri.parse(uri), range));
  }
  return locations;
}

function lspCompletionKind(kind: number): vscode.CompletionItemKind {
  return kind >= 1 && kind <= 25 ? (kind - 1) : vscode.CompletionItemKind.Text;
}

async function provideLspHover(
  document: vscode.TextDocument,
  position: vscode.Position,
): Promise<vscode.Hover | undefined> {
  const result = await lspDocumentRequest(document, "textDocument/hover", {
    position: { line: position.line, character: position.character },
  });
  const record = asRecord(result);
  const contents = asRecord(record?.contents);
  if (typeof contents?.value !== "string") {
    return undefined;
  }
  const range = lspRange(record?.range);
  const markdown = new vscode.MarkdownString(contents.value);
  return range === undefined ? new vscode.Hover(markdown) : new vscode.Hover(markdown, range);
}

async function provideLspDefinition(
  document: vscode.TextDocument,
  position: vscode.Position,
): Promise<vscode.Location[]> {
  const result = await lspDocumentRequest(document, "textDocument/definition", {
    position: { line: position.line, character: position.character },
  });
  return lspLocations(result);
}

async function provideLspReferences(
  document: vscode.TextDocument,
  position: vscode.Position,
  context: vscode.ReferenceContext,
): Promise<vscode.Location[]> {
  const result = await lspDocumentRequest(document, "textDocument/references", {
    position: { line: position.line, character: position.character },
    context: { includeDeclaration: context.includeDeclaration },
  });
  return lspLocations(result);
}

async function provideLspCompletion(
  document: vscode.TextDocument,
  position: vscode.Position,
): Promise<vscode.CompletionList> {
  const result = await lspDocumentRequest(document, "textDocument/completion", {
    position: { line: position.line, character: position.character },
  });
  const list = asRecord(result);
  const raw = Array.isArray(list?.items) ? list.items : [];
  const items: vscode.CompletionItem[] = [];
  for (const entry of raw) {
    const item = asRecord(entry);
    if (item === undefined) {
      continue;
    }
    const label = item.label;
    if (typeof label !== "string") {
      continue;
    }
    const kind = asNumber(item.kind);
    const completion = new vscode.CompletionItem(
      label,
      kind === undefined ? vscode.CompletionItemKind.Text : lspCompletionKind(kind),
    );
    if (typeof item.detail === "string") {
      completion.detail = item.detail;
    }
    if (typeof item.sortText === "string") {
      completion.sortText = item.sortText;
    }
    const edit = lspCompletionTextEdit(item.textEdit);
    if (edit !== undefined) {
      completion.range = new vscode.Range(
        edit.range.start.line,
        edit.range.start.character,
        edit.range.end.line,
        edit.range.end.character,
      );
      if (edit.newText !== label) {
        completion.insertText = edit.newText;
      }
    }
    items.push(completion);
  }
  return new vscode.CompletionList(items, list?.isIncomplete === true);
}

function lspWorkspaceEdit(value: unknown): vscode.WorkspaceEdit | undefined {
  const changes = asRecord(asRecord(value)?.changes);
  if (changes === undefined) {
    return undefined;
  }
  const edit = new vscode.WorkspaceEdit();
  for (const [uri, entries] of Object.entries(changes)) {
    if (!Array.isArray(entries)) {
      continue;
    }
    const edits: vscode.TextEdit[] = [];
    for (const entry of entries) {
      const record = asRecord(entry);
      const range = lspRange(record?.range);
      const newText = record?.newText;
      if (range === undefined || typeof newText !== "string") {
        continue;
      }
      edits.push(vscode.TextEdit.replace(range, newText));
    }
    edit.set(vscode.Uri.parse(uri), edits);
  }
  return edit;
}

async function provideLspRename(
  document: vscode.TextDocument,
  position: vscode.Position,
  newName: string,
): Promise<vscode.WorkspaceEdit | undefined> {
  const result = await lspDocumentRequest(document, "textDocument/rename", {
    position: { line: position.line, character: position.character },
    newName,
  });
  return lspWorkspaceEdit(result);
}

async function provideLspPrepareRename(
  document: vscode.TextDocument,
  position: vscode.Position,
): Promise<{ range: vscode.Range; placeholder: string } | undefined> {
  const result = await lspDocumentRequest(document, "textDocument/prepareRename", {
    position: { line: position.line, character: position.character },
  });
  const record = asRecord(result);
  const range = lspRange(record?.range);
  const placeholder = record?.placeholder;
  if (range === undefined || typeof placeholder !== "string") {
    return undefined;
  }
  return { range, placeholder };
}

async function provideLspDocumentHighlights(
  document: vscode.TextDocument,
  position: vscode.Position,
): Promise<vscode.DocumentHighlight[]> {
  const result = await lspDocumentRequest(document, "textDocument/documentHighlight", {
    position: { line: position.line, character: position.character },
  });
  if (!Array.isArray(result)) {
    return [];
  }
  const highlights: vscode.DocumentHighlight[] = [];
  for (const entry of result) {
    const record = asRecord(entry);
    const range = lspRange(record?.range);
    const kind = asNumber(record?.kind);
    if (range === undefined) {
      continue;
    }
    const highlightKind =
      kind === 3
        ? vscode.DocumentHighlightKind.Write
        : kind === 2
          ? vscode.DocumentHighlightKind.Read
          : vscode.DocumentHighlightKind.Text;
    highlights.push(new vscode.DocumentHighlight(range, highlightKind));
  }
  return highlights;
}

async function provideLspSignatureHelp(
  document: vscode.TextDocument,
  position: vscode.Position,
): Promise<vscode.SignatureHelp | undefined> {
  const result = await lspDocumentRequest(document, "textDocument/signatureHelp", {
    position: { line: position.line, character: position.character },
    context: { triggerKind: 1, isRetrigger: false },
  });
  const record = asRecord(result);
  const rawSignatures = Array.isArray(record?.signatures) ? record.signatures : [];
  const signatures: vscode.SignatureInformation[] = [];
  for (const entry of rawSignatures) {
    const signature = asRecord(entry);
    const label = signature?.label;
    if (typeof label !== "string") {
      continue;
    }
    const information = new vscode.SignatureInformation(label);
    const rawParameters = Array.isArray(signature?.parameters) ? signature.parameters : [];
    information.parameters = rawParameters.flatMap((parameter) => {
      const parameterRecord = asRecord(parameter);
      return typeof parameterRecord?.label === "string"
        ? [new vscode.ParameterInformation(parameterRecord.label)]
        : [];
    });
    signatures.push(information);
  }
  if (signatures.length === 0) {
    return undefined;
  }
  const help = new vscode.SignatureHelp();
  help.signatures = signatures;
  help.activeSignature = asNumber(record?.activeSignature) ?? 0;
  help.activeParameter = asNumber(record?.activeParameter) ?? 0;
  return help;
}

async function provideLspFoldingRanges(
  document: vscode.TextDocument,
): Promise<vscode.FoldingRange[]> {
  const result = await lspDocumentRequest(document, "textDocument/foldingRange", {});
  if (!Array.isArray(result)) {
    return [];
  }
  const ranges: vscode.FoldingRange[] = [];
  for (const entry of result) {
    const record = asRecord(entry);
    const startLine = asNumber(record?.startLine);
    const endLine = asNumber(record?.endLine);
    if (startLine === undefined || endLine === undefined || endLine <= startLine) {
      continue;
    }
    const kind =
      record?.kind === "region"
        ? vscode.FoldingRangeKind.Region
        : record?.kind === "comment"
          ? vscode.FoldingRangeKind.Comment
          : record?.kind === "imports"
            ? vscode.FoldingRangeKind.Imports
            : undefined;
    ranges.push(
      kind === undefined
        ? new vscode.FoldingRange(startLine, endLine)
        : new vscode.FoldingRange(startLine, endLine, kind),
    );
  }
  return ranges;
}

async function provideLspCodeActions(
  document: vscode.TextDocument,
  range: vscode.Range,
  context: vscode.CodeActionContext,
): Promise<vscode.CodeAction[]> {
  const result = await lspDocumentRequest(document, "textDocument/codeAction", {
    range: {
      start: { line: range.start.line, character: range.start.character },
      end: { line: range.end.line, character: range.end.character },
    },
    context: {
      triggerKind: 1,
      only: context.only === undefined ? [] : [context.only.value],
    },
  });
  if (!Array.isArray(result)) {
    return [];
  }
  const actions: vscode.CodeAction[] = [];
  for (const entry of result) {
    const record = asRecord(entry);
    if (typeof record?.title !== "string") {
      continue;
    }
    const kind =
      record.kind === "quickfix"
        ? vscode.CodeActionKind.QuickFix
        : undefined;
    const action = new vscode.CodeAction(record.title, kind);
    const edit = lspWorkspaceEdit(record.edit);
    if (edit !== undefined) {
      action.edit = edit;
    }
    actions.push(action);
  }
  return actions;
}

async function provideLspSemanticTokens(
  document: vscode.TextDocument,
): Promise<vscode.SemanticTokens> {
  const result = await lspDocumentRequest(document, "textDocument/semanticTokens/full", {});
  const record = asRecord(result);
  if (!Array.isArray(record?.data)) {
    return new vscode.SemanticTokens(new Uint32Array());
  }
  const numbers = record.data.map((value) => asNumber(value));
  if (numbers.some((value) => value === undefined || !Number.isInteger(value) || value < 0)) {
    return new vscode.SemanticTokens(new Uint32Array());
  }
  return new vscode.SemanticTokens(Uint32Array.from(numbers as number[]));
}

async function provideLspFormatting(
  document: vscode.TextDocument,
  options: vscode.FormattingOptions,
): Promise<vscode.TextEdit[]> {
  const result = await lspDocumentRequest(document, "textDocument/formatting", {
    options: { tabSize: options.tabSize, insertSpaces: options.insertSpaces },
  });
  if (!Array.isArray(result)) {
    return [];
  }
  const edits: vscode.TextEdit[] = [];
  for (const entry of result) {
    const record = asRecord(entry);
    const range = lspRange(record?.range);
    const newText = record?.newText;
    if (range === undefined || typeof newText !== "string") {
      continue;
    }
    edits.push(vscode.TextEdit.replace(range, newText));
  }
  return edits;
}

async function provideLspWorkspaceSymbols(query: string): Promise<vscode.SymbolInformation[]> {
  const document = vscode.workspace.textDocuments.find(
    (candidate) => candidate.languageId === "backslash",
  );
  if (document === undefined) {
    return [];
  }
  const result = await lspDocumentRequest(document, "workspace/symbol", { query });
  if (!Array.isArray(result)) {
    return [];
  }
  const symbols: vscode.SymbolInformation[] = [];
  for (const entry of result) {
    const record = asRecord(entry);
    const name = record?.name;
    const kind = asNumber(record?.kind);
    const locationRecord = asRecord(record?.location);
    const uri = locationRecord?.uri;
    const range = lspRange(locationRecord?.range);
    if (
      typeof name !== "string" ||
      kind === undefined ||
      typeof uri !== "string" ||
      range === undefined
    ) {
      continue;
    }
    symbols.push(
      new vscode.SymbolInformation(
        name,
        lspSymbolKind(kind),
        "",
        new vscode.Location(vscode.Uri.parse(uri), range),
      ),
    );
  }
  return symbols;
}

function lspSelectionRange(value: unknown): vscode.SelectionRange | undefined {
  const record = asRecord(value);
  const range = lspRange(record?.range);
  if (range === undefined) {
    return undefined;
  }
  const parentRecord = record?.parent;
  const parent =
    parentRecord === undefined || parentRecord === null
      ? undefined
      : lspSelectionRange(parentRecord);
  return parent === undefined
    ? new vscode.SelectionRange(range)
    : new vscode.SelectionRange(range, parent);
}

async function provideLspSelectionRanges(
  document: vscode.TextDocument,
  positions: readonly vscode.Position[],
): Promise<vscode.SelectionRange[]> {
  const result = await lspDocumentRequest(document, "textDocument/selectionRange", {
    positions: positions.map((position) => ({
      line: position.line,
      character: position.character,
    })),
  });
  if (!Array.isArray(result)) {
    return [];
  }
  const ranges: vscode.SelectionRange[] = [];
  for (const entry of result) {
    const range = lspSelectionRange(entry);
    if (range !== undefined) {
      ranges.push(range);
    }
  }
  return ranges;
}

function runProcess(
  executable: string,
  args: string[],
  cwd: string,
  input: Buffer,
): Promise<ProcessResult> {
  return new Promise((resolve) => {
    let child: ReturnType<typeof execFile>;
    try {
      child = execFile(
        executable,
        args,
        { cwd, encoding: "utf8", maxBuffer: MAX_BUFFER, windowsHide: true },
        (error, stdout, stderr) => {
          if (error === null) {
            resolve({ exitCode: 0, stdout, stderr });
            return;
          }
          const code = (error as NodeJS.ErrnoException & { code?: string | number }).code;
          if (typeof code === "number") {
            resolve({ exitCode: code, stdout, stderr });
          } else {
            resolve({ exitCode: 2, stdout, stderr, launchError: error.message });
          }
        },
      );
    } catch (error) {
      resolve({ exitCode: 2, stdout: "", stderr: "", launchError: errorMessage(error) });
      return;
    }
    child.stdin?.on("error", () => undefined);
    child.stdin?.end(input);
  });
}

function logRun(mode: string, context: CommandContext, result: ProcessResult): void {
  outputChannel.appendLine(
    `[${new Date().toISOString()}] ${mode}: bsc=${context.bscPath} cwd=${context.cwd} exit=${result.exitCode}`,
  );
  if (result.launchError !== undefined) {
    outputChannel.appendLine(`launch error: ${result.launchError}`);
  }
  if (result.stderr.trim().length > 0) {
    outputChannel.appendLine(`stderr:\n${result.stderr.trimEnd()}`);
  }
}

function classifyMachineRun(command: "check" | "build", result: ProcessResult): MachineRun {
  if (result.launchError !== undefined) {
    return { ok: false, reason: `could not start bsc: ${result.launchError}` };
  }
  if (result.exitCode === 2) {
    return {
      ok: false,
      reason: result.stderr.trim().length > 0 ? result.stderr.trim() : "bsc reported a host error (exit 2)",
    };
  }
  if (result.exitCode !== 0 && result.exitCode !== 1) {
    return { ok: false, reason: `bsc exited with unexpected code ${result.exitCode}` };
  }
  try {
    const parsed = parseJsonLines(result.stdout, result.exitCode, command);
    return { ok: true, ...parsed };
  } catch (error) {
    return { ok: false, reason: `protocol error: ${errorMessage(error)}` };
  }
}

function toVscodeDiagnostics(
  diagnostics: readonly DiagnosticRecord[],
  snapshot: string,
): vscode.Diagnostic[] {
  return diagnostics.map((record) => {
    const range = byteSpanToRange(snapshot, record.span);
    const severity =
      record.severity === "error"
        ? vscode.DiagnosticSeverity.Error
        : record.severity === "warning"
          ? vscode.DiagnosticSeverity.Warning
          : record.severity === "info"
            ? vscode.DiagnosticSeverity.Information
            : vscode.DiagnosticSeverity.Hint;
    const diagnostic = new vscode.Diagnostic(
      new vscode.Range(
        new vscode.Position(range.start.line, range.start.character),
        new vscode.Position(range.end.line, range.end.character),
      ),
      record.message,
      severity,
    );
    diagnostic.code = record.code;
    diagnostic.source = "backslash";
    return diagnostic;
  });
}

function applyCheckFailure(
  document: vscode.TextDocument,
  session: DocumentSession,
  request: RequestIdentity,
  reason: string,
): void {
  if (!session.finishCheck(request, { kind: "failed", reason })) {
    outputChannel.appendLine("stale check failure ignored");
    return;
  }
  diagnosticCollection.delete(document.uri);
  showIssue("Check failed", reason);
  refreshStatus();
}

async function runCheck(document: vscode.TextDocument): Promise<void> {
  const session = ensureSession(document);
  const snapshot = session.text;
  const request = session.beginCheck();
  refreshStatus();
  let context: CommandContext;
  try {
    context = contextFor(document);
  } catch (error) {
    applyCheckFailure(document, session, request, errorMessage(error));
    return;
  }
  const result = await runProcess(
    context.bscPath,
    ["check", "-", "--stdin-filename", document.uri.fsPath, "--message-format=json"],
    context.cwd,
    Buffer.from(snapshot, "utf8"),
  );
  logRun("check", context, result);
  const classified = classifyMachineRun("check", result);
  let outcome: CheckOutcome;
  let vscodeDiagnostics: vscode.Diagnostic[] | undefined;
  if (classified.ok) {
    try {
      vscodeDiagnostics = toVscodeDiagnostics(classified.diagnostics, snapshot);
      outcome = { kind: "diagnostics", diagnostics: classified.diagnostics };
    } catch (error) {
      outcome = { kind: "failed", reason: `protocol error: invalid diagnostic coordinates (${errorMessage(error)})` };
    }
  } else {
    outcome = { kind: "failed", reason: classified.reason };
  }
  if (!session.finishCheck(request, outcome)) {
    outputChannel.appendLine("stale check result ignored");
    return;
  }
  if (outcome.kind === "failed") {
    diagnosticCollection.delete(document.uri);
    showIssue("Check failed", outcome.reason);
    refreshStatus();
    return;
  }
  diagnosticCollection.set(document.uri, vscodeDiagnostics ?? []);
  const errorCount = outcome.diagnostics.filter((diagnostic) => diagnostic.severity === "error").length;
  outputChannel.appendLine(`Check applied: ${errorCount} error(s), ${outcome.diagnostics.length - errorCount} other diagnostic(s)`);
  if (errorCount === 0) {
    void vscode.window.setStatusBarMessage("Backslash: no errors", 3000);
  }
  refreshStatus();
}

async function runBuild(document: vscode.TextDocument): Promise<void> {
  const session = ensureSession(document);
  const snapshot = session.text;
  const request = session.beginBuild();
  let context: CommandContext;
  try {
    context = contextFor(document);
  } catch (error) {
    const reason = errorMessage(error);
    if (session.finishBuild(request, { kind: "failed", reason })) {
      showIssue("Build failed", reason);
    }
    return;
  }
  const args = ["build", "-", "--stdin-filename", document.uri.fsPath, "--message-format=json"];
  if (context.outputDirectory !== undefined) {
    args.push("--out", context.outputDirectory);
  }
  const result = await runProcess(
    context.bscPath,
    args,
    context.cwd,
    Buffer.from(snapshot, "utf8"),
  );
  logRun("build", context, result);
  const classified = classifyMachineRun("build", result);
  if (!classified.ok) {
    if (session.finishBuild(request, { kind: "failed", reason: classified.reason })) {
      showIssue("Build failed", classified.reason);
    } else {
      outputChannel.appendLine("stale build failure ignored");
    }
    return;
  }
  const outcome: BuildOutcome = { kind: "built", summary: classified.summary };
  if (!session.finishBuild(request, outcome)) {
    outputChannel.appendLine("stale build result ignored");
    return;
  }
  const summary = classified.summary;
  if (summary.outputRoot !== undefined) {
    outputChannel.appendLine(`Build output root: ${summary.outputRoot}`);
  }
  if (summary.artifacts !== undefined) {
    outputChannel.appendLine(`Build artifacts: ${summary.artifacts.join(", ")}`);
  }
  if (session.currentBuild() === undefined) {
    void vscode.window.showWarningMessage("Backslash: build finished for an older snapshot; generated files are not current.");
    return;
  }
  const action = await vscode.window.showInformationMessage(
    "Backslash: data pack built from the current snapshot.",
    "Open Entry",
    "Reveal Output",
  );
  if (action === "Open Entry") {
    await openGenerated(document);
  } else if (action === "Reveal Output") {
    await revealGenerated(document);
  }
}

function resolveInside(root: string, relative: string): string | undefined {
  const rootAbsolute = path.resolve(root);
  const candidate = path.resolve(rootAbsolute, relative);
  const prefix = rootAbsolute.endsWith(path.sep) ? rootAbsolute : rootAbsolute + path.sep;
  return candidate === rootAbsolute || candidate.startsWith(prefix) ? candidate : undefined;
}

async function openGenerated(document: vscode.TextDocument): Promise<void> {
  const session = ensureSession(document);
  const build = session.currentBuild();
  if (build === undefined) {
    void vscode.window.showWarningMessage("Backslash: no successful build for the current snapshot. Run Backslash: Build Data Pack first.");
    return;
  }
  const summary = build.summary;
  if (summary.outputRoot === undefined) {
    showIssue("Open generated failed", "build summary has no outputRoot");
    return;
  }
  const relative = summary.entry ?? summary.artifacts?.[0];
  if (relative === undefined) {
    await revealGenerated(document);
    return;
  }
  const file = resolveInside(summary.outputRoot, relative);
  if (file === undefined) {
    showIssue("Open generated failed", `artifact path escapes the output root: ${relative}`);
    return;
  }
  if (!isFile(file)) {
    showIssue("Open generated failed", `generated entry does not exist: ${file}`);
    return;
  }
  try {
    const generated = await vscode.workspace.openTextDocument(vscode.Uri.file(file));
    await vscode.window.showTextDocument(generated, { preview: false });
  } catch (error) {
    showIssue("Open generated failed", errorMessage(error));
  }
}

async function revealGenerated(document: vscode.TextDocument): Promise<void> {
  const session = ensureSession(document);
  const build = session.currentBuild();
  if (build === undefined || build.summary.outputRoot === undefined) {
    void vscode.window.showWarningMessage("Backslash: no successful build for the current snapshot.");
    return;
  }
  const root = build.summary.outputRoot;
  if (!isFile(root) && !statSync(root, { throwIfNoEntry: false })?.isDirectory()) {
    showIssue("Reveal output failed", `output root does not exist: ${root}`);
    return;
  }
  await vscode.env.openExternal(vscode.Uri.file(root));
}

export function activate(context: vscode.ExtensionContext): void {
  diagnosticCollection = vscode.languages.createDiagnosticCollection("backslash");
  outputChannel = vscode.window.createOutputChannel("Backslash");
  statusItem = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Left, 90);
  statusItem.command = "backslash.check";
  context.subscriptions.push(diagnosticCollection, outputChannel, statusItem);
  context.subscriptions.push(
    vscode.commands.registerCommand("backslash.check", (resource?: vscode.Uri) => {
      if (!ensureTrusted()) {
        return;
      }
      const document = documentFor(resource);
      if (document !== undefined) {
        void runCheck(document);
      }
    }),
    vscode.commands.registerCommand("backslash.build", (resource?: vscode.Uri) => {
      if (!ensureTrusted()) {
        return;
      }
      const document = documentFor(resource);
      if (document !== undefined) {
        void runBuild(document);
      }
    }),
    vscode.commands.registerCommand("backslash.openGenerated", (resource?: vscode.Uri) => {
      if (!ensureTrusted()) {
        return;
      }
      const document = documentFor(resource);
      if (document !== undefined) {
        void openGenerated(document);
      }
    }),
    vscode.languages.registerDocumentSymbolProvider("backslash", {
      provideDocumentSymbols: (document) => provideLspDocumentSymbols(document),
    }),
    vscode.languages.registerHoverProvider("backslash", {
      provideHover: (document, position) => provideLspHover(document, position),
    }),
    vscode.languages.registerDefinitionProvider("backslash", {
      provideDefinition: (document, position) => provideLspDefinition(document, position),
    }),
    vscode.languages.registerReferenceProvider("backslash", {
      provideReferences: (document, position, context) =>
        provideLspReferences(document, position, context),
    }),
    vscode.languages.registerCompletionItemProvider(
      "backslash",
      {
        provideCompletionItems: (document, position) => provideLspCompletion(document, position),
      },
      ".",
      "@",
    ),
    vscode.languages.registerRenameProvider("backslash", {
      provideRenameEdits: (document, position, newName) =>
        provideLspRename(document, position, newName),
      prepareRename: (document, position) => provideLspPrepareRename(document, position),
    }),
    vscode.languages.registerDocumentHighlightProvider("backslash", {
      provideDocumentHighlights: (document, position) =>
        provideLspDocumentHighlights(document, position),
    }),
    vscode.languages.registerSignatureHelpProvider(
      "backslash",
      {
        provideSignatureHelp: (document, position) =>
          provideLspSignatureHelp(document, position),
      },
      "(",
      ",",
    ),
    vscode.languages.registerFoldingRangeProvider("backslash", {
      provideFoldingRanges: (document) => provideLspFoldingRanges(document),
    }),
    vscode.languages.registerCodeActionsProvider(
      "backslash",
      {
        provideCodeActions: (document, range, context) =>
          provideLspCodeActions(document, range, context),
      },
      { providedCodeActionKinds: [vscode.CodeActionKind.QuickFix] },
    ),
    vscode.languages.registerDocumentSemanticTokensProvider(
      "backslash",
      {
        provideDocumentSemanticTokens: (document) => provideLspSemanticTokens(document),
      },
      new vscode.SemanticTokensLegend(SEMANTIC_TOKEN_TYPES, SEMANTIC_TOKEN_MODIFIERS),
    ),
    vscode.languages.registerDocumentFormattingEditProvider("backslash", {
      provideDocumentFormattingEdits: (document, options) =>
        provideLspFormatting(document, options),
    }),
    vscode.languages.registerWorkspaceSymbolProvider({
      provideWorkspaceSymbols: (query) => provideLspWorkspaceSymbols(query),
    }),
    vscode.languages.registerSelectionRangeProvider("backslash", {
      provideSelectionRanges: (document, positions) =>
        provideLspSelectionRanges(document, positions),
    }),
  );
  context.subscriptions.push(
    vscode.workspace.onDidOpenTextDocument((document) => {
      if (document.languageId === "backslash") {
        ensureSession(document);
        refreshStatus();
        void syncLspDocument(document);
      }
    }),
    vscode.workspace.onDidChangeTextDocument((event) => {
      if (event.document.languageId !== "backslash" || event.contentChanges.length === 0) {
        return;
      }
      const session = ensureSession(event.document);
      session.edit(event.document.version, event.document.getText());
      diagnosticCollection.delete(event.document.uri);
      refreshStatus();
      void syncLspDocument(event.document);
    }),
    vscode.workspace.onDidCloseTextDocument((document) => {
      sessions.delete(document.uri.toString());
      closeLspDocument(document);
      diagnosticCollection.delete(document.uri);
      refreshStatus();
    }),
    vscode.window.onDidChangeActiveTextEditor(() => refreshStatus()),
    vscode.workspace.onDidChangeConfiguration((event) => {
      const touched = LSP_CONFIGURATION_KEYS.filter((key) => event.affectsConfiguration(key));
      if (lspConfigurationChanged(touched)) {
        stopAllLsp("bsc-lsp restarted after configuration change");
        reportedLspIssues.clear();
        for (const document of vscode.workspace.textDocuments) {
          if (document.languageId === "backslash") {
            void syncLspDocument(document);
          }
        }
      }
    }),
  );
  const workspaceConfigWatcher = vscode.workspace.createFileSystemWatcher("**/backslash.json");
  context.subscriptions.push(
    workspaceConfigWatcher,
    workspaceConfigWatcher.onDidCreate((uri) => notifyWorkspaceFileChange(uri, "created")),
    workspaceConfigWatcher.onDidChange((uri) => notifyWorkspaceFileChange(uri, "changed")),
    workspaceConfigWatcher.onDidDelete((uri) => notifyWorkspaceFileChange(uri, "deleted")),
  );
  const workspaceSourceWatcher = vscode.workspace.createFileSystemWatcher("**/*.bsl");
  context.subscriptions.push(
    workspaceSourceWatcher,
    workspaceSourceWatcher.onDidCreate((uri) => notifyWorkspaceFileChange(uri, "created")),
    workspaceSourceWatcher.onDidChange((uri) => notifyWorkspaceFileChange(uri, "changed")),
    workspaceSourceWatcher.onDidDelete((uri) => notifyWorkspaceFileChange(uri, "deleted")),
  );
  refreshStatus();
  for (const document of vscode.workspace.textDocuments) {
    if (document.languageId === "backslash") {
      void syncLspDocument(document);
    }
  }
}

export function deactivate(): void {
  sessions.clear();
  stopAllLsp("extension deactivated");
}
