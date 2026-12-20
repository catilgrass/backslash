import * as path from "node:path";

export interface BscDiscovery {
  ok: boolean;
  path?: string;
  message?: string;
}

function windowsStyle(value: string): boolean {
  return /^[A-Za-z]:[\\/]/.test(value) || value.includes("\\") || value.includes(":");
}

function pathApi(platform: NodeJS.Platform, sample = ""): typeof path.win32 | typeof path.posix {
  return platform === "win32" || windowsStyle(sample) ? path.win32 : path.posix;
}

/**
 * Finds the workspace folder containing a document; the longest matching
 * folder wins, so nested folders never resolve to the first root.
 */
export function findWorkspaceFolder(
  documentPath: string,
  workspaceFolders: readonly string[],
  platform: NodeJS.Platform = process.platform,
): string | undefined {
  const api = pathApi(platform, documentPath);
  const comparable = (value: string): string => (platform === "win32" ? value.toLowerCase() : value);
  const document = comparable(api.resolve(documentPath));
  let matched: string | undefined;
  let matchedLength = -1;
  for (const folder of workspaceFolders) {
    const resolved = comparable(api.resolve(folder));
    const prefix = resolved.endsWith(api.sep) ? resolved : resolved + api.sep;
    if ((document === resolved || document.startsWith(prefix)) && resolved.length > matchedLength) {
      matched = folder;
      matchedLength = resolved.length;
    }
  }
  return matched;
}

export function workingDirectory(
  documentPath: string,
  folderPath?: string,
  platform: NodeJS.Platform = process.platform,
): string {
  if (folderPath !== undefined) {
    return folderPath;
  }
  return (platform === "win32" ? path.win32 : path.posix).dirname(documentPath);
}

export function resolveOutputDirectory(configured: string, cwd: string): string | undefined {
  if (configured === "") {
    return undefined;
  }
  const api = pathApi(process.platform, configured);
  return api.isAbsolute(configured) ? api.resolve(configured) : api.resolve(cwd, configured);
}

function commandCandidates(
  command: string,
  platform: NodeJS.Platform,
  pathDirectories: readonly string[],
): string[] {
  const api = pathApi(platform);
  const names = platform === "win32" && !command.toLowerCase().endsWith(".exe") ? [command + ".exe"] : [command];
  const candidates: string[] = [];
  for (const directory of pathDirectories) {
    const cleaned = directory.trim().replace(/^"(.*)"$/, "$1");
    if (cleaned === "") {
      continue;
    }
    for (const name of names) {
      candidates.push(api.resolve(cleaned, name));
    }
  }
  return candidates;
}

/**
 * Resolves `backslash.bscPath` with the documented no-fallback rule.
 * The injected `isFile` keeps this testable without touching the filesystem.
 */
export function discoverBsc(
  configured: string,
  folderPath: string | undefined,
  pathDirectories: readonly string[],
  platform: NodeJS.Platform,
  isFile: (candidate: string) => boolean,
): BscDiscovery {
  const api = pathApi(platform, configured);
  if (configured !== "") {
    if (/\.(cmd|bat)$/i.test(configured)) {
      return { ok: false, message: "backslash.bscPath must name a native executable; .cmd/.bat wrappers are not supported" };
    }
    if (api.isAbsolute(configured)) {
      if (isFile(configured)) {
        return { ok: true, path: api.resolve(configured) };
      }
      return { ok: false, message: `configured bsc executable does not exist: ${configured}` };
    }
    if (configured.includes("/") || configured.includes("\\")) {
      return { ok: false, message: "backslash.bscPath must be an absolute path or a bare command name on PATH" };
    }
    const match = commandCandidates(configured, platform, pathDirectories).find(isFile);
    return match === undefined
      ? { ok: false, message: `configured bsc command was not found on PATH: ${configured}` }
      : { ok: true, path: match };
  }
  if (folderPath === undefined) {
    return { ok: false, message: "this document is outside a workspace folder; set backslash.bscPath to a native bsc executable" };
  }
  const suffix = platform === "win32" ? ".exe" : "";
  for (const relative of [`target/debug/bsc${suffix}`, `target/release/bsc${suffix}`]) {
    const candidate = api.resolve(folderPath, relative);
    if (isFile(candidate)) {
      return { ok: true, path: candidate };
    }
  }
  const pathMatch = commandCandidates("bsc", platform, pathDirectories).find(isFile);
  return pathMatch === undefined
    ? { ok: false, message: "bsc was not found in workspace target/debug, target/release, or PATH" }
    : { ok: true, path: pathMatch };
}

/**
 * Resolves `backslash.lspPath` for one document context. An explicit setting
 * never falls back. Otherwise a sibling of the resolved bsc executable wins,
 * followed by workspace target/debug, target/release, and PATH.
 */
export function discoverLsp(
  configured: string,
  bscPath: string | undefined,
  folderPath: string | undefined,
  pathDirectories: readonly string[],
  platform: NodeJS.Platform,
  isFile: (candidate: string) => boolean,
): BscDiscovery {
  const api = pathApi(platform, configured);
  if (configured !== "") {
    if (/\.(cmd|bat)$/i.test(configured)) {
      return { ok: false, message: "backslash.lspPath must name a native executable; .cmd/.bat wrappers are not supported" };
    }
    if (api.isAbsolute(configured)) {
      if (isFile(configured)) {
        return { ok: true, path: api.resolve(configured) };
      }
      return { ok: false, message: `configured bsc-lsp executable does not exist: ${configured}` };
    }
    if (configured.includes("/") || configured.includes("\\")) {
      return { ok: false, message: "backslash.lspPath must be an absolute path or a bare command name on PATH" };
    }
    const match = commandCandidates(configured, platform, pathDirectories).find(isFile);
    return match === undefined
      ? { ok: false, message: `configured bsc-lsp command was not found on PATH: ${configured}` }
      : { ok: true, path: match };
  }
  const suffix = platform === "win32" ? ".exe" : "";
  if (bscPath !== undefined) {
    const bscApi = pathApi(platform, bscPath);
    const sibling = bscApi.join(bscApi.dirname(bscApi.resolve(bscPath)), `bsc-lsp${suffix}`);
    if (isFile(sibling)) {
      return { ok: true, path: sibling };
    }
  }
  if (folderPath !== undefined) {
    for (const relative of [`target/debug/bsc-lsp${suffix}`, `target/release/bsc-lsp${suffix}`]) {
      const candidate = api.resolve(folderPath, relative);
      if (isFile(candidate)) {
        return { ok: true, path: candidate };
      }
    }
  }
  const pathMatch = commandCandidates("bsc-lsp", platform, pathDirectories).find(isFile);
  return pathMatch === undefined
    ? { ok: false, message: "bsc-lsp was not found beside bsc, in workspace target/debug, target/release, or PATH" }
    : { ok: true, path: pathMatch };
}
