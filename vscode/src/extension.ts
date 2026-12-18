import * as path from "node:path";
import { execFile } from "node:child_process";
import { statSync } from "node:fs";
import * as vscode from "vscode";

import { byteSpanToRange } from "./coordinates";
import { parseJsonLines, type DiagnosticRecord, type SummaryRecord } from "./protocol";
import { discoverBsc, resolveOutputDirectory, workingDirectory } from "./settings";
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
  );
  context.subscriptions.push(
    vscode.workspace.onDidOpenTextDocument((document) => {
      if (document.languageId === "backslash") {
        ensureSession(document);
        refreshStatus();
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
    }),
    vscode.workspace.onDidCloseTextDocument((document) => {
      sessions.delete(document.uri.toString());
      diagnosticCollection.delete(document.uri);
      refreshStatus();
    }),
    vscode.window.onDidChangeActiveTextEditor(() => refreshStatus()),
  );
  refreshStatus();
}

export function deactivate(): void {
  sessions.clear();
}
