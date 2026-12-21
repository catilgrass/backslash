export interface LspMessage {
  jsonrpc?: string;
  id?: number | string | null;
  method?: string;
  params?: unknown;
  result?: unknown;
  error?: { code?: number; message?: string; data?: unknown };
}

/** Settings whose changes require recreating the LSP process and resyncing open files. */
export const LSP_CONFIGURATION_KEYS: readonly string[] = [
  "backslash.lspPath",
  "backslash.lsp.enabled",
  "backslash.bscPath",
];

export function lspConfigurationChanged(touched: readonly string[]): boolean {
  return LSP_CONFIGURATION_KEYS.some((key) => touched.includes(key));
}

export type WorkspaceFileChangeKind = "created" | "changed" | "deleted";

/** Maps the VS Code watcher event name to the LSP FileChangeType value. */
export function workspaceFileChangeType(kind: WorkspaceFileChangeKind): number {
  return kind === "created" ? 1 : kind === "changed" ? 2 : 3;
}

export interface LspCompletionTextEdit {
  range: {
    start: { line: number; character: number };
    end: { line: number; character: number };
  };
  newText: string;
}

function lspPosition(value: unknown): { line: number; character: number } | undefined {
  if (value === null || typeof value !== "object" || Array.isArray(value)) {
    return undefined;
  }
  const record = value as Record<string, unknown>;
  const line = record.line;
  const character = record.character;
  if (
    typeof line !== "number" ||
    typeof character !== "number" ||
    !Number.isSafeInteger(line) ||
    !Number.isSafeInteger(character) ||
    line < 0 ||
    character < 0
  ) {
    return undefined;
  }
  return { line, character };
}

export function lspCompletionTextEdit(value: unknown): LspCompletionTextEdit | undefined {
  if (value === null || typeof value !== "object" || Array.isArray(value)) {
    return undefined;
  }
  const record = value as Record<string, unknown>;
  const range = record.range;
  if (range === null || typeof range !== "object" || Array.isArray(range)) {
    return undefined;
  }
  const fields = range as Record<string, unknown>;
  const start = lspPosition(fields.start);
  const end = lspPosition(fields.end);
  if (start === undefined || end === undefined || typeof record.newText !== "string") {
    return undefined;
  }
  if (
    end.line < start.line ||
    (end.line === start.line && end.character < start.character)
  ) {
    return undefined;
  }
  return { range: { start, end }, newText: record.newText };
}

/** Incremental Content-Length frame decoder for one stdio stream. */
export class LspMessageParser {
  private buffer = Buffer.alloc(0);

  push(chunk: Buffer): LspMessage[] {
    this.buffer = Buffer.concat([this.buffer, chunk]);
    const messages: LspMessage[] = [];
    while (true) {
      const headerEnd = this.buffer.indexOf("\r\n\r\n");
      if (headerEnd < 0) {
        break;
      }
      const header = this.buffer.subarray(0, headerEnd).toString("ascii");
      let length: number | undefined;
      for (const line of header.split("\r\n")) {
        const separator = line.indexOf(":");
        if (separator <= 0) {
          continue;
        }
        if (line.slice(0, separator).trim().toLowerCase() === "content-length") {
          const parsed = Number(line.slice(separator + 1).trim());
          if (!Number.isSafeInteger(parsed) || parsed < 0) {
            throw new Error("invalid LSP Content-Length");
          }
          length = parsed;
        }
      }
      if (length === undefined) {
        throw new Error("LSP message has no Content-Length");
      }
      const total = headerEnd + 4 + length;
      if (this.buffer.length < total) {
        break;
      }
      const body = this.buffer.subarray(headerEnd + 4, total).toString("utf8");
      this.buffer = this.buffer.subarray(total);
      let parsed: unknown;
      try {
        parsed = JSON.parse(body);
      } catch (error) {
        throw new Error(`invalid LSP JSON: ${error instanceof Error ? error.message : String(error)}`);
      }
      if (parsed === null || typeof parsed !== "object" || Array.isArray(parsed)) {
        throw new Error("LSP message must be a JSON object");
      }
      messages.push(parsed as LspMessage);
    }
    return messages;
  }

  get bufferedBytes(): number {
    return this.buffer.length;
  }
}

export function encodeLspMessage(message: LspMessage): Buffer {
  const body = Buffer.from(JSON.stringify(message), "utf8");
  return Buffer.concat([Buffer.from(`Content-Length: ${body.length}\r\n\r\n`, "ascii"), body]);
}

interface PendingRequest {
  resolve: (value: unknown) => void;
  reject: (reason: Error) => void;
}

/**
 * Minimal JSON-RPC request/notification state for one LSP server process.
 * It has no VS Code or process dependency and is tested with a fake sender.
 */
export class LspSession {
  private nextId = 1;
  private readonly pending = new Map<number, PendingRequest>();
  private readonly notificationHandlers: Array<(message: LspMessage) => void> = [];

  constructor(private readonly send: (message: LspMessage) => void) {}

  request(method: string, params?: unknown): Promise<unknown> {
    const id = this.nextId;
    this.nextId += 1;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      try {
        this.send({ jsonrpc: "2.0", id, method, params });
      } catch (error) {
        this.pending.delete(id);
        reject(error instanceof Error ? error : new Error(String(error)));
      }
    });
  }

  notify(method: string, params?: unknown): void {
    this.send({ jsonrpc: "2.0", method, params });
  }

  onNotification(handler: (message: LspMessage) => void): void {
    this.notificationHandlers.push(handler);
  }

  handle(message: LspMessage): void {
    if (typeof message.id === "number" && this.pending.has(message.id)) {
      const pending = this.pending.get(message.id);
      this.pending.delete(message.id);
      if (pending === undefined) {
        return;
      }
      if (message.error !== undefined) {
        pending.reject(new Error(message.error.message ?? "unknown LSP error"));
      } else {
        pending.resolve(message.result);
      }
      return;
    }
    if (typeof message.method === "string") {
      for (const handler of this.notificationHandlers) {
        handler(message);
      }
    }
  }

  failPending(reason: string): void {
    const pending = [...this.pending.values()];
    this.pending.clear();
    for (const request of pending) {
      request.reject(new Error(reason));
    }
  }
}
