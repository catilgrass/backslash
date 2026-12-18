import assert from "node:assert/strict";
import { ProtocolError, parseJsonLines, type DiagnosticRecord, type SummaryRecord } from "../src/protocol";

function diagnostic(overrides: Partial<DiagnosticRecord> = {}): DiagnosticRecord {
  return {
    schema: 1,
    kind: "diagnostic",
    severity: "error",
    code: "BSL2001",
    phase: "syntax",
    message: "expected `;`",
    path: "virtual.bsl",
    span: { start: 1, end: 4 },
    notes: [],
    ...overrides,
  };
}

function summary(overrides: Partial<SummaryRecord> = {}): SummaryRecord {
  return {
    schema: 1,
    kind: "summary",
    command: "check",
    ok: false,
    errorCount: 1,
    warningCount: 0,
    ...overrides,
  };
}

function lines(...records: unknown[]): string {
  return records.map((record) => JSON.stringify(record)).join("\n") + "\n";
}

function isProtocolError(error: unknown): boolean {
  return error instanceof ProtocolError;
}

describe("machine protocol v1", () => {
  it("parses a failed check with a diagnostic and a matching summary", () => {
    const parsed = parseJsonLines(lines(diagnostic(), summary()), 1, "check");
    assert.equal(parsed.diagnostics.length, 1);
    assert.equal(parsed.diagnostics[0].span.start, 1);
    assert.equal(parsed.summary.ok, false);
    assert.equal(parsed.summary.errorCount, 1);
  });

  it("parses warnings with a successful check", () => {
    const parsed = parseJsonLines(
      lines(diagnostic({ severity: "warning" }), summary({ ok: true, errorCount: 0, warningCount: 1 })),
      0,
      "check",
    );
    assert.equal(parsed.summary.warningCount, 1);
    assert.equal(parsed.diagnostics[0].severity, "warning");
  });

  it("parses a successful build summary with its real output root", () => {
    const parsed = parseJsonLines(
      lines(summary({
        command: "build",
        ok: true,
        errorCount: 0,
        warningCount: 0,
        outputRoot: "D:\\work\\dist\\say-some",
        artifacts: ["pack.mcmeta", "data/say-some/functions/main.mcfunction"],
        entry: "data/say-some/functions/main.mcfunction",
      })),
      0,
      "build",
    );
    assert.equal(parsed.summary.command, "build");
    assert.equal(parsed.summary.artifacts?.length, 2);
    assert.equal(parsed.summary.entry, "data/say-some/functions/main.mcfunction");
  });

  it("rejects malformed and truncated JSON lines", () => {
    assert.throws(() => parseJsonLines("{\"schema\":1\n", 0), isProtocolError);
    assert.throws(() => parseJsonLines("not json\n", 1), isProtocolError);
    assert.throws(() => parseJsonLines("[]\n", 0), isProtocolError);
  });

  it("rejects unknown schema versions and kinds", () => {
    assert.throws(
      () => parseJsonLines(lines({ ...summary({ ok: true, errorCount: 0 }), schema: 2 }), 0),
      isProtocolError,
    );
    assert.throws(
      () => parseJsonLines(lines({ schema: 1, kind: "log", message: "hi" }), 0),
      isProtocolError,
    );
  });

  it("requires a single last summary and no diagnostic after it", () => {
    assert.throws(() => parseJsonLines(lines(diagnostic()), 1), isProtocolError);
    assert.throws(
      () => parseJsonLines(lines(summary(), diagnostic()), 1),
      isProtocolError,
    );
    assert.throws(
      () => parseJsonLines(lines(summary(), summary()), 1),
      isProtocolError,
    );
    assert.throws(() => parseJsonLines("\n", 0), isProtocolError);
  });

  it("rejects exit-code and summary contradictions", () => {
    assert.throws(
      () => parseJsonLines(lines(summary({ ok: true, errorCount: 1 })), 0),
      isProtocolError,
    );
    assert.throws(
      () => parseJsonLines(lines(summary({ ok: false, errorCount: 1 })), 1, "build"),
      isProtocolError,
    );
    assert.throws(
      () => parseJsonLines(lines(summary({ ok: false, errorCount: 0 })), 1),
      isProtocolError,
    );
    assert.throws(
      () => parseJsonLines(lines(summary()), 2),
      isProtocolError,
    );
  });

  it("rejects counts or command names that disagree with diagnostics", () => {
    assert.throws(
      () => parseJsonLines(lines(diagnostic(), summary({ errorCount: 2 })), 1),
      isProtocolError,
    );
    assert.throws(
      () => parseJsonLines(lines(diagnostic({ severity: "warning" }), summary()), 1),
      isProtocolError,
    );
    assert.throws(
      () => parseJsonLines(lines(summary()), 1, "build"),
      isProtocolError,
    );
  });

  it("requires real artifact metadata only on successful build summaries", () => {
    assert.throws(
      () => parseJsonLines(
        lines(summary({ command: "build", ok: true, errorCount: 0, warningCount: 0, outputRoot: "D:\\out" })),
        0,
        "build",
      ),
      isProtocolError,
    );
    assert.throws(
      () => parseJsonLines(
        lines(summary({ ok: false, errorCount: 1, outputRoot: "D:\\out", artifacts: [] })),
        1,
      ),
      isProtocolError,
    );
  });

  it("rejects invalid diagnostic shapes", () => {
    assert.throws(
      () => parseJsonLines(lines(diagnostic({ span: { start: 4, end: 1 } }), summary()), 1),
      isProtocolError,
    );
    assert.throws(
      () => parseJsonLines(lines({ ...diagnostic(), severity: "fatal" }, summary()), 1),
      isProtocolError,
    );
  });
});
