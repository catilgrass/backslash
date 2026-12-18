import { createHash } from "node:crypto";
import type { DiagnosticRecord, SummaryRecord } from "./protocol";

export type DocumentStatus = "unchecked" | "checking" | "clean" | "errors" | "stale" | "failed";

export interface RequestIdentity {
  id: number;
  version: number;
  hash: string;
}

export type CheckOutcome =
  | { kind: "diagnostics"; diagnostics: DiagnosticRecord[] }
  | { kind: "failed"; reason: string };

export type BuildOutcome =
  | { kind: "built"; summary: SummaryRecord }
  | { kind: "failed"; reason: string };

export interface SuccessfulBuild {
  summary: SummaryRecord;
  request: RequestIdentity;
  stale: boolean;
}

export function snapshotHash(text: string): string {
  return createHash("sha256").update(text, "utf8").digest("hex");
}

/**
 * One document's request identities, diagnostics and latest build.
 * Pure state: the extension supplies snapshot text and parsed CLI outcomes.
 */
export class DocumentSession {
  readonly uri: string;
  version: number;
  text: string;
  hash: string;
  status: DocumentStatus = "unchecked";
  diagnostics: DiagnosticRecord[] = [];
  nextRequestId = 1;
  latestCheckRequest: RequestIdentity | undefined;
  latestBuildRequest: RequestIdentity | undefined;
  lastBuild: SuccessfulBuild | undefined;

  constructor(uri: string, version: number, text: string) {
    this.uri = uri;
    this.version = version;
    this.text = text;
    this.hash = snapshotHash(text);
  }

  edit(version: number, text: string): void {
    this.version = version;
    this.text = text;
    this.hash = snapshotHash(text);
    this.status = "stale";
    this.diagnostics = [];
  }

  beginCheck(): RequestIdentity {
    const identity = { id: this.nextRequestId, version: this.version, hash: this.hash };
    this.nextRequestId += 1;
    this.latestCheckRequest = identity;
    this.status = "checking";
    this.diagnostics = [];
    return identity;
  }

  finishCheck(request: RequestIdentity, outcome: CheckOutcome): boolean {
    if (this.latestCheckRequest?.id !== request.id) {
      return false;
    }
    if (request.version !== this.version || request.hash !== this.hash) {
      return false;
    }
    if (outcome.kind === "failed") {
      this.diagnostics = [];
      this.status = "failed";
      return true;
    }
    this.diagnostics = outcome.diagnostics;
    this.status = outcome.diagnostics.some((diagnostic) => diagnostic.severity === "error")
      ? "errors"
      : "clean";
    return true;
  }

  beginBuild(): RequestIdentity {
    const identity = { id: this.nextRequestId, version: this.version, hash: this.hash };
    this.nextRequestId += 1;
    this.latestBuildRequest = identity;
    return identity;
  }

  finishBuild(request: RequestIdentity, outcome: BuildOutcome): boolean {
    if (this.latestBuildRequest?.id !== request.id) {
      return false;
    }
    if (outcome.kind === "failed") {
      return true;
    }
    const current = request.version === this.version && request.hash === this.hash;
    this.lastBuild = { summary: outcome.summary, request, stale: !current };
    return true;
  }

  currentBuild(): SuccessfulBuild | undefined {
    const build = this.lastBuild;
    if (
      build === undefined ||
      build.stale ||
      build.request.version !== this.version ||
      build.request.hash !== this.hash
    ) {
      return undefined;
    }
    return build;
  }
}
