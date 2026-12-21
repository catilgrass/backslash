import assert from "node:assert/strict";
import {
  LspMessageParser,
  LspSession,
  encodeLspMessage,
  lspConfigurationChanged,
  lspCompletionTextEdit,
  workspaceFileChangeType,
  type LspMessage,
} from "../src/lsp";

describe("LSP framing and session state", () => {
  it("decodes split and coalesced frames using UTF-8 byte lengths", () => {
    const first = encodeLspMessage({ jsonrpc: "2.0", id: 1, result: { text: "你好" } });
    const second = encodeLspMessage({ jsonrpc: "2.0", method: "textDocument/publishDiagnostics", params: {} });
    const parser = new LspMessageParser();
    assert.deepEqual(parser.push(first.subarray(0, 7)), []);
    assert.equal(parser.bufferedBytes, 7);
    const combined = Buffer.concat([first.subarray(7), second]);
    assert.deepEqual(parser.push(combined), [
      { jsonrpc: "2.0", id: 1, result: { text: "你好" } },
      { jsonrpc: "2.0", method: "textDocument/publishDiagnostics", params: {} },
    ]);
    assert.equal(parser.bufferedBytes, 0);
  });

  it("rejects malformed headers and JSON while accepting lowercase headers", () => {
    const parser = new LspMessageParser();
    assert.throws(() => parser.push(Buffer.from("Content-Type: application/json\r\n\r\n{}")), /Content-Length/);
    assert.throws(() => parser.push(Buffer.from("content-length: nope\r\n\r\n{}")), /Content-Length/);
    const good = encodeLspMessage({ jsonrpc: "2.0", id: 2, result: null });
    const lower = Buffer.from(good.toString("ascii").replace("Content-Length", "content-length"));
    assert.deepEqual(new LspMessageParser().push(lower), [{ jsonrpc: "2.0", id: 2, result: null }]);
  });

  it("resolves requests, rejects error responses and forwards notifications", () => {
    const sent: LspMessage[] = [];
    const session = new LspSession((message) => sent.push(message));
    const replies: LspMessage[] = [];
    session.onNotification((message) => replies.push(message));
    const resolved = session.request("initialize", { rootUri: null });
    const rejected = session.request("unknown/method");
    session.notify("initialized", {});
    assert.equal(sent[0].id, 1);
    assert.equal(sent[1].id, 2);
    session.handle({ jsonrpc: "2.0", id: 1, result: { capabilities: { documentSymbolProvider: true } } });
    session.handle({ jsonrpc: "2.0", id: 2, error: { code: -32601, message: "method not found" } });
    session.handle({ jsonrpc: "2.0", method: "textDocument/publishDiagnostics", params: { uri: "file:///a.bsl" } });
    assert.equal(replies.length, 1);
    return Promise.all([
      resolved.then((value) => assert.deepEqual(value, { capabilities: { documentSymbolProvider: true } })),
      rejected.then(
        () => assert.fail("expected rejection"),
        (error: Error) => assert.match(error.message, /method not found/),
      ),
    ]);
  });

  it("rejects all pending requests on process failure", async () => {
    const session = new LspSession(() => undefined);
    const request = session.request("initialize");
    session.failPending("bsc-lsp exited");
    await assert.rejects(request, /bsc-lsp exited/);
  });

  it("restarts only for LSP-related configuration changes", () => {
    assert.equal(lspConfigurationChanged(["backslash.lspPath"]), true);
    assert.equal(lspConfigurationChanged(["backslash.lsp.enabled"]), true);
    assert.equal(lspConfigurationChanged(["backslash.bscPath"]), true);
    assert.equal(lspConfigurationChanged(["editor.fontSize", "files.autoSave"]), false);
  });

  it("maps workspace file change kinds to LSP FileChangeType values", () => {
    assert.equal(workspaceFileChangeType("created"), 1);
    assert.equal(workspaceFileChangeType("changed"), 2);
    assert.equal(workspaceFileChangeType("deleted"), 3);
  });

  it("parses safe completion text edits and rejects malformed ranges", () => {
    const edit = {
      range: { start: { line: 4, character: 8 }, end: { line: 4, character: 11 } },
      newText: "time",
    };
    assert.deepEqual(lspCompletionTextEdit(edit), edit);
    assert.equal(
      lspCompletionTextEdit({ range: { start: { line: 1 }, end: { line: 1, character: 0 } }, newText: "x" }),
      undefined,
    );
    assert.equal(
      lspCompletionTextEdit({
        range: { start: { line: 2, character: 4 }, end: { line: 1, character: 4 } },
        newText: "x",
      }),
      undefined,
    );
    assert.equal(lspCompletionTextEdit({ range: edit.range, newText: 7 }), undefined);
    assert.equal(lspCompletionTextEdit(null), undefined);
  });
});
