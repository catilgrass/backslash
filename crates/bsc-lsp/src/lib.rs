#![doc = include_str!("../README.md")]
#![deny(missing_docs)]
#![deny(warnings)]
#![deny(rust_2018_idioms)]
#![deny(clippy::pedantic)]
#![deny(clippy::nursery)]

//! Protocol adapter and in-memory document store over the compiler driver.

use bsc_analyzer::{
    Diagnostic, DocumentSymbol, DocumentSymbolKind, Severity, Span, analyze_document,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::{self, BufRead, BufReader, BufWriter, Write};

#[derive(Clone, Debug)]
struct OpenDocument {
    text: String,
    version: Option<i64>,
}

/// One LSP server state with no filesystem or process-global state.
#[derive(Debug, Default)]
pub struct Server {
    documents: BTreeMap<String, OpenDocument>,
    shutdown_requested: bool,
    exit_code: Option<i32>,
}

impl Server {
    /// Creates a server with no open documents.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Handles one decoded JSON-RPC message and returns outbound messages.
    ///
    /// Notifications produce publishDiagnostics or no output. Requests always
    /// produce either a result or a JSON-RPC error response.
    #[must_use]
    pub fn handle(&mut self, message: &Value) -> Vec<Value> {
        let Some(method) = message.get("method").and_then(Value::as_str) else {
            return Vec::new();
        };
        let params = message.get("params").cloned().unwrap_or(Value::Null);
        let request_id = message.get("id");
        match method {
            "initialize" => request_result(request_id, &initialize_result())
                .into_iter()
                .collect(),
            "initialized" | "$/cancelRequest" | "workspace/didChangeConfiguration" => Vec::new(),
            "shutdown" => {
                self.shutdown_requested = true;
                request_result(request_id, &Value::Null)
                    .into_iter()
                    .collect()
            }
            "exit" => {
                self.exit_code = Some(i32::from(!self.shutdown_requested));
                Vec::new()
            }
            "textDocument/didOpen" => {
                if let Some((uri, text, version)) = open_params(&params) {
                    self.documents
                        .insert(uri.clone(), OpenDocument { text, version });
                    vec![self.publish_diagnostics(&uri)]
                } else {
                    Vec::new()
                }
            }
            "textDocument/didChange" => self.did_change(&params),
            "textDocument/didClose" => {
                let Some(uri) = params.pointer("/textDocument/uri").and_then(Value::as_str) else {
                    return Vec::new();
                };
                self.documents.remove(uri);
                vec![publish_empty(uri)]
            }
            "textDocument/documentSymbol" => {
                let Some(id) = request_id else {
                    return Vec::new();
                };
                let result = params
                    .pointer("/textDocument/uri")
                    .and_then(Value::as_str)
                    .and_then(|uri| self.documents.get(uri))
                    .map_or_else(Vec::new, |document| {
                        let analysis = analyze_document(&document.text);
                        analysis
                            .symbols
                            .iter()
                            .map(|symbol| symbol_to_lsp(&document.text, symbol))
                            .collect()
                    });
                vec![response(id, &Value::Array(result))]
            }
            _ => request_id.map_or_else(Vec::new, |id| {
                vec![error_response(id, -32601, "method not found")]
            }),
        }
    }

    /// Returns the protocol exit code after an `exit` notification.
    #[must_use]
    pub const fn exit_code(&self) -> Option<i32> {
        self.exit_code
    }

    /// Returns the text of an open document for integration tests and clients.
    #[must_use]
    pub fn document_text(&self, uri: &str) -> Option<&str> {
        self.documents
            .get(uri)
            .map(|document| document.text.as_str())
    }

    fn did_change(&mut self, params: &Value) -> Vec<Value> {
        let Some(uri) = params.pointer("/textDocument/uri").and_then(Value::as_str) else {
            return Vec::new();
        };
        let version = params
            .pointer("/textDocument/version")
            .and_then(Value::as_i64);
        let text = params
            .get("contentChanges")
            .and_then(Value::as_array)
            .and_then(|changes| changes.last())
            .and_then(|change| change.get("text"))
            .and_then(Value::as_str);
        let Some(text) = text else {
            return Vec::new();
        };
        let document = self
            .documents
            .entry(uri.to_owned())
            .or_insert_with(|| OpenDocument {
                text: String::new(),
                version: None,
            });
        text.clone_into(&mut document.text);
        document.version = version;
        vec![self.publish_diagnostics(uri)]
    }

    fn publish_diagnostics(&self, uri: &str) -> Value {
        let Some(document) = self.documents.get(uri) else {
            return publish_empty(uri);
        };
        let analysis = analyze_document(&document.text);
        let diagnostics = analysis
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic_to_lsp(&document.text, diagnostic))
            .collect::<Vec<_>>();
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/publishDiagnostics",
            "params": {
                "uri": uri,
                "version": document.version,
                "diagnostics": diagnostics,
            }
        })
    }
}

fn open_params(params: &Value) -> Option<(String, String, Option<i64>)> {
    let document = params.get("textDocument")?;
    Some((
        document.get("uri")?.as_str()?.to_owned(),
        document.get("text")?.as_str()?.to_owned(),
        document.get("version").and_then(Value::as_i64),
    ))
}

fn initialize_result() -> Value {
    json!({
        "capabilities": {
            "positionEncoding": "utf-16",
            "textDocumentSync": {
                "openClose": true,
                "change": 1,
            },
            "documentSymbolProvider": true,
        },
        "serverInfo": {
            "name": "bsc-lsp",
            "version": env!("CARGO_PKG_VERSION"),
        }
    })
}

fn response(id: &Value, result: &Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

fn request_result(id: Option<&Value>, result: &Value) -> Option<Value> {
    id.map(|id| response(id, result))
}

fn error_response(id: &Value, code: i32, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {"code": code, "message": message},
    })
}

fn publish_empty(uri: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "method": "textDocument/publishDiagnostics",
        "params": {"uri": uri, "diagnostics": []},
    })
}

fn diagnostic_to_lsp(source: &str, diagnostic: &Diagnostic) -> Value {
    let severity = match diagnostic.severity {
        Severity::Error => 1,
        Severity::Warning => 2,
        Severity::Info => 3,
        Severity::Hint => 4,
    };
    let mut message = diagnostic.message.clone();
    if !diagnostic.notes.is_empty() {
        message.push('\n');
        message.push_str(&diagnostic.notes.join("\n"));
    }
    json!({
        "range": range_to_lsp(source, diagnostic.span),
        "severity": severity,
        "code": diagnostic.code,
        "source": "backslash",
        "message": message,
    })
}

fn range_to_lsp(source: &str, span: Span) -> Value {
    json!({
        "start": position_to_lsp(source, span.start),
        "end": position_to_lsp(source, span.end),
    })
}

fn position_to_lsp(source: &str, mut byte: usize) -> Value {
    byte = byte.min(source.len());
    while !source.is_char_boundary(byte) {
        byte -= 1;
    }
    let mut line = 0_u32;
    let mut character = 0_u32;
    for ch in source[..byte].chars() {
        if ch == '\n' {
            line += 1;
            character = 0;
        } else {
            character += u32::try_from(ch.len_utf16()).unwrap_or(u32::MAX);
        }
    }
    json!({"line": line, "character": character})
}

fn symbol_to_lsp(source: &str, symbol: &DocumentSymbol) -> Value {
    let kind = match symbol.kind {
        DocumentSymbolKind::Namespace => 3,
        DocumentSymbolKind::Use => 2,
        DocumentSymbolKind::Constant => 14,
        DocumentSymbolKind::Function => 12,
        DocumentSymbolKind::Parameter
        | DocumentSymbolKind::State
        | DocumentSymbolKind::Variable => 13,
        DocumentSymbolKind::Hook => 24,
    };
    let mut value = json!({
        "name": symbol.name,
        "kind": kind,
        "range": range_to_lsp(source, symbol.range),
        "selectionRange": range_to_lsp(source, symbol.selection_range),
        "children": symbol.children.iter().map(|child| symbol_to_lsp(source, child)).collect::<Vec<_>>(),
    });
    if let Some(detail) = &symbol.detail {
        value["detail"] = Value::String(detail.clone());
    }
    value
}

/// Reads one Content-Length framed JSON-RPC message.
///
/// # Errors
///
/// Returns an I/O error for a malformed or truncated frame and a JSON error
/// when the body is not valid JSON.
pub fn read_message(reader: &mut impl BufRead) -> io::Result<Option<Value>> {
    let mut content_length = None;
    let mut saw_header = false;
    loop {
        let mut line = String::new();
        let count = reader.read_line(&mut line)?;
        if count == 0 {
            if saw_header {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "LSP headers ended before the blank separator",
                ));
            }
            return Ok(None);
        }
        saw_header = true;
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some((name, value)) = trimmed.split_once(':')
            && name.eq_ignore_ascii_case("Content-Length")
        {
            let parsed = value.trim().parse::<usize>().map_err(|error| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("invalid Content-Length: {error}"),
                )
            })?;
            content_length = Some(parsed);
        }
    }
    let length = content_length.ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "LSP message has no Content-Length",
        )
    })?;
    let mut body = vec![0_u8; length];
    reader.read_exact(&mut body)?;
    serde_json::from_slice(&body).map(Some).map_err(|error| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("invalid LSP JSON: {error}"),
        )
    })
}

/// Writes one Content-Length framed JSON-RPC message and flushes it.
///
/// # Errors
///
/// Returns an I/O error when stdout cannot accept the complete frame.
pub fn write_message(writer: &mut impl Write, message: &Value) -> io::Result<()> {
    let body = serde_json::to_vec(message).map_err(io::Error::other)?;
    write!(writer, "Content-Length: {}\r\n\r\n", body.len())?;
    writer.write_all(&body)?;
    writer.flush()
}

/// Runs the synchronous LSP stdio loop.
///
/// # Errors
///
/// Returns transport or JSON errors. Protocol requests are answered instead of
/// being returned as errors.
pub fn run_stdio() -> io::Result<i32> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = BufReader::new(stdin.lock());
    let mut writer = BufWriter::new(stdout.lock());
    let mut server = Server::new();
    while let Some(message) = read_message(&mut reader)? {
        for reply in server.handle(&message) {
            write_message(&mut writer, &reply)?;
        }
        if let Some(code) = server.exit_code() {
            return Ok(code);
        }
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::{Server, read_message, write_message};
    use serde_json::{Value, json};
    use std::io::Cursor;

    fn open(uri: &str, text: &str, version: i64) -> Value {
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {"textDocument": {
                "uri": uri,
                "languageId": "backslash",
                "version": version,
                "text": text,
            }},
        })
    }

    #[test]
    fn diagnostics_follow_open_change_and_close() {
        let mut server = Server::new();
        let uri = "file:///live.bsl";
        let invalid = "namespace live;\nfn main() {\n    raw(\"/bad\");\n}\n";
        let out = server.handle(&open(uri, invalid, 1));
        assert_eq!(out[0]["method"], "textDocument/publishDiagnostics");
        assert_eq!(out[0]["params"]["uri"], uri);
        assert_ne!(out[0]["params"]["diagnostics"], json!([]));
        let valid = "namespace live;\nuse std.exe;\nfn main() { tellraw(@a, \"ok\"); }\n";
        let out = server.handle(&json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didChange",
            "params": {
                "textDocument": {"uri": uri, "version": 2},
                "contentChanges": [{"text": valid}],
            },
        }));
        assert_eq!(out[0]["params"]["version"], 2);
        assert_eq!(out[0]["params"]["diagnostics"], json!([]));
        let out = server.handle(&json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didClose",
            "params": {"textDocument": {"uri": uri}},
        }));
        assert_eq!(out[0]["params"]["diagnostics"], json!([]));
        assert!(server.document_text(uri).is_none());
    }

    #[test]
    fn document_symbols_include_nested_declarations() {
        let mut server = Server::new();
        let uri = "file:///symbols.bsl";
        let source = "namespace demo;\nuse std.exe;\nconst LIMIT = 2;\nfn helper(a: Int) -> Int { let b = a + LIMIT; return b; }\nfn main() {}\nhook tick { state count = 0; count = count + 1; }\n";
        let _ = server.handle(&open(uri, source, 1));
        let out = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 7,
            "method": "textDocument/documentSymbol",
            "params": {"textDocument": {"uri": uri}},
        }));
        assert_eq!(out[0]["id"], 7);
        let symbols = out[0]["result"].as_array().unwrap();
        assert_eq!(symbols.len(), 6);
        let helper = symbols
            .iter()
            .find(|symbol| symbol["name"] == "helper")
            .unwrap();
        assert_eq!(helper["kind"], 12);
        assert!(
            helper["children"]
                .as_array()
                .unwrap()
                .iter()
                .any(|child| child["name"] == "b")
        );
        let hook = symbols
            .iter()
            .find(|symbol| symbol["name"] == "hook tick")
            .unwrap();
        assert_eq!(hook["kind"], 24);
        assert!(
            hook["children"]
                .as_array()
                .unwrap()
                .iter()
                .any(|child| child["name"] == "count")
        );
    }

    #[test]
    fn unknown_requests_are_errors_and_exit_requires_shutdown() {
        let mut server = Server::new();
        let out = server.handle(&json!({"jsonrpc": "2.0", "id": 1, "method": "initialize"}));
        assert_eq!(
            out[0]["result"]["capabilities"]["documentSymbolProvider"],
            true
        );
        let out = server.handle(&json!({"jsonrpc": "2.0", "id": 2, "method": "unknown/method"}));
        assert_eq!(out[0]["error"]["code"], -32601);
        let _ = server.handle(&json!({"jsonrpc": "2.0", "method": "exit"}));
        assert_eq!(server.exit_code(), Some(1));
        let mut server = Server::new();
        let _ = server.handle(&json!({"jsonrpc": "2.0", "id": 3, "method": "shutdown"}));
        let _ = server.handle(&json!({"jsonrpc": "2.0", "method": "exit"}));
        assert_eq!(server.exit_code(), Some(0));
    }

    #[test]
    fn framing_round_trips_and_rejects_missing_length() {
        let message = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize"});
        let mut bytes = Vec::new();
        write_message(&mut bytes, &message).unwrap();
        let mut reader = Cursor::new(bytes);
        assert_eq!(read_message(&mut reader).unwrap(), Some(message));
        let mut bad = Cursor::new(b"Content-Type: application/json\r\n\r\n{}");
        assert!(read_message(&mut bad).is_err());
    }
}
