#!/usr/bin/env node
// Render index.html into code-shelf.png with a headless Chromium browser.
// Usage: node res/code-shelf/render.mjs
// Set CHROME_PATH to select a browser explicitly.

import { spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, relative, resolve, sep } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const repository = resolve(here, "../..");
const output = join(here, "code-shelf.png");
const page = pathToFileURL(join(here, "index.html")).href;
const viewport = "1320,800";

function fail(message) {
  console.error(`render.mjs: ${message}`);
  process.exit(1);
}

function browserCandidates() {
  const candidates = [];
  if (process.env.CHROME_PATH) {
    candidates.push(process.env.CHROME_PATH);
  }

  if (process.platform === "win32") {
    const roots = [
      process.env.PROGRAMFILES,
      process.env["PROGRAMFILES(X86)"],
      process.env.LOCALAPPDATA,
    ].filter(Boolean);
    for (const root of roots) {
      candidates.push(join(root, "Google", "Chrome", "Application", "chrome.exe"));
      candidates.push(join(root, "Microsoft", "Edge", "Application", "msedge.exe"));
      candidates.push(join(root, "Chromium", "Application", "chrome.exe"));
    }
  } else if (process.platform === "darwin") {
    candidates.push("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome");
    candidates.push("/Applications/Chromium.app/Contents/MacOS/Chromium");
    candidates.push("/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge");
  } else {
    candidates.push("/usr/bin/google-chrome");
    candidates.push("/usr/bin/chromium");
    candidates.push("/usr/bin/chromium-browser");
    candidates.push("/snap/bin/chromium");
  }

  return candidates;
}

const browser = browserCandidates().find((candidate) => existsSync(candidate));
if (!browser) {
  fail("no Chrome, Chromium, or Edge executable found; set CHROME_PATH");
}

const profile = mkdtempSync(join(tmpdir(), "bsc-code-shelf-"));
let result;
try {
  rmSync(output, { force: true });
  result = spawnSync(
    browser,
    [
      "--headless=new",
      "--disable-gpu",
      "--disable-extensions",
      "--hide-scrollbars",
      "--no-first-run",
      "--no-default-browser-check",
      "--no-sandbox",
      "--disable-lcd-text",
      "--force-color-profile=srgb",
      "--force-device-scale-factor=2",
      "--default-background-color=00000000",
      `--window-size=${viewport}`,
      `--virtual-time-budget=1500`,
      `--user-data-dir=${profile}`,
      `--screenshot=${output}`,
      page,
    ],
    { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] },
  );
} finally {
  rmSync(profile, { recursive: true, force: true });
}

if (result.error) {
  fail(`cannot start browser: ${result.error.message}`);
}
if (result.status !== 0) {
  const detail = `${result.stdout}${result.stderr}`.trim();
  fail(`browser exited with status ${result.status}${detail ? `\n${detail}` : ""}`);
}
if (!existsSync(output)) {
  fail(`browser did not create ${output}`);
}

const png = readFileSync(output);
if (png.subarray(1, 4).toString("ascii") !== "PNG") {
  fail(`${output} is not a PNG`);
}

const width = png.readUInt32BE(16);
const height = png.readUInt32BE(20);
const displayPath = relative(repository, output).split(sep).join("/");
console.log(`Rendered ${width}x${height} -> ${displayPath}`);
