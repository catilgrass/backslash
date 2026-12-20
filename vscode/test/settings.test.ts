import assert from "node:assert/strict";
import * as path from "node:path";
import {
  discoverBsc,
  discoverLsp,
  findWorkspaceFolder,
  resolveOutputDirectory,
  workingDirectory,
} from "../src/settings";

function fileSet(paths: string[]): (candidate: string) => boolean {
  const known = new Set(paths.map((item) => path.win32.normalize(item).toLowerCase()));
  return (candidate) => known.has(path.win32.normalize(candidate).toLowerCase());
}

describe("workspace and bsc path resolution", () => {
  it("uses the longest matching workspace folder", () => {
    const folders = ["C:\\Work", "C:\\Work\\nested", "D:\\Other"];
    assert.equal(
      findWorkspaceFolder("C:\\Work\\nested\\src\\main.bsl", folders, "win32"),
      "C:\\Work\\nested",
    );
    assert.equal(
      findWorkspaceFolder("C:\\Work\\other\\main.bsl", folders, "win32"),
      "C:\\Work",
    );
    assert.equal(findWorkspaceFolder("E:\\outside\\main.bsl", folders, "win32"), undefined);
  });

  it("uses the folder for cwd, otherwise the file directory", () => {
    assert.equal(
      workingDirectory("C:\\Work\\nested\\main.bsl", "C:\\Work\\nested", "win32"),
      "C:\\Work\\nested",
    );
    assert.equal(workingDirectory("C:\\Loose\\main.bsl", undefined, "win32"), "C:\\Loose");
    assert.equal(workingDirectory("/home/user/main.bsl", undefined, "linux"), "/home/user");
  });

  it("resolves empty, relative, and absolute output settings", () => {
    assert.equal(resolveOutputDirectory("", "C:\\Work"), undefined);
    assert.equal(resolveOutputDirectory("packs\\sample", "C:\\Work"), path.win32.resolve("C:\\Work", "packs\\sample"));
    assert.equal(resolveOutputDirectory("D:\\Builds\\pack", "C:\\Work"), "D:\\Builds\\pack");
  });

  it("prefers configured absolute paths and refuses to fall back when they are missing", () => {
    const configured = "C:\\Tools\\my bsc.exe";
    const found = discoverBsc(configured, "C:\\Work", [], "win32", fileSet([configured, "C:\\Work\\target\\debug\\bsc.exe"]));
    assert.deepEqual(found, { ok: true, path: configured });
    const missing = discoverBsc("C:\\Tools\\missing.exe", "C:\\Work", [], "win32", fileSet(["C:\\Work\\target\\debug\\bsc.exe"]));
    assert.equal(missing.ok, false);
    assert.match(missing.message ?? "", /does not exist/);
  });

  it("resolves a configured PATH command name and rejects cmd/bat wrappers", () => {
    const pathDirs = ["C:\\Tools A", "C:\\Program Files\\Tools"];
    const found = discoverBsc(
      "my-bsc",
      "C:\\Work",
      pathDirs,
      "win32",
      fileSet(["C:\\Program Files\\Tools\\my-bsc.exe"]),
    );
    assert.deepEqual(found, { ok: true, path: "C:\\Program Files\\Tools\\my-bsc.exe" });
    const cmd = discoverBsc("my-bsc.cmd", "C:\\Work", pathDirs, "win32", fileSet(["C:\\Tools A\\my-bsc.cmd"]));
    assert.equal(cmd.ok, false);
    assert.match(cmd.message ?? "", /native executable/);
  });

  it("auto-discovers debug, then release, then PATH in that order", () => {
    const debug = discoverBsc(
      "",
      "C:\\Work",
      ["C:\\Tools"],
      "win32",
      fileSet(["C:\\Work\\target\\debug\\bsc.exe", "C:\\Work\\target\\release\\bsc.exe", "C:\\Tools\\bsc.exe"]),
    );
    assert.deepEqual(debug, { ok: true, path: "C:\\Work\\target\\debug\\bsc.exe" });
    const release = discoverBsc(
      "",
      "C:\\Work",
      ["C:\\Tools"],
      "win32",
      fileSet(["C:\\Work\\target\\release\\bsc.exe", "C:\\Tools\\bsc.exe"]),
    );
    assert.deepEqual(release, { ok: true, path: "C:\\Work\\target\\release\\bsc.exe" });
    const fromPath = discoverBsc("", "C:\\Work", ["C:\\Tools"], "win32", fileSet(["C:\\Tools\\bsc.exe"]));
    assert.deepEqual(fromPath, { ok: true, path: "C:\\Tools\\bsc.exe" });
  });

  it("requires an explicit bscPath for a file outside all workspace folders", () => {
    const outside = discoverBsc("", undefined, ["C:\\Tools"], "win32", fileSet(["C:\\Tools\\bsc.exe"]));
    assert.equal(outside.ok, false);
    assert.match(outside.message ?? "", /outside a workspace folder/);
  });

  it("discovers bsc-lsp beside bsc or from configured and workspace paths", () => {
    const bsc = "C:\\Work\\target\\debug\\bsc.exe";
    const sibling = discoverLsp("", bsc, "C:\\Work", [], "win32", fileSet(["C:\\Work\\target\\debug\\bsc-lsp.exe"]));
    assert.deepEqual(sibling, { ok: true, path: "C:\\Work\\target\\debug\\bsc-lsp.exe" });
    const configured = discoverLsp("C:\\Tools\\my lsp.exe", bsc, "C:\\Work", [], "win32", fileSet(["C:\\Tools\\my lsp.exe"]));
    assert.deepEqual(configured, { ok: true, path: "C:\\Tools\\my lsp.exe" });
    const missing = discoverLsp("C:\\Tools\\missing.exe", bsc, "C:\\Work", [], "win32", fileSet(["C:\\Work\\target\\debug\\bsc-lsp.exe"]));
    assert.equal(missing.ok, false);
    const fallback = discoverLsp("", undefined, "C:\\Work", ["C:\\Tools"], "win32", fileSet(["C:\\Work\\target\\release\\bsc-lsp.exe"]));
    assert.deepEqual(fallback, { ok: true, path: "C:\\Work\\target\\release\\bsc-lsp.exe" });
  });
});
