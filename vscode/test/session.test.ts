import assert from "node:assert/strict";
import type { DiagnosticRecord, SummaryRecord } from "../src/protocol";
import { DocumentSession, snapshotHash } from "../src/session";

function diagnostic(severity: DiagnosticRecord["severity"]): DiagnosticRecord {
  return {
    schema: 1,
    kind: "diagnostic",
    severity,
    code: "BSL3104",
    phase: "type",
    message: "bad command",
    path: "virtual.bsl",
    span: { start: 0, end: 1 },
    notes: [],
  };
}

function buildSummary(): SummaryRecord {
  return {
    schema: 1,
    kind: "summary",
    command: "build",
    ok: true,
    errorCount: 0,
    warningCount: 0,
    outputRoot: "D:\\Work\\dist\\ns",
    artifacts: ["pack.mcmeta"],
    entry: "pack.mcmeta",
  };
}

describe("document session request state", () => {
  it("applies the latest check and reports errors or clean", () => {
    const session = new DocumentSession("file:///a.bsl", 1, "namespace ns;");
    const first = session.beginCheck();
    assert.equal(session.status, "checking");
    assert.equal(session.finishCheck(first, { kind: "diagnostics", diagnostics: [diagnostic("warning")] }), true);
    assert.equal(session.status, "clean");
    const second = session.beginCheck();
    assert.equal(session.finishCheck(second, { kind: "diagnostics", diagnostics: [diagnostic("error")] }), true);
    assert.equal(session.status, "errors");
    assert.equal(session.diagnostics.length, 1);
  });

  it("clears diagnostics on edit and ignores the old in-flight result", () => {
    const session = new DocumentSession("file:///a.bsl", 1, "old");
    const old = session.beginCheck();
    session.edit(2, "new");
    assert.equal(session.status, "stale");
    assert.deepEqual(session.diagnostics, []);
    assert.equal(session.finishCheck(old, { kind: "diagnostics", diagnostics: [diagnostic("error")] }), false);
    assert.equal(session.status, "stale");
    assert.deepEqual(session.diagnostics, []);
  });

  it("ignores an older request arriving after a newer request", () => {
    const session = new DocumentSession("file:///a.bsl", 1, "text");
    const older = session.beginCheck();
    const newer = session.beginCheck();
    assert.equal(session.finishCheck(older, { kind: "diagnostics", diagnostics: [diagnostic("error")] }), false);
    assert.equal(session.status, "checking");
    assert.equal(session.finishCheck(newer, { kind: "diagnostics", diagnostics: [] }), true);
    assert.equal(session.status, "clean");
  });

  it("marks protocol failures as failed without source diagnostics", () => {
    const session = new DocumentSession("file:///a.bsl", 1, "text");
    const request = session.beginCheck();
    assert.equal(session.finishCheck(request, { kind: "failed", reason: "bad JSON" }), true);
    assert.equal(session.status, "failed");
    assert.deepEqual(session.diagnostics, []);
    const late = session.finishCheck(request, { kind: "diagnostics", diagnostics: [] });
    assert.equal(late, true);
  });

  it("keeps a current successful build and invalidates it after editing", () => {
    const session = new DocumentSession("file:///a.bsl", 1, "text");
    const request = session.beginBuild();
    assert.equal(session.finishBuild(request, { kind: "built", summary: buildSummary() }), true);
    assert.equal(session.currentBuild()?.summary.outputRoot, "D:\\Work\\dist\\ns");
    session.edit(2, "text changed");
    assert.equal(session.currentBuild(), undefined);
    assert.equal(session.beginBuild().id, request.id + 1);
  });

  it("marks a result that finishes after an edit as a stale build", () => {
    const session = new DocumentSession("file:///a.bsl", 1, "old");
    const request = session.beginBuild();
    session.edit(2, "new");
    assert.equal(session.finishBuild(request, { kind: "built", summary: buildSummary() }), true);
    assert.equal(session.currentBuild(), undefined);
    assert.equal(session.lastBuild?.stale, true);
  });

  it("ignores stale build responses and uses hashes of exact snapshots", () => {
    const session = new DocumentSession("file:///a.bsl", 1, "text");
    const older = session.beginBuild();
    const newer = session.beginBuild();
    assert.equal(session.finishBuild(older, { kind: "built", summary: buildSummary() }), false);
    assert.equal(session.finishBuild(newer, { kind: "failed", reason: "write failed" }), true);
    assert.equal(session.currentBuild(), undefined);
    assert.notEqual(snapshotHash("a"), snapshotHash("b"));
    assert.equal(snapshotHash("a").length, 64);
  });
});
