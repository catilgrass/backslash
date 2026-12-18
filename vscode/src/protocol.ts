export type Severity = "error" | "warning" | "info" | "hint";

export interface ByteSpan {
  start: number;
  end: number;
}

export interface DiagnosticRecord {
  schema: 1;
  kind: "diagnostic";
  severity: Severity;
  code: string;
  phase: string;
  message: string;
  path: string;
  span: ByteSpan;
  notes: string[];
}

export interface SummaryRecord {
  schema: 1;
  kind: "summary";
  command: "check" | "build";
  ok: boolean;
  errorCount: number;
  warningCount: number;
  outputRoot?: string;
  artifacts?: string[];
  entry?: string;
}

export interface ParsedMachineOutput {
  diagnostics: DiagnosticRecord[];
  summary: SummaryRecord;
}

export class ProtocolError extends Error {
  constructor(message: string) {
    super(message);
    this.name = "ProtocolError";
  }
}

function fail(message: string): never {
  throw new ProtocolError(message);
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function nonNegativeInteger(value: unknown): value is number {
  return typeof value === "number" && Number.isInteger(value) && value >= 0;
}

function parseDiagnostic(value: Record<string, unknown>, lineNumber: number): DiagnosticRecord {
  const severity = value.severity;
  if (severity !== "error" && severity !== "warning" && severity !== "info" && severity !== "hint") {
    fail(`line ${lineNumber}: diagnostic severity is invalid`);
  }
  for (const field of ["code", "phase", "message", "path"] as const) {
    if (typeof value[field] !== "string") {
      fail(`line ${lineNumber}: diagnostic ${field} must be a string`);
    }
  }
  if (!isRecord(value.span)) {
    fail(`line ${lineNumber}: diagnostic span must be an object`);
  }
  const start = value.span.start;
  const end = value.span.end;
  if (!nonNegativeInteger(start) || !nonNegativeInteger(end) || start > end) {
    fail(`line ${lineNumber}: diagnostic span must be an ordered byte range`);
  }
  let notes: string[] = [];
  if (value.notes !== undefined) {
    if (!Array.isArray(value.notes) || value.notes.some((note) => typeof note !== "string")) {
      fail(`line ${lineNumber}: diagnostic notes must be strings`);
    }
    notes = value.notes as string[];
  }
  return {
    schema: 1,
    kind: "diagnostic",
    severity,
    code: value.code as string,
    phase: value.phase as string,
    message: value.message as string,
    path: value.path as string,
    span: { start, end },
    notes,
  };
}

function parseSummary(
  value: Record<string, unknown>,
  lineNumber: number,
  expectedCommand: "check" | "build" | undefined,
): SummaryRecord {
  if (value.command !== "check" && value.command !== "build") {
    fail(`line ${lineNumber}: summary command is invalid`);
  }
  if (expectedCommand !== undefined && value.command !== expectedCommand) {
    fail(`line ${lineNumber}: summary command ${value.command} does not match ${expectedCommand}`);
  }
  if (typeof value.ok !== "boolean") {
    fail(`line ${lineNumber}: summary ok must be a boolean`);
  }
  if (!nonNegativeInteger(value.errorCount) || !nonNegativeInteger(value.warningCount)) {
    fail(`line ${lineNumber}: summary counts must be non-negative integers`);
  }
  const summary: SummaryRecord = {
    schema: 1,
    kind: "summary",
    command: value.command,
    ok: value.ok,
    errorCount: value.errorCount,
    warningCount: value.warningCount,
  };
  if (value.command === "build" && value.ok) {
    if (typeof value.outputRoot !== "string" || value.outputRoot.length === 0) {
      fail(`line ${lineNumber}: a successful build summary needs outputRoot`);
    }
    if (!Array.isArray(value.artifacts) || value.artifacts.some((item) => typeof item !== "string")) {
      fail(`line ${lineNumber}: a successful build summary needs string artifacts`);
    }
    if (value.entry !== undefined && typeof value.entry !== "string") {
      fail(`line ${lineNumber}: build entry must be a string`);
    }
    summary.outputRoot = value.outputRoot;
    summary.artifacts = [...(value.artifacts as string[])];
    if (value.entry !== undefined) {
      summary.entry = value.entry as string;
    }
  } else if (value.command === "build" && (value.outputRoot !== undefined || value.artifacts !== undefined)) {
    fail(`line ${lineNumber}: a failed build summary must not advertise artifacts`);
  }
  return summary;
}

export function parseJsonLines(
  stdout: string,
  exitCode: number,
  expectedCommand?: "check" | "build",
): ParsedMachineOutput {
  if (exitCode !== 0 && exitCode !== 1) {
    fail(`exit code ${exitCode} is a host error, not a machine result`);
  }
  if (stdout.length === 0) {
    fail("stdout is empty; the summary line is missing");
  }
  const lines = stdout.split("\n");
  if (lines[lines.length - 1] === "") {
    lines.pop();
  }
  const diagnostics: DiagnosticRecord[] = [];
  let summary: SummaryRecord | undefined;
  for (const [index, rawLine] of lines.entries()) {
    const lineNumber = index + 1;
    const line = rawLine.endsWith("\r") ? rawLine.slice(0, -1) : rawLine;
    if (line.length === 0) {
      fail(`line ${lineNumber}: empty JSON line`);
    }
    let parsed: unknown;
    try {
      parsed = JSON.parse(line);
    } catch (error) {
      fail(`line ${lineNumber}: invalid JSON (${(error as Error).message})`);
    }
    if (!isRecord(parsed)) {
      fail(`line ${lineNumber}: JSON record must be an object`);
    }
    if (parsed.schema !== 1) {
      fail(`line ${lineNumber}: unsupported schema ${String(parsed.schema)}`);
    }
    if (parsed.kind === "diagnostic") {
      if (summary !== undefined) {
        fail(`line ${lineNumber}: diagnostic appears after summary`);
      }
      diagnostics.push(parseDiagnostic(parsed, lineNumber));
      continue;
    }
    if (parsed.kind === "summary") {
      if (summary !== undefined) {
        fail(`line ${lineNumber}: duplicate summary`);
      }
      summary = parseSummary(parsed, lineNumber, expectedCommand);
      continue;
    }
    fail(`line ${lineNumber}: unknown kind ${String(parsed.kind)}`);
  }
  if (summary === undefined) {
    fail("summary line is missing");
  }
  const errors = diagnostics.filter((diagnostic) => diagnostic.severity === "error").length;
  const warnings = diagnostics.filter((diagnostic) => diagnostic.severity === "warning").length;
  if (summary.errorCount !== errors || summary.warningCount !== warnings) {
    fail("summary counts do not match diagnostic records");
  }
  if (summary.ok !== (exitCode === 0)) {
    fail("exit code and summary.ok disagree");
  }
  if (!summary.ok && summary.errorCount === 0) {
    fail("a failed summary must contain at least one error diagnostic");
  }
  return { diagnostics, summary };
}
