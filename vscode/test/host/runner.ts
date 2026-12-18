import { runTests } from "@vscode/test-electron";
import * as fs from "node:fs";
import * as path from "node:path";

function findVsCode(): string | undefined {
  const configured = process.env.VSCODE_EXECUTABLE;
  if (configured !== undefined && configured.trim() !== "" && fs.existsSync(configured)) {
    return path.resolve(configured);
  }
  if (process.platform === "win32") {
    const candidates = [
      process.env.LOCALAPPDATA === undefined
        ? ""
        : path.join(process.env.LOCALAPPDATA, "Programs", "Microsoft VS Code", "Code.exe"),
      process.env.ProgramFiles === undefined
        ? ""
        : path.join(process.env.ProgramFiles, "Microsoft VS Code", "Code.exe"),
    ];
    return candidates.find((candidate) => candidate !== "" && fs.existsSync(candidate));
  }
  const candidates =
    process.platform === "darwin"
      ? ["/Applications/Visual Studio Code.app/Contents/MacOS/Electron"]
      : ["/usr/share/code/code", "/usr/bin/code"];
  return candidates.find((candidate) => fs.existsSync(candidate));
}

async function main(): Promise<void> {
  const executable = findVsCode();
  if (executable === undefined) {
    console.error(
      "UNVERIFIED_ENV: VS Code executable was not found. Set VSCODE_EXECUTABLE to Code.exe and run extension-check --host.",
    );
    process.exitCode = 2;
    return;
  }
  const root = path.resolve(__dirname, "../../../..");
  const extensionOverride = process.env.VSCODE_EXTENSION_ROOT?.trim() ?? "";
  const extensionDevelopmentPath =
    extensionOverride === "" ? path.join(root, "vscode") : path.resolve(extensionOverride);
  const extensionTestsPath = path.join(__dirname, "runTest.js");
  // The DSH host may export ELECTRON_RUN_AS_NODE; VS Code must start as Electron.
  delete process.env.ELECTRON_RUN_AS_NODE;
  await runTests({
    vscodeExecutablePath: executable,
    extensionDevelopmentPath,
    extensionTestsPath,
    launchArgs: [
      root,
      "--disable-workspace-trust",
      "--disable-gpu",
      "--skip-welcome",
      "--skip-release-notes",
    ],
  });
}

main().catch((error: unknown) => {
  console.error(error);
  process.exitCode = 1;
});
