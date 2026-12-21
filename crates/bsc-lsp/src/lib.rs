#![doc = include_str!("../README.md")]
#![deny(missing_docs)]
#![deny(warnings)]
#![deny(rust_2018_idioms)]
#![deny(clippy::pedantic)]
#![deny(clippy::nursery)]

//! Protocol adapter and in-memory document store over the compiler driver.

use bsc_analyzer::{
    CompletionContext, Diagnostic, DocumentAnalysis, DocumentGraph, DocumentSymbol,
    DocumentSymbolKind, DocumentTarget, Severity, SourceFile, Span, analyze_document_graph,
    analyze_document_in_graph, command_wrapper_names_for, comment_folding_spans,
    completion_context_with_target, document_symbols_with_target, folding_spans_with_target,
    format_indentation, selection_spans_with_target, semantic_tokens_in_graph,
    signature_help_in_graph, supported_hook_events_for,
};
use bsc_config::BackslashConfig;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, BufRead, BufReader, BufWriter, Write};
use std::path::{Component, Path, PathBuf};

#[derive(Clone, Debug)]
struct OpenDocument {
    text: String,
    version: Option<i64>,
}

#[derive(Debug)]
struct DocumentContext {
    target: DocumentTarget,
    graph: DocumentGraph,
    document_path: String,
    uri: String,
}

impl DocumentContext {
    fn source(&self) -> &str {
        self.graph
            .file(&self.document_path)
            .map_or("", |file| file.source.as_str())
    }

    fn analysis(&self) -> DocumentAnalysis {
        analyze_document_in_graph(&self.graph, &self.document_path, self.target).unwrap_or_default()
    }

    fn graph_analysis(&self) -> bsc_analyzer::DocumentGraphAnalysis {
        analyze_document_graph(&self.graph, self.target)
    }

    fn uri_for_path(&self, path: &str) -> String {
        if path == self.document_path {
            self.uri.clone()
        } else {
            path_to_file_uri(Path::new(path))
        }
    }
}

#[derive(Debug)]
struct WorkspaceConfig {
    config: BackslashConfig,
    target: DocumentTarget,
}

fn normalize_path(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !normalized.pop() {
                    normalized.push(component.as_os_str());
                }
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    normalized
}

fn absolute_path(base: &Path, path: &Path) -> PathBuf {
    if path.is_absolute() {
        normalize_path(path)
    } else {
        normalize_path(&base.join(path))
    }
}

fn read_source_file(
    path: &Path,
    open_sources: &BTreeMap<PathBuf, String>,
) -> Result<String, io::Error> {
    if let Some(source) = open_sources.get(path) {
        return Ok(source.clone());
    }
    fs::read_to_string(path)
}

/// One LSP server state with an optional workspace root for symbol indexing.
#[derive(Debug, Default)]
pub struct Server {
    documents: BTreeMap<String, OpenDocument>,
    root: Option<PathBuf>,
    workspace_folders: Vec<PathBuf>,
    reported_errors: BTreeSet<String>,
    pending_notifications: Vec<Value>,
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
    /// Notifications produce diagnostics, configuration warnings, or no output.
    /// Requests always produce either a result or a JSON-RPC error response.
    #[must_use]
    pub fn handle(&mut self, message: &Value) -> Vec<Value> {
        let mut output = self.handle_message(message);
        output.append(&mut self.pending_notifications);
        output
    }

    #[allow(clippy::too_many_lines)]
    fn handle_message(&mut self, message: &Value) -> Vec<Value> {
        let Some(method) = message.get("method").and_then(Value::as_str) else {
            return Vec::new();
        };
        let params = message.get("params").cloned().unwrap_or(Value::Null);
        let request_id = message.get("id");
        match method {
            "initialize" => {
                self.root = workspace_root(&params);
                self.workspace_folders = workspace_folders(&params);
                self.reported_errors.clear();
                self.pending_notifications.clear();
                request_result(request_id, &initialize_result())
                    .into_iter()
                    .collect()
            }
            "initialized" | "$/cancelRequest" => Vec::new(),
            "workspace/didChangeConfiguration" | "workspace/didChangeWatchedFiles" => {
                self.publish_all_diagnostics()
            }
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
                    self.publish_open_diagnostics(Some(&uri))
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
                let mut output = vec![publish_empty(uri)];
                output.extend(self.publish_open_diagnostics(None));
                output
            }
            "textDocument/documentSymbol" => {
                let Some(id) = request_id else {
                    return Vec::new();
                };
                let result = self
                    .request_context(&params)
                    .map_or_else(Vec::new, |context| {
                        let source = context.source();
                        document_symbols_with_target(source, context.target)
                            .iter()
                            .map(|symbol| symbol_to_lsp(source, symbol))
                            .collect()
                    });
                vec![response(id, &Value::Array(result))]
            }
            "textDocument/hover" => {
                let Some(id) = request_id else {
                    return Vec::new();
                };
                let result = self
                    .request_context(&params)
                    .map_or(Value::Null, |context| hover_result(&context, &params));
                vec![response(id, &result)]
            }
            "textDocument/definition" => {
                let Some(id) = request_id else {
                    return Vec::new();
                };
                let result = self
                    .request_context(&params)
                    .map_or_else(Vec::new, |context| definition_result(&context, &params));
                vec![response(id, &Value::Array(result))]
            }
            "textDocument/references" => {
                let Some(id) = request_id else {
                    return Vec::new();
                };
                let result = self
                    .request_context(&params)
                    .map_or_else(Vec::new, |context| references_result(&context, &params));
                vec![response(id, &Value::Array(result))]
            }
            "textDocument/completion" => {
                let Some(id) = request_id else {
                    return Vec::new();
                };
                let result = self
                    .request_context(&params)
                    .map_or_else(Vec::new, |context| completion_result(&context, &params));
                vec![response(
                    id,
                    &json!({"isIncomplete": true, "items": result}),
                )]
            }
            "textDocument/prepareRename" => {
                let Some(id) = request_id else {
                    return Vec::new();
                };
                let result = self
                    .request_context(&params)
                    .map_or(Value::Null, |context| {
                        prepare_rename_result(&context, &params)
                    });
                vec![response(id, &result)]
            }
            "textDocument/rename" => {
                let Some(id) = request_id else {
                    return Vec::new();
                };
                let result = self
                    .request_context(&params)
                    .map_or(Value::Null, |context| rename_result(&context, &params));
                vec![response(id, &result)]
            }
            "textDocument/documentHighlight" => {
                let Some(id) = request_id else {
                    return Vec::new();
                };
                let result = self
                    .request_context(&params)
                    .map_or_else(Vec::new, |context| {
                        document_highlight_result(&context, &params)
                    });
                vec![response(id, &Value::Array(result))]
            }
            "textDocument/signatureHelp" => {
                let Some(id) = request_id else {
                    return Vec::new();
                };
                let result = self
                    .request_context(&params)
                    .map_or(Value::Null, |context| {
                        signature_help_result(&context, &params)
                    });
                vec![response(id, &result)]
            }
            "textDocument/foldingRange" => {
                let Some(id) = request_id else {
                    return Vec::new();
                };
                let result = self
                    .request_context(&params)
                    .map_or_else(Vec::new, |context| {
                        folding_range_result(context.source(), context.target)
                    });
                vec![response(id, &Value::Array(result))]
            }
            "textDocument/codeAction" => {
                let Some(id) = request_id else {
                    return Vec::new();
                };
                let result = self
                    .request_context(&params)
                    .map_or_else(Vec::new, |context| code_action_result(&context, &params));
                vec![response(id, &Value::Array(result))]
            }
            "textDocument/semanticTokens/full" => {
                let Some(id) = request_id else {
                    return Vec::new();
                };
                let result = self.request_context(&params).map_or_else(
                    || json!({"data": []}),
                    |context| semantic_tokens_result(&context),
                );
                vec![response(id, &result)]
            }
            "textDocument/formatting" => {
                let Some(id) = request_id else {
                    return Vec::new();
                };
                let result = self.document_at(&params).map_or_else(Vec::new, |document| {
                    formatting_result(&document.text, &params)
                });
                vec![response(id, &Value::Array(result))]
            }
            "workspace/symbol" => {
                let Some(id) = request_id else {
                    return Vec::new();
                };
                let query = params
                    .get("query")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_lowercase();
                let mut results = Vec::new();
                let open_uris = self.documents.keys().cloned().collect::<Vec<_>>();
                for uri in open_uris {
                    if let Some(context) = self.document_context(&uri) {
                        collect_workspace_symbols(&context, &query, &mut results);
                    }
                }
                let open_paths = self
                    .documents
                    .keys()
                    .filter_map(|uri| file_uri_to_path(uri))
                    .collect::<BTreeSet<_>>();
                if let Some(root) = self.root.clone() {
                    let target = self.target_for_uri(&path_to_file_uri(&root));
                    collect_disk_workspace_symbols(
                        &root,
                        &query,
                        &open_paths,
                        target,
                        &mut results,
                    );
                }
                vec![response(id, &Value::Array(results))]
            }
            "textDocument/selectionRange" => {
                let Some(id) = request_id else {
                    return Vec::new();
                };
                let result = self
                    .request_context(&params)
                    .map_or_else(Vec::new, |context| {
                        selection_range_result(context.source(), &params, context.target)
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
        self.publish_open_diagnostics(Some(uri))
    }

    fn document_at(&self, params: &Value) -> Option<&OpenDocument> {
        params
            .pointer("/textDocument/uri")
            .and_then(Value::as_str)
            .and_then(|uri| self.documents.get(uri))
    }

    fn request_context(&mut self, params: &Value) -> Option<DocumentContext> {
        let uri = params.pointer("/textDocument/uri")?.as_str()?;
        self.document_context(uri)
    }

    fn load_workspace_config(&mut self, directory: &Path) -> WorkspaceConfig {
        match bsc_config::load(directory) {
            Ok(config) => {
                let target = config.backend.as_deref().map_or_else(
                    DocumentTarget::default,
                    |version| match DocumentTarget::resolve(version) {
                        Ok(target) => target,
                        Err(error) => {
                            self.report_error(&format!(
                                "cannot select backend from `{}`: {error}; using the default 1.20.1 target",
                                directory.join("backslash.json").display()
                            ));
                            DocumentTarget::default()
                        }
                    },
                );
                WorkspaceConfig { config, target }
            }
            Err(message) => {
                self.report_error(&format!("{message}; using the default 1.20.1 target"));
                WorkspaceConfig {
                    config: BackslashConfig::default(),
                    target: DocumentTarget::default(),
                }
            }
        }
    }

    fn open_sources(&self, base: &Path) -> BTreeMap<PathBuf, String> {
        let mut sources = BTreeMap::new();
        for (uri, document) in &self.documents {
            let Some(path) = file_uri_to_path(uri) else {
                continue;
            };
            sources.insert(absolute_path(base, &path), document.text.clone());
        }
        sources
    }

    #[allow(clippy::too_many_lines)]
    fn document_context(&mut self, uri: &str) -> Option<DocumentContext> {
        let current_text = self.documents.get(uri)?.text.clone();
        let uri_path = file_uri_to_path(uri);
        let config_directory = uri_path
            .as_deref()
            .and_then(|path| self.workspace_directory_for(path))
            .or_else(|| match std::env::current_dir() {
                Ok(directory) => Some(directory),
                Err(error) => {
                    self.report_error(&format!(
                        "cannot determine the current directory for backslash.json: {error}; using the default 1.20.1 target"
                    ));
                    None
                }
            });
        let Some(directory) = config_directory else {
            let path = normalize_path(&uri_path.unwrap_or_else(|| PathBuf::from("untitled.bsl")));
            let path = path.to_string_lossy().into_owned();
            return Some(DocumentContext {
                target: DocumentTarget::default(),
                graph: DocumentGraph::new(
                    SourceFile {
                        path: path.clone(),
                        source: current_text,
                    },
                    Vec::new(),
                ),
                document_path: path,
                uri: uri.to_owned(),
            });
        };
        let workspace = self.load_workspace_config(&directory);
        let target = workspace.target;
        let config = workspace.config;
        let open_sources = self.open_sources(&directory);
        let current_path = uri_path.as_ref().map_or_else(
            || absolute_path(&directory, Path::new("untitled.bsl")),
            |path| absolute_path(&directory, path),
        );
        let configured_root = config
            .source
            .as_deref()
            .filter(|source| !source.is_empty())
            .map(|source| absolute_path(&directory, Path::new(source)));
        let discovered_root = if configured_root.is_none() && uri_path.is_some() {
            ["src/main.bsl", "src/lib.bsl"]
                .iter()
                .map(|relative| absolute_path(&directory, Path::new(relative)))
                .find(|path| open_sources.contains_key(path) || path.is_file())
        } else {
            None
        };
        let root_candidate = configured_root.or(discovered_root);
        let include_paths: Vec<PathBuf> = config
            .includes
            .iter()
            .map(|include| absolute_path(&directory, Path::new(include)))
            .collect();
        let has_uri_path = uri_path.is_some();
        let current_in_project = has_uri_path
            && (root_candidate
                .as_ref()
                .is_some_and(|root| root == &current_path)
                || include_paths.iter().any(|include| include == &current_path));
        let project_mode = has_uri_path && (root_candidate.is_none() || current_in_project);
        let (root_path, root_source, includes) = if project_mode {
            let mut root_path = current_path.clone();
            let mut root_source = current_text;
            let mut root_fallback = root_candidate.is_none();
            if let Some(candidate) = &root_candidate {
                if candidate == &current_path {
                    root_fallback = false;
                } else {
                    match read_source_file(candidate, &open_sources) {
                        Ok(source) => {
                            root_path.clone_from(candidate);
                            root_source = source;
                            root_fallback = false;
                        }
                        Err(error) => {
                            self.report_error(&format!(
                                "cannot read project source `{}`: {error}; analyzing `{}` as the root",
                                candidate.display(),
                                current_path.display()
                            ));
                            root_fallback = true;
                        }
                    }
                }
            }
            let mut includes = Vec::new();
            for include_path in &include_paths {
                if root_fallback && include_path == &current_path {
                    continue;
                }
                match read_source_file(include_path, &open_sources) {
                    Ok(source) => includes.push(SourceFile {
                        path: include_path.to_string_lossy().into_owned(),
                        source,
                    }),
                    Err(error) => {
                        self.report_error(&format!(
                            "cannot read included module `{}`: {error}",
                            include_path.display()
                        ));
                    }
                }
            }
            (root_path, root_source, includes)
        } else {
            (current_path.clone(), current_text, Vec::new())
        };
        let document_path = current_path.to_string_lossy().into_owned();
        let graph = DocumentGraph::new(
            SourceFile {
                path: root_path.to_string_lossy().into_owned(),
                source: root_source,
            },
            includes,
        );
        Some(DocumentContext {
            target,
            graph,
            document_path,
            uri: uri.to_owned(),
        })
    }

    fn target_for_uri(&mut self, uri: &str) -> DocumentTarget {
        if let Some(path) = file_uri_to_path(uri)
            && let Some(directory) = self.workspace_directory_for(&path)
        {
            return self.target_for_directory(&directory);
        }
        match std::env::current_dir() {
            Ok(directory) => self.target_for_directory(&directory),
            Err(error) => {
                self.report_error(&format!(
                    "cannot determine the current directory for backslash.json: {error}; using the default 1.20.1 target"
                ));
                DocumentTarget::default()
            }
        }
    }

    fn workspace_directory_for(&self, path: &Path) -> Option<PathBuf> {
        let path = normalize_path(path);
        self.workspace_folders
            .iter()
            .filter_map(|root| {
                let root = normalize_path(root);
                path.starts_with(&root).then_some(root)
            })
            .max_by_key(|root| root.as_os_str().len())
    }

    fn target_for_directory(&mut self, directory: &Path) -> DocumentTarget {
        self.load_workspace_config(directory).target
    }

    fn report_error(&mut self, message: &str) {
        if self.reported_errors.insert(message.to_owned()) {
            let text = format!("bsc-lsp: {message}");
            eprintln!("{text}");
            self.pending_notifications.push(json!({
                "jsonrpc": "2.0",
                "method": "window/showMessage",
                "params": {"type": 2, "message": text},
            }));
        }
    }

    fn publish_all_diagnostics(&mut self) -> Vec<Value> {
        self.publish_open_diagnostics(None)
    }

    fn publish_open_diagnostics(&mut self, first: Option<&str>) -> Vec<Value> {
        let mut uris = Vec::with_capacity(self.documents.len());
        if let Some(first) = first
            && self.documents.contains_key(first)
        {
            uris.push(first.to_owned());
        }
        for uri in self.documents.keys() {
            if Some(uri.as_str()) != first {
                uris.push(uri.clone());
            }
        }
        uris.into_iter()
            .map(|uri| self.publish_diagnostics(&uri))
            .collect()
    }

    fn publish_diagnostics(&mut self, uri: &str) -> Value {
        let Some(version) = self.documents.get(uri).map(|document| document.version) else {
            return publish_empty(uri);
        };
        let Some(context) = self.document_context(uri) else {
            return publish_empty(uri);
        };
        let analysis = context.analysis();
        let diagnostics = analysis
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic_to_lsp(context.source(), diagnostic))
            .collect::<Vec<_>>();
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/publishDiagnostics",
            "params": {
                "uri": uri,
                "version": version,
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
            "hoverProvider": true,
            "definitionProvider": true,
            "referencesProvider": true,
            "completionProvider": {
                "resolveProvider": false,
                "triggerCharacters": [".", "@"],
            },
            "renameProvider": {"prepareProvider": true},
            "documentHighlightProvider": true,
            "signatureHelpProvider": {
                "triggerCharacters": ["(", ","],
                "retriggerCharacters": [","],
            },
            "foldingRangeProvider": true,
            "codeActionProvider": {
                "codeActionKinds": ["quickfix"],
            },
            "semanticTokensProvider": {
                "legend": {
                    "tokenTypes": SEMANTIC_TOKEN_TYPES,
                    "tokenModifiers": [],
                },
                "full": true,
            },
            "documentFormattingProvider": true,
            "workspaceSymbolProvider": true,
            "selectionRangeProvider": true,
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
    let kind = symbol_kind_number(symbol.kind);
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

const fn symbol_kind_number(kind: DocumentSymbolKind) -> u32 {
    match kind {
        DocumentSymbolKind::Namespace => 3,
        DocumentSymbolKind::Use => 2,
        DocumentSymbolKind::Constant => 14,
        DocumentSymbolKind::Enum => 10,
        DocumentSymbolKind::EnumMember => 22,
        DocumentSymbolKind::Struct => 23,
        DocumentSymbolKind::Trait => 11,
        DocumentSymbolKind::AssociatedType => 26,
        DocumentSymbolKind::Field => 8,
        DocumentSymbolKind::Function => 12,
        DocumentSymbolKind::Parameter
        | DocumentSymbolKind::State
        | DocumentSymbolKind::Variable => 13,
        DocumentSymbolKind::Hook => 24,
    }
}

fn cursor_offset(source: &str, params: &Value) -> Option<usize> {
    let position = params.get("position")?;
    let line = u32::try_from(position.get("line")?.as_u64()?).ok()?;
    let character = u32::try_from(position.get("character")?.as_u64()?).ok()?;
    offset_from_lsp(source, line, character)
}

fn offset_from_lsp(source: &str, line: u32, character: u32) -> Option<usize> {
    let mut current_line = 0_u32;
    let mut line_start = 0_usize;
    while current_line < line {
        let newline = source[line_start..].find('\n')?;
        line_start += newline + 1;
        current_line += 1;
    }
    let line_end = source[line_start..]
        .find('\n')
        .map_or(source.len(), |newline| line_start + newline);
    let mut units = 0_u32;
    for (offset, ch) in source[line_start..line_end].char_indices() {
        if units == character {
            return Some(line_start + offset);
        }
        let width = u32::try_from(ch.len_utf16()).ok()?;
        if units + width > character {
            return None;
        }
        units += width;
    }
    (units == character).then_some(line_end)
}

fn hover_result(context: &DocumentContext, params: &Value) -> Value {
    let source = context.source();
    let Some(offset) = cursor_offset(source, params) else {
        return Value::Null;
    };
    let analysis = context.analysis();
    if let Some(target) = analysis.target_at(offset) {
        return json!({
            "contents": {
                "kind": "markdown",
                "value": format!("```bsl\n{}\n```", target.detail),
            },
            "range": range_to_lsp(source, target.range),
        });
    }
    if let Some(occurrence) = analysis.occurrence_at(offset)
        && let Some(detail) = &occurrence.detail
    {
        return json!({
            "contents": {
                "kind": "markdown",
                "value": format!("```bsl\n{detail}\n```"),
            },
            "range": range_to_lsp(source, occurrence.span),
        });
    }
    Value::Null
}

fn location(uri: &str, source: &str, span: Span) -> Value {
    json!({"uri": uri, "range": range_to_lsp(source, span)})
}

fn definition_result(context: &DocumentContext, params: &Value) -> Vec<Value> {
    let source = context.source();
    let Some(offset) = cursor_offset(source, params) else {
        return Vec::new();
    };
    let analysis = context.analysis();
    if let Some(definition) = analysis.definition_at(offset) {
        return vec![location(&context.uri, source, definition.range)];
    }
    let Some(occurrence) = analysis.occurrence_at(offset) else {
        return Vec::new();
    };
    let Some(target_span) = occurrence.target else {
        return Vec::new();
    };
    let target_path = occurrence
        .target_path
        .as_deref()
        .unwrap_or(&context.document_path);
    if target_path.starts_with("<std>/") {
        return Vec::new();
    }
    let Some(target_file) = context.graph.file(target_path) else {
        return Vec::new();
    };
    vec![location(
        &context.uri_for_path(target_path),
        &target_file.source,
        target_span,
    )]
}

fn references_result(context: &DocumentContext, params: &Value) -> Vec<Value> {
    let source = context.source();
    let Some(offset) = cursor_offset(source, params) else {
        return Vec::new();
    };
    let include_declaration = params
        .pointer("/context/includeDeclaration")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let graph_analysis = context.graph_analysis();
    let Some(current) = graph_analysis.document(&context.document_path) else {
        return Vec::new();
    };
    let Some(target) = reference_target(context, current, offset) else {
        return Vec::new();
    };
    let mut locations = Vec::new();
    for (path, analysis) in graph_analysis.documents() {
        for occurrence in &analysis.occurrences {
            let Some(target_span) = occurrence.target else {
                continue;
            };
            let occurrence_path = occurrence.target_path.as_deref().unwrap_or(path);
            if occurrence_path == target.path && target_span == target.span {
                locations.push((path.to_owned(), occurrence.span));
            }
        }
    }
    if include_declaration && context.graph.file(&target.path).is_some() {
        locations.push((target.path.clone(), target.span));
    }
    locations.sort_by(|left, right| {
        (left.0.as_str(), left.1.start, left.1.end).cmp(&(
            right.0.as_str(),
            right.1.start,
            right.1.end,
        ))
    });
    locations.dedup();
    locations
        .into_iter()
        .filter_map(|(path, span)| {
            let source = context.graph.file(&path)?;
            Some(location(&context.uri_for_path(&path), &source.source, span))
        })
        .collect()
}

const KEYWORD_COMPLETIONS: &[(&str, u32, &str)] = &[
    ("namespace", 14, "namespace declaration"),
    ("use", 14, "module import"),
    ("const", 14, "compile-time constant"),
    ("enum", 14, "unit enum declaration"),
    ("struct", 14, "struct declaration"),
    ("trait", 14, "trait declaration"),
    ("for", 14, "trait implementation target"),
    ("impl", 14, "implementation block"),
    ("fn", 14, "function declaration"),
    ("async", 14, "async function declaration"),
    ("spawn", 14, "start an async task"),
    ("Task", 14, "task handle type"),
    ("let", 14, "runtime local"),
    ("if", 14, "conditional branch"),
    ("else", 14, "conditional branch"),
    ("while", 14, "bounded loop"),
    ("return", 14, "return an Int value"),
    ("await", 14, "await an async call or task"),
    ("hook", 14, "hook declaration"),
    ("tick", 14, "tick hook"),
    ("before", 14, "interception hook syntax"),
    ("state", 14, "hook-persistent state"),
    ("self", 14, "current entity selector"),
    ("raw", 14, "raw command block"),
    ("proc", 14, "literal backend text block"),
    ("true", 14, "boolean literal"),
    ("false", 14, "boolean literal"),
];

const STDLIB_COMPLETIONS: &[(&str, u32, &str)] = &[
    ("std.time", 9, "standard time module"),
    ("std.exe", 9, "standard command module"),
    ("std.anchor", 9, "runtime anchor module"),
    ("tellraw", 3, "tellraw(selector, text)"),
    (
        "fill_relative",
        3,
        "fill_relative(x1, y1, z1, x2, y2, z2, block)",
    ),
    ("translate", 3, "translate(x, y, z)"),
    ("actionbar", 3, "actionbar(selector, text)"),
    (
        "play_sound",
        3,
        "play_sound(selector, sound, source, volume, pitch)",
    ),
    ("set_location_score", 3, "set_location_score(key, value)"),
    ("set_entity_score", 3, "set_entity_score(key, value)"),
    ("set_global_score", 3, "set_global_score(key, value)"),
    ("wait", 3, "wait(ticks)"),
    ("wait_until", 3, "wait_until(condition)"),
    ("anchor.spawn", 3, "anchor.spawn(x, y, z)"),
    ("anchor.destroy", 3, "anchor.destroy(anchor)"),
];

const fn completion_kind(kind: DocumentSymbolKind) -> u32 {
    match kind {
        DocumentSymbolKind::Function => 3,
        DocumentSymbolKind::Constant => 21,
        DocumentSymbolKind::Enum => 13,
        DocumentSymbolKind::EnumMember => 20,
        DocumentSymbolKind::Struct => 22,
        DocumentSymbolKind::Trait => 8,
        DocumentSymbolKind::AssociatedType => 25,
        DocumentSymbolKind::Field => 5,
        DocumentSymbolKind::Namespace | DocumentSymbolKind::Use => 9,
        DocumentSymbolKind::Hook => 23,
        DocumentSymbolKind::Parameter
        | DocumentSymbolKind::State
        | DocumentSymbolKind::Variable => 6,
    }
}

const STD_MEMBER_COMPLETIONS: &[(&str, u32, &str)] = &[
    ("time", 9, "std.time module"),
    ("exe", 9, "std.exe module"),
    ("anchor", 9, "std.anchor module"),
];

const ANCHOR_MEMBER_COMPLETIONS: &[(&str, u32, &str)] = &[
    ("spawn", 3, "anchor.spawn(x, y, z)"),
    ("destroy", 3, "anchor.destroy(anchor)"),
];

fn completion_word_start(source: &str, offset: usize) -> usize {
    let bytes = source.as_bytes();
    let mut start = offset.min(source.len());
    while start > 0 && (bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'_') {
        start -= 1;
    }
    start
}

fn completion_item(
    label: &str,
    kind: u32,
    detail: &str,
    sort_text: &str,
    edit_range: &Value,
) -> Value {
    json!({
        "label": label,
        "kind": kind,
        "detail": detail,
        "sortText": sort_text,
        "textEdit": {"range": edit_range, "newText": label},
    })
}

fn completion_result(context: &DocumentContext, params: &Value) -> Vec<Value> {
    let source = context.source();
    let target = context.target;
    let Some(offset) = cursor_offset(source, params) else {
        return Vec::new();
    };
    if completion_context_with_target(source, offset, target) != CompletionContext::Code {
        return Vec::new();
    }
    let analysis = context.analysis();
    let word_start = completion_word_start(source, offset);
    let edit_range = range_to_lsp(source, Span::new(word_start, offset));
    let before_word = source[..word_start].trim_end();
    if before_word.ends_with("anchor.") {
        return ANCHOR_MEMBER_COMPLETIONS
            .iter()
            .map(|(label, kind, detail)| {
                completion_item(label, *kind, detail, &format!("0_{label}"), &edit_range)
            })
            .collect();
    }
    if before_word.ends_with("std.") {
        return STD_MEMBER_COMPLETIONS
            .iter()
            .map(|(label, kind, detail)| {
                completion_item(label, *kind, detail, &format!("0_{label}"), &edit_range)
            })
            .collect();
    }
    let line_start = source[..offset].rfind('\n').map_or(0, |index| index + 1);
    let line = source[line_start..offset].trim_start();
    if let Some(items) = hook_event_completion(line, &edit_range, target) {
        return items;
    }
    if line == "use" || line.starts_with("use ") {
        return STDLIB_COMPLETIONS
            .iter()
            .take(3)
            .map(|(label, kind, detail)| {
                completion_item(label, *kind, detail, &format!("0_{label}"), &edit_range)
            })
            .collect();
    }
    let mut seen = BTreeSet::new();
    let mut seen_definitions = BTreeSet::new();
    let mut items = Vec::new();
    for definition in analysis.visible_definitions(offset) {
        seen.insert(definition.name.clone());
        if !seen_definitions.insert((definition.name.clone(), definition.detail.clone())) {
            continue;
        }
        items.push(completion_item(
            &definition.name,
            completion_kind(definition.kind),
            &definition.detail,
            &format!("0_{}", definition.name),
            &edit_range,
        ));
    }
    for (label, kind, detail) in KEYWORD_COMPLETIONS.iter().chain(STDLIB_COMPLETIONS.iter()) {
        if !seen.insert((*label).to_owned()) {
            continue;
        }
        items.push(completion_item(
            label,
            *kind,
            detail,
            &format!("9_{label}"),
            &edit_range,
        ));
    }
    let typed_prefix = &source[word_start..offset];
    if typed_prefix.starts_with("mc") {
        for label in command_wrapper_names_for(target.profile()) {
            if !label.starts_with(typed_prefix) || !seen.insert(label.clone()) {
                continue;
            }
            items.push(completion_item(
                &label,
                3,
                "Minecraft command wrapper",
                &format!("8_{label}"),
                &edit_range,
            ));
        }
    }
    items
}

fn hook_event_completion(
    line: &str,
    edit_range: &Value,
    target: DocumentTarget,
) -> Option<Vec<Value>> {
    let rest = line
        .strip_prefix("hook before ")
        .or_else(|| line.strip_prefix("hook "))?;
    if rest.contains(['{', '(', ')', ';']) {
        return None;
    }
    let trimmed = rest.trim_start();
    let (parent, _) = trimmed
        .rsplit_once('.')
        .map_or((None, trimmed), |(parent, child)| {
            (Some(parent.trim()), child)
        });
    let events = supported_hook_events_for(target.profile());
    let mut items = Vec::new();
    for event in events {
        let label = if let Some(parent) = parent {
            let Some((event_parent, child)) = event.split_once('.') else {
                continue;
            };
            if event_parent != parent {
                continue;
            }
            child.to_owned()
        } else {
            event.clone()
        };
        items.push(completion_item(
            &label,
            23,
            &event,
            &format!("0_event_{label}"),
            edit_range,
        ));
    }
    Some(items)
}

struct ReferenceTarget {
    path: String,
    span: Span,
    name: String,
    cursor_span: Span,
    renameable: bool,
}

fn reference_target(
    context: &DocumentContext,
    analysis: &DocumentAnalysis,
    offset: usize,
) -> Option<ReferenceTarget> {
    if let Some(definition) = analysis.definition_at(offset) {
        return Some(ReferenceTarget {
            path: context.document_path.clone(),
            span: definition.range,
            name: definition.name.clone(),
            cursor_span: definition.range,
            renameable: !definition.detail.starts_with("selector binder "),
        });
    }
    let occurrence = analysis.occurrence_at(offset)?;
    let span = occurrence.target?;
    let path = occurrence
        .target_path
        .clone()
        .unwrap_or_else(|| context.document_path.clone());
    let declaration = if path == context.document_path {
        analysis
            .definitions
            .iter()
            .find(|definition| definition.range == span)
    } else {
        analysis.imported_definitions.iter().find(|definition| {
            definition.path.as_deref() == Some(path.as_str()) && definition.range == span
        })
    };
    let name = declaration.map_or_else(
        || occurrence.name.clone(),
        |definition| definition.name.clone(),
    );
    let alias = occurrence.name != name;
    let selector_binder =
        declaration.is_some_and(|definition| definition.detail.starts_with("selector binder "));
    let standard_library = path.starts_with("<std>/");
    Some(ReferenceTarget {
        path,
        span,
        name,
        cursor_span: occurrence.span,
        renameable: !alias && !selector_binder && !standard_library,
    })
}

fn prepare_rename_result(context: &DocumentContext, params: &Value) -> Value {
    let source = context.source();
    let Some(offset) = cursor_offset(source, params) else {
        return Value::Null;
    };
    let analysis = context.analysis();
    let Some(target) = reference_target(context, &analysis, offset) else {
        return Value::Null;
    };
    if !target.renameable {
        return Value::Null;
    }
    json!({
        "range": range_to_lsp(source, target.cursor_span),
        "placeholder": target.name,
    })
}

fn valid_rename(name: &str) -> bool {
    let mut characters = name.chars();
    let Some(first) = characters.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_')
        || !characters.all(|character| character.is_ascii_alphanumeric() || character == '_')
    {
        return false;
    }
    !matches!(
        name,
        "namespace"
            | "use"
            | "const"
            | "enum"
            | "struct"
            | "trait"
            | "for"
            | "impl"
            | "fn"
            | "pub"
            | "let"
            | "if"
            | "else"
            | "while"
            | "return"
            | "await"
            | "async"
            | "spawn"
            | "Task"
            | "execute"
            | "as"
            | "at"
            | "in"
            | "positioned"
            | "hook"
            | "tick"
            | "before"
            | "state"
            | "self"
            | "true"
            | "false"
            | "tellraw"
            | "raw"
            | "proc"
            | "fill_relative"
            | "translate"
            | "actionbar"
            | "play_sound"
            | "set_location_score"
            | "set_entity_score"
            | "set_global_score"
            | "wait"
            | "wait_until"
    )
}

fn rename_result(context: &DocumentContext, params: &Value) -> Value {
    let source = context.source();
    let Some(offset) = cursor_offset(source, params) else {
        return Value::Null;
    };
    let Some(new_name) = params.get("newName").and_then(Value::as_str) else {
        return Value::Null;
    };
    if !valid_rename(new_name) {
        return Value::Null;
    }
    let graph_analysis = context.graph_analysis();
    let Some(current) = graph_analysis.document(&context.document_path) else {
        return Value::Null;
    };
    let Some(target) = reference_target(context, current, offset) else {
        return Value::Null;
    };
    if !target.renameable || context.graph.file(&target.path).is_none() {
        return Value::Null;
    }
    let mut spans_by_path: BTreeMap<String, Vec<Span>> = BTreeMap::new();
    for (path, analysis) in graph_analysis.documents() {
        for occurrence in &analysis.occurrences {
            if occurrence.name != target.name {
                continue;
            }
            let Some(target_span) = occurrence.target else {
                continue;
            };
            if target_span != target.span {
                continue;
            }
            let occurrence_path = occurrence.target_path.as_deref().unwrap_or(path);
            if occurrence_path == target.path {
                spans_by_path
                    .entry(path.to_owned())
                    .or_default()
                    .push(occurrence.span);
            }
        }
    }
    spans_by_path
        .entry(target.path.clone())
        .or_default()
        .push(target.span);
    let mut changes = serde_json::Map::new();
    for (path, mut spans) in spans_by_path {
        let Some(file) = context.graph.file(&path) else {
            continue;
        };
        spans.sort_by_key(|span| (span.start, span.end));
        spans.dedup();
        let edits = spans
            .into_iter()
            .map(|span| {
                json!({
                    "range": range_to_lsp(&file.source, span),
                    "newText": new_name,
                })
            })
            .collect::<Vec<_>>();
        changes.insert(context.uri_for_path(&path), Value::Array(edits));
    }
    json!({"changes": Value::Object(changes)})
}

fn document_highlight_result(context: &DocumentContext, params: &Value) -> Vec<Value> {
    let source = context.source();
    let Some(offset) = cursor_offset(source, params) else {
        return Vec::new();
    };
    let analysis = context.analysis();
    let Some(target) = reference_target(context, &analysis, offset) else {
        return Vec::new();
    };
    let mut spans = analysis
        .occurrences
        .iter()
        .filter(|occurrence| {
            let occurrence_path = occurrence
                .target_path
                .as_deref()
                .unwrap_or(&context.document_path);
            occurrence.target == Some(target.span)
                && occurrence_path == target.path
                && occurrence.name == target.name
        })
        .map(|occurrence| occurrence.span)
        .collect::<Vec<_>>();
    if target.path == context.document_path {
        spans.push(target.span);
    }
    spans.sort_by_key(|span| (span.start, span.end));
    spans.dedup();
    spans
        .into_iter()
        .map(|span| json!({"range": range_to_lsp(source, span), "kind": 1}))
        .collect()
}

fn signature_help_result(context: &DocumentContext, params: &Value) -> Value {
    let source = context.source();
    let Some(offset) = cursor_offset(source, params) else {
        return Value::Null;
    };
    let Some(help) = signature_help_in_graph(
        &context.graph,
        &context.document_path,
        offset,
        context.target,
    ) else {
        return Value::Null;
    };
    let signatures = help
        .signatures
        .iter()
        .map(|signature| {
            let parameters = signature
                .parameters
                .iter()
                .map(|label| json!({"label": label}))
                .collect::<Vec<_>>();
            json!({
                "label": signature.label,
                "parameters": parameters,
            })
        })
        .collect::<Vec<_>>();
    json!({
        "signatures": signatures,
        "activeSignature": help.active_signature,
        "activeParameter": help.active_parameter,
    })
}

fn line_number(source: &str, mut byte: usize) -> u32 {
    byte = byte.min(source.len());
    while !source.is_char_boundary(byte) {
        byte -= 1;
    }
    u32::try_from(source[..byte].bytes().filter(|byte| *byte == b'\n').count()).unwrap_or(u32::MAX)
}

fn folding_range_result(source: &str, target: DocumentTarget) -> Vec<Value> {
    let mut entries = Vec::new();
    for (kind, spans) in [
        ("region", folding_spans_with_target(source, target)),
        ("comment", comment_folding_spans(source)),
    ] {
        for span in spans {
            let start_line = line_number(source, span.start);
            let end_line = line_number(source, span.end);
            if end_line > start_line {
                entries.push((start_line, end_line, kind));
            }
        }
    }
    entries.sort_by_key(|(start_line, end_line, kind)| (*start_line, *end_line, *kind));
    entries
        .into_iter()
        .map(|(start_line, end_line, kind)| {
            json!({
                "startLine": start_line,
                "endLine": end_line,
                "kind": kind,
            })
        })
        .collect()
}

fn collect_workspace_symbols(context: &DocumentContext, query: &str, results: &mut Vec<Value>) {
    collect_source_workspace_symbols(
        context.source(),
        &context.uri,
        query,
        context.target,
        results,
    );
}

fn collect_source_workspace_symbols(
    source: &str,
    uri: &str,
    query: &str,
    target: DocumentTarget,
    results: &mut Vec<Value>,
) {
    for symbol in document_symbols_with_target(source, target) {
        if !matches!(
            symbol.kind,
            DocumentSymbolKind::Function | DocumentSymbolKind::Constant
        ) || !symbol.name.to_lowercase().contains(query)
        {
            continue;
        }
        results.push(json!({
            "name": symbol.name,
            "kind": symbol_kind_number(symbol.kind),
            "location": {
                "uri": uri,
                "range": range_to_lsp(source, symbol.selection_range),
            },
        }));
    }
}

fn workspace_root(params: &Value) -> Option<PathBuf> {
    params
        .get("rootUri")
        .and_then(Value::as_str)
        .and_then(file_uri_to_path)
        .or_else(|| {
            params
                .pointer("/workspaceFolders/0/uri")
                .and_then(Value::as_str)
                .and_then(file_uri_to_path)
        })
        .or_else(|| {
            params
                .get("rootPath")
                .and_then(Value::as_str)
                .map(PathBuf::from)
        })
}

fn workspace_folders(params: &Value) -> Vec<PathBuf> {
    let folders = params
        .get("workspaceFolders")
        .and_then(Value::as_array)
        .map_or_else(Vec::new, |folders| {
            folders
                .iter()
                .filter_map(|folder| folder.get("uri").and_then(Value::as_str))
                .filter_map(file_uri_to_path)
                .collect::<Vec<_>>()
        });
    if folders.is_empty() {
        workspace_root(params).into_iter().collect()
    } else {
        folders
    }
}

const fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn percent_decode(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let high = hex_value(*bytes.get(index + 1)?)?;
            let low = hex_value(*bytes.get(index + 2)?)?;
            decoded.push((high << 4) | low);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(decoded).ok()
}

fn file_uri_to_path(uri: &str) -> Option<PathBuf> {
    let decoded = percent_decode(uri.strip_prefix("file://")?)?;
    if cfg!(windows) {
        let rest = decoded.strip_prefix('/')?;
        return Some(PathBuf::from(rest));
    }
    decoded.starts_with('/').then(|| PathBuf::from(decoded))
}

fn path_to_file_uri(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b':' | b'-' | b'_' | b'.' | b'~') {
            encoded.push(char::from(byte));
        } else {
            const HEX: &[u8; 16] = b"0123456789ABCDEF";
            encoded.push('%');
            encoded.push(char::from(HEX[usize::from(byte >> 4)]));
            encoded.push(char::from(HEX[usize::from(byte & 0x0F)]));
        }
    }
    if encoded.starts_with('/') {
        format!("file://{encoded}")
    } else {
        format!("file:///{encoded}")
    }
}

fn collect_bsl_files(directory: &Path, depth: usize, files: &mut Vec<PathBuf>) {
    if depth > 8 || files.len() >= 500 {
        return;
    }
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    let mut paths = entries
        .flatten()
        .map(|entry| entry.path())
        .collect::<Vec<_>>();
    paths.sort();
    for path in paths {
        if files.len() >= 500 {
            break;
        }
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let Ok(metadata) = fs::symlink_metadata(&path) else {
            continue;
        };
        if metadata.is_dir() {
            if name.starts_with('.') || matches!(name, "target" | "node_modules" | "build" | "dist")
            {
                continue;
            }
            collect_bsl_files(&path, depth + 1, files);
        } else if metadata.is_file()
            && path
                .extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| extension.eq_ignore_ascii_case("bsl"))
        {
            files.push(path);
        }
    }
}

fn collect_disk_workspace_symbols(
    root: &Path,
    query: &str,
    open_paths: &BTreeSet<PathBuf>,
    target: DocumentTarget,
    results: &mut Vec<Value>,
) {
    let mut files = Vec::new();
    collect_bsl_files(root, 0, &mut files);
    for path in files {
        if open_paths.contains(&path) {
            continue;
        }
        let Ok(source) = fs::read_to_string(&path) else {
            continue;
        };
        collect_source_workspace_symbols(&source, &path_to_file_uri(&path), query, target, results);
    }
}

fn selection_range_result(source: &str, params: &Value, target: DocumentTarget) -> Vec<Value> {
    let Some(positions) = params.get("positions").and_then(Value::as_array) else {
        return Vec::new();
    };
    positions
        .iter()
        .map(|position| {
            let line = position
                .get("line")
                .and_then(Value::as_u64)
                .and_then(|value| u32::try_from(value).ok())
                .unwrap_or(0);
            let character = position
                .get("character")
                .and_then(Value::as_u64)
                .and_then(|value| u32::try_from(value).ok())
                .unwrap_or(0);
            let offset = offset_from_lsp(source, line, character).unwrap_or(0);
            let mut parent: Option<Value> = None;
            for span in selection_spans_with_target(source, offset, target)
                .into_iter()
                .rev()
            {
                parent = Some(json!({
                    "range": range_to_lsp(source, span),
                    "parent": parent,
                }));
            }
            parent.unwrap_or_else(|| json!({"range": range_to_lsp(source, Span::point(offset))}))
        })
        .collect()
}

const SEMANTIC_TOKEN_TYPES: [&str; 8] = [
    "namespace",
    "function",
    "variable",
    "parameter",
    "property",
    "keyword",
    "string",
    "number",
];

fn semantic_tokens_result(context: &DocumentContext) -> Value {
    let source = context.source();
    let mut data = Vec::<u64>::new();
    let mut previous_line = 0_u64;
    let mut previous_character = 0_u64;
    for token in semantic_tokens_in_graph(&context.graph, &context.document_path, context.target) {
        let start = position_to_lsp(source, token.span.start);
        let end = position_to_lsp(source, token.span.end);
        let Some(line) = start.get("line").and_then(Value::as_u64) else {
            continue;
        };
        let Some(character) = start.get("character").and_then(Value::as_u64) else {
            continue;
        };
        let Some(end_line) = end.get("line").and_then(Value::as_u64) else {
            continue;
        };
        let Some(end_character) = end.get("character").and_then(Value::as_u64) else {
            continue;
        };
        if end_line != line || end_character <= character {
            continue;
        }
        let delta_line = line - previous_line;
        let delta_start = if delta_line == 0 {
            character - previous_character
        } else {
            character
        };
        data.extend([
            delta_line,
            delta_start,
            end_character - character,
            u64::from(token.kind.index()),
            0,
        ]);
        previous_line = line;
        previous_character = character;
    }
    json!({"data": data})
}

fn formatting_result(source: &str, params: &Value) -> Vec<Value> {
    let options = params.get("options");
    let tab_size = options
        .and_then(|value| value.get("tabSize"))
        .and_then(Value::as_u64)
        .and_then(|value| usize::try_from(value).ok())
        .unwrap_or(4)
        .clamp(1, 32);
    let insert_spaces = options
        .and_then(|value| value.get("insertSpaces"))
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let formatted = format_indentation(source, tab_size, insert_spaces);
    if formatted == source {
        return Vec::new();
    }
    vec![json!({
        "range": range_to_lsp(source, Span::new(0, source.len())),
        "newText": formatted,
    })]
}

fn import_from_note(note: &str) -> Option<&str> {
    note.strip_prefix("import `")?.split('`').next()
}

fn namespace_end_offset(source: &str) -> Option<usize> {
    let mut offset = 0;
    for line in source.split_inclusive('\n') {
        let trimmed = line.trim_start_matches('\u{feff}').trim_start();
        if trimmed.starts_with("namespace ") && trimmed.contains(';') {
            return Some(offset + line.len());
        }
        offset += line.len();
    }
    None
}

fn requested_range_offsets(source: &str, range: &Value) -> Option<(usize, usize)> {
    let start = range.get("start")?;
    let end = range.get("end")?;
    let start_line = u32::try_from(start.get("line")?.as_u64()?).ok()?;
    let start_character = u32::try_from(start.get("character")?.as_u64()?).ok()?;
    let end_line = u32::try_from(end.get("line")?.as_u64()?).ok()?;
    let end_character = u32::try_from(end.get("character")?.as_u64()?).ok()?;
    Some((
        offset_from_lsp(source, start_line, start_character)?,
        offset_from_lsp(source, end_line, end_character)?,
    ))
}

fn code_action_result(context: &DocumentContext, params: &Value) -> Vec<Value> {
    let source = context.source();
    let requested = params
        .get("range")
        .and_then(|range| requested_range_offsets(source, range));
    let Some(insertion) = namespace_end_offset(source) else {
        return Vec::new();
    };
    let analysis = context.analysis();
    let mut actions = Vec::new();
    let mut seen = BTreeSet::new();
    for diagnostic in &analysis.diagnostics {
        if diagnostic.code != "BSL3006" {
            continue;
        }
        if let Some((request_start, request_end)) = requested
            && !(diagnostic.span.start <= request_end && request_start <= diagnostic.span.end)
        {
            continue;
        }
        for note in &diagnostic.notes {
            let Some(module) = import_from_note(note) else {
                continue;
            };
            if !matches!(module, "std.exe" | "std.time" | "std.anchor")
                || source.contains(&format!("use {module};"))
                || !seen.insert(module.to_owned())
            {
                continue;
            }
            let newline = if insertion > 0 && !source[..insertion].ends_with('\n') {
                "\n"
            } else {
                ""
            };
            let mut changes = serde_json::Map::new();
            changes.insert(
                context.uri.clone(),
                json!([{
                    "range": range_to_lsp(source, Span::point(insertion)),
                    "newText": format!("{newline}use {module};\n"),
                }]),
            );
            actions.push(json!({
                "title": format!("Add `use {module}`"),
                "kind": "quickfix",
                "diagnostics": [diagnostic_to_lsp(source, diagnostic)],
                "edit": {"changes": Value::Object(changes)},
            }));
        }
    }
    actions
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
    use super::{Server, path_to_file_uri, read_message, write_message};
    use serde_json::{Value, json};
    use std::fs;
    use std::io::Cursor;
    use std::path::PathBuf;

    struct TempWorkspace {
        root: PathBuf,
    }

    impl TempWorkspace {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir().join(format!("bsc-lsp-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(&root).unwrap();
            Self { root }
        }

        fn root_uri(&self) -> String {
            path_to_file_uri(&self.root)
        }

        fn document_uri(&self, relative: &str) -> String {
            path_to_file_uri(&self.root.join(relative))
        }

        fn backend(&self, backend: &str) {
            fs::write(
                self.root.join("backslash.json"),
                format!(r#"{{"backend": "{backend}"}}"#),
            )
            .unwrap();
        }

        fn write(&self, relative: &str, text: &str) {
            let path = self.root.join(relative);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).unwrap();
            }
            fs::write(path, text).unwrap();
        }
    }

    impl Drop for TempWorkspace {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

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

    fn position(source: &str, offset: usize) -> Value {
        let before = &source[..offset];
        let line = before.matches('\n').count();
        let line_start = before.rfind('\n').map_or(0, |index| index + 1);
        let character = before[line_start..]
            .chars()
            .map(char::len_utf16)
            .sum::<usize>();
        json!({"line": line, "character": character})
    }

    const TARGET_SOURCE: &str = "\
namespace target;
#if BACKEND_1_20_1
fn default_symbol() {}
fn main() { let broken = missing_name; }
#elif BACKEND_1_20_4
fn preview_symbol() {}
fn main() {}
#endif
";

    const DEFAULT_SOURCE: &str = "\
namespace target;
#if BACKEND_1_20_1
fn main() {}
#elif BACKEND_1_20_4
fn main() { let broken = missing_name; }
#endif
";

    #[test]
    fn diagnostics_follow_open_change_and_close() {
        let mut server = Server::new();
        let uri = "file:///live.bsl";
        let invalid = "namespace live;\nfn main() {\n    raw { /return 1; };\n}\n";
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
        let source = "namespace demo;\nuse std.exe;\nconst LIMIT = 2;\nstruct Point { x: Int, y: Int }\nfn helper(a: Int) -> Int { let b = a + LIMIT; return b; }\nfn main() {}\nhook tick { state count = 0; count = count + 1; }\n";
        let _ = server.handle(&open(uri, source, 1));
        let out = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 7,
            "method": "textDocument/documentSymbol",
            "params": {"textDocument": {"uri": uri}},
        }));
        assert_eq!(out[0]["id"], 7);
        let symbols = out[0]["result"].as_array().unwrap();
        assert_eq!(symbols.len(), 7);
        let point = symbols
            .iter()
            .find(|symbol| symbol["name"] == "Point")
            .unwrap();
        assert_eq!(point["kind"], 23);
        let point_fields = point["children"].as_array().unwrap();
        assert_eq!(point_fields.len(), 2);
        assert_eq!(point_fields[0]["name"], "x");
        assert_eq!(point_fields[0]["kind"], 8);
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
    fn document_symbols_and_completion_cover_traits() {
        let mut server = Server::new();
        let uri = "file:///traits.bsl";
        let source = "namespace traits;\ntrait Show {\n    type Output;\n    fn show(self) -> Self::Output;\n}\nstruct Point {\n    x: Int,\n}\nimpl Show for Point {\n    type Output = Int;\n    fn show(self) -> Self::Output {\n        return self.x;\n    }\n}\nfn main() {\n    let p = Point { x: 1 };\n    let a = p.show();\n}\n";
        let _ = server.handle(&open(uri, source, 1));
        let out = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 30,
            "method": "textDocument/documentSymbol",
            "params": {"textDocument": {"uri": uri}},
        }));
        let symbols = out[0]["result"].as_array().unwrap();
        let show = symbols
            .iter()
            .find(|symbol| symbol["name"] == "Show")
            .unwrap();
        assert_eq!(show["kind"], 11);
        let children = show["children"].as_array().unwrap();
        let output = children
            .iter()
            .find(|child| child["name"] == "Output")
            .unwrap();
        assert_eq!(output["kind"], 26);
        let method = children
            .iter()
            .find(|child| child["name"] == "Show::show")
            .unwrap();
        assert_eq!(method["kind"], 12);
        let impl_output = symbols
            .iter()
            .find(|symbol| symbol["name"] == "Point::Output")
            .unwrap();
        assert_eq!(impl_output["kind"], 26);

        let completion_offset = source.find("let a = p.show();").unwrap();
        let before = &source[..completion_offset];
        let completion = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 31,
            "method": "textDocument/completion",
            "params": {
                "textDocument": {"uri": uri},
                "position": {
                    "line": before.matches('\n').count(),
                    "character": before.rsplit('\n').next().unwrap().len(),
                },
            },
        }));
        let items = completion[0]["result"]["items"].as_array().unwrap();
        let show_completion = items.iter().find(|item| item["label"] == "Show").unwrap();
        assert_eq!(show_completion["kind"], 8);
        assert!(
            items
                .iter()
                .any(|item| item["label"] == "trait" && item["kind"] == 14)
        );
        assert!(
            items
                .iter()
                .any(|item| item["label"] == "impl" && item["kind"] == 14)
        );
        assert!(
            items
                .iter()
                .any(|item| item["label"] == "for" && item["kind"] == 14)
        );
    }

    #[test]
    fn execute_matrix_operands_support_diagnostics_and_definition() {
        let mut server = Server::new();
        let uri = "file:///matrix.bsl";
        let source = "namespace live;\nuse std.exe;\nconst DIM = \"minecraft:overworld\";\nconst LIMIT = 2;\nfn main() {\n    execute as [select(@a, p => p.scores.count >= LIMIT), @a] in [DIM, \"minecraft:the_nether\"] {\n        tellraw(@s, \"ok\");\n    };\n}\n";
        let out = server.handle(&open(uri, source, 1));
        assert_eq!(out[0]["method"], "textDocument/publishDiagnostics");
        assert_eq!(out[0]["params"]["diagnostics"], json!([]));
        let dim_offset = source.find("in [DIM").unwrap() + 4;
        let definition = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 20,
            "method": "textDocument/definition",
            "params": {
                "textDocument": {"uri": uri},
                "position": position(source, dim_offset),
            },
        }));
        let locations = definition[0]["result"]
            .as_array()
            .unwrap_or_else(|| panic!("missing definitions: {definition:?}"));
        assert_eq!(locations.len(), 1);
        assert_eq!(locations[0]["range"]["start"]["line"], 2);
        let limit_offset = source.find(">= LIMIT").unwrap() + 3;
        let hover = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 21,
            "method": "textDocument/hover",
            "params": {
                "textDocument": {"uri": uri},
                "position": position(source, limit_offset),
            },
        }));
        let hover_value = hover[0]["result"]["contents"]["value"]
            .as_str()
            .unwrap_or_else(|| panic!("missing hover: {hover:?}"));
        assert!(hover_value.contains("const LIMIT = 2"), "{hover_value}");
    }

    #[test]
    fn hover_definition_references_and_completion_use_analyzer_scopes() {
        let mut server = Server::new();
        let uri = "file:///queries.bsl";
        let source = "namespace live;\nuse std.exe;\nconst LIMIT = 2;\nfn helper(a: Int) -> Int {\n    let b = a + LIMIT;\n    return b;\n}\nfn main() {\n    let x = helper(LIMIT);\n    let y = x + 1;\n    tellraw(@a, \"ok\");\n}\n";
        let _ = server.handle(&open(uri, source, 1));
        let position_at = |needle: &str| {
            let offset = source.find(needle).unwrap();
            let before = &source[..offset];
            let line = before.matches('\n').count();
            let character = before.rsplit('\n').next().unwrap().len();
            json!({"line": line, "character": character})
        };
        let hover = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 10,
            "method": "textDocument/hover",
            "params": {
                "textDocument": {"uri": uri},
                "position": position_at("helper(LIMIT)"),
            },
        }));
        assert!(
            hover[0]["result"]["contents"]["value"]
                .as_str()
                .unwrap()
                .contains("fn helper(a: Int) -> Int")
        );
        let definition = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 11,
            "method": "textDocument/definition",
            "params": {
                "textDocument": {"uri": uri},
                "position": position_at("helper(LIMIT)"),
            },
        }));
        let locations = definition[0]["result"].as_array().unwrap();
        assert_eq!(locations.len(), 1);
        assert_eq!(locations[0]["uri"], uri);
        assert_eq!(locations[0]["range"]["start"]["line"], 3);
        let references = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 12,
            "method": "textDocument/references",
            "params": {
                "textDocument": {"uri": uri},
                "position": position_at("helper(LIMIT)"),
                "context": {"includeDeclaration": true},
            },
        }));
        assert_eq!(references[0]["result"].as_array().unwrap().len(), 2);
        let completion_offset = source.find("let y").unwrap();
        let before = &source[..completion_offset];
        let completion_position = json!({
            "line": before.matches('\n').count(),
            "character": before.rsplit('\n').next().unwrap().len(),
        });
        let completion = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 13,
            "method": "textDocument/completion",
            "params": {
                "textDocument": {"uri": uri},
                "position": completion_position,
            },
        }));
        let labels = completion[0]["result"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|item| item["label"].as_str())
            .collect::<Vec<_>>();
        assert!(labels.contains(&"x"));
        assert!(labels.contains(&"helper"));
        assert!(labels.contains(&"LIMIT"));
        assert!(labels.contains(&"let"));
        assert!(labels.contains(&"struct"));
        assert!(!labels.contains(&"b"));
        assert!(!labels.contains(&"y"));
    }

    #[test]
    fn rename_and_highlight_are_semantic_and_skip_self_alias_spelling() {
        let mut server = Server::new();
        let uri = "file:///rename.bsl";
        let source = "namespace live;\nuse std.exe;\nfn helper(a: Int) -> Int {\n    let b = a;\n    return b;\n}\nfn main() { let x = helper(1); let y = x + 1; }\nhook player.hurt(player, _) {\n    tellraw(player, \"a\");\n    tellraw(self, \"b\");\n}\n";
        let _ = server.handle(&open(uri, source, 1));
        let position_at = |offset: usize| {
            let before = &source[..offset];
            let line = before.matches('\n').count();
            let character = before.rsplit('\n').next().unwrap().len();
            json!({"line": line, "character": character})
        };
        let helper_offset = source.find("helper(1)").unwrap();
        let prepare = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 20,
            "method": "textDocument/prepareRename",
            "params": {
                "textDocument": {"uri": uri},
                "position": position_at(helper_offset),
            },
        }));
        assert_eq!(prepare[0]["result"]["placeholder"], "helper");
        let rename = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 21,
            "method": "textDocument/rename",
            "params": {
                "textDocument": {"uri": uri},
                "position": position_at(helper_offset),
                "newName": "renamed",
            },
        }));
        let edits = rename[0]["result"]["changes"][uri].as_array().unwrap();
        assert_eq!(edits.len(), 2);
        assert!(edits.iter().all(|edit| edit["newText"] == "renamed"));
        let highlight = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 22,
            "method": "textDocument/documentHighlight",
            "params": {
                "textDocument": {"uri": uri},
                "position": position_at(helper_offset),
            },
        }));
        assert_eq!(highlight[0]["result"].as_array().unwrap().len(), 2);

        let self_offset = source.find("tellraw(self").unwrap() + 8;
        let prepare_self = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 23,
            "method": "textDocument/prepareRename",
            "params": {
                "textDocument": {"uri": uri},
                "position": position_at(self_offset),
            },
        }));
        assert_eq!(prepare_self[0]["result"], Value::Null);

        let binding_offset = source.find("hook player.hurt(player").unwrap() + 17;
        let binding_rename = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 24,
            "method": "textDocument/rename",
            "params": {
                "textDocument": {"uri": uri},
                "position": position_at(binding_offset),
                "newName": "actor",
            },
        }));
        let binding_edits = binding_rename[0]["result"]["changes"][uri]
            .as_array()
            .unwrap();
        assert_eq!(binding_edits.len(), 2);
        assert!(binding_edits.iter().all(|edit| edit["newText"] == "actor"));
        assert_eq!(binding_edits[0]["range"]["start"]["line"], 7);
        for new_name in [
            "let",
            "enum",
            "as",
            "struct",
            "async",
            "spawn",
            "Task",
            "wait_until",
        ] {
            let invalid = server.handle(&json!({
                "jsonrpc": "2.0",
                "id": 25,
                "method": "textDocument/rename",
                "params": {
                    "textDocument": {"uri": uri},
                    "position": position_at(helper_offset),
                    "newName": new_name,
                },
            }));
            assert_eq!(invalid[0]["result"], Value::Null);
        }
    }

    #[test]
    fn completion_respects_lexical_context_and_std_member_suffixes() {
        let mut server = Server::new();
        let uri = "file:///context.bsl";
        let source = "namespace live;\nuse std.exe;\nfn main() {\n    tellraw(@a, \"hello\");\n    // comment\n    let x = std.\n}\n";
        let _ = server.handle(&open(uri, source, 1));
        let completion_id = |id: u32, offset: usize| {
            let before = &source[..offset];
            let line = before.matches('\n').count();
            let character = before.rsplit('\n').next().unwrap().len();
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "method": "textDocument/completion",
                "params": {
                    "textDocument": {"uri": uri},
                    "position": {"line": line, "character": character},
                },
            })
        };
        let string = server.handle(&completion_id(30, source.find("hello").unwrap() + 2));
        assert_eq!(string[0]["result"]["items"], json!([]));
        let comment = server.handle(&completion_id(31, source.find("comment").unwrap() + 2));
        assert_eq!(comment[0]["result"]["items"], json!([]));
        let dot = source.find("std.\n").unwrap() + 4;
        let members = server.handle(&completion_id(32, dot));
        let items = members[0]["result"]["items"].as_array().unwrap();
        let labels = items
            .iter()
            .filter_map(|item| item["label"].as_str())
            .collect::<Vec<_>>();
        assert_eq!(labels, ["time", "exe", "anchor"]);
        assert_eq!(items[0]["textEdit"]["newText"], "time");
        assert_eq!(
            items[0]["textEdit"]["range"]["start"],
            items[0]["textEdit"]["range"]["end"]
        );
    }

    #[test]
    fn completion_offers_minecraft_command_wrappers() {
        let mut server = Server::new();
        let uri = "file:///mc-wrappers.bsl";
        let source = "namespace live;\nfn main() {\n    mc_t\n}\n";
        let _ = server.handle(&open(uri, source, 1));
        let offset = source.find("mc_t").unwrap() + 4;
        let before = &source[..offset];
        let line = before.matches('\n').count();
        let character = before.rsplit('\n').next().unwrap().len();
        let out = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 33,
            "method": "textDocument/completion",
            "params": {
                "textDocument": {"uri": uri},
                "position": {"line": line, "character": character},
            },
        }));
        let labels = out[0]["result"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|item| item["label"].as_str())
            .collect::<Vec<_>>();
        assert!(labels.contains(&"mc_time"));
        assert!(labels.contains(&"mc_tp"));
        assert!(!labels.contains(&"mc_advancement"));
        assert!(
            labels
                .iter()
                .filter(|label| label.starts_with("mc_"))
                .all(|label| label.starts_with("mc_t"))
        );
    }

    #[test]
    fn signature_help_returns_user_parameter_names_and_active_parameter() {
        let mut server = Server::new();
        let uri = "file:///signature.bsl";
        let source = "namespace live;\nfn helper(a: Int, b: Int) -> Int { return a + b; }\nfn main() {\n    let x = helper(1, 2);\n}\n";
        let _ = server.handle(&open(uri, source, 1));
        let offset = source.find("helper(1, 2)").unwrap() + 10;
        let before = &source[..offset];
        let line = before.matches('\n').count();
        let character = before.rsplit('\n').next().unwrap().len();
        let out = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 40,
            "method": "textDocument/signatureHelp",
            "params": {
                "textDocument": {"uri": uri},
                "position": {"line": line, "character": character},
            },
        }));
        assert_eq!(
            out[0]["result"]["signatures"][0]["label"],
            "fn helper(a: Int, b: Int) -> Int"
        );
        assert_eq!(
            out[0]["result"]["signatures"][0]["parameters"][1]["label"],
            "b: Int"
        );
        assert_eq!(out[0]["result"]["activeParameter"], 1);
        let outside = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 41,
            "method": "textDocument/signatureHelp",
            "params": {
                "textDocument": {"uri": uri},
                "position": {"line": 0, "character": 0},
            },
        }));
        assert_eq!(outside[0]["result"], Value::Null);
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn overloads_drive_hover_definition_references_rename_completion_and_signature_help() {
        let mut server = Server::new();
        let uri = "file:///overloads.bsl";
        let source = "namespace live;\npub fn value(input: Int) -> Int {\n    return input;\n}\npub fn value(input: Bool) -> Int {\n    if input {\n        return 1;\n    }\n    return 0;\n}\nfn choose(input: Int) -> Int {\n    return input;\n}\nfn choose(input: Bool) -> Int {\n    if input {\n        return 1;\n    }\n    return 0;\n}\nfn main() {\n    let a = choose(1);\n    let b = choose(true);\n    let c = value(1);\n}\n";
        let _ = server.handle(&open(uri, source, 1));
        let position_at_offset = |offset: usize| {
            let before = &source[..offset];
            json!({
                "line": before.matches('\n').count(),
                "character": before.rsplit('\n').next().unwrap().len(),
            })
        };
        let hover = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 50,
            "method": "textDocument/hover",
            "params": {
                "textDocument": {"uri": uri},
                "position": position_at_offset(source.find("choose(true)").unwrap()),
            },
        }));
        assert!(
            hover[0]["result"]["contents"]["value"]
                .as_str()
                .unwrap()
                .contains("fn choose(input: Bool) -> Int")
        );
        let public_hover = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 51,
            "method": "textDocument/hover",
            "params": {
                "textDocument": {"uri": uri},
                "position": position_at_offset(source.find("value(1)").unwrap()),
            },
        }));
        let public_hover_value = public_hover[0]["result"]["contents"]["value"]
            .as_str()
            .unwrap();
        assert!(
            public_hover_value.contains("fn value(input: Int) -> Int"),
            "{public_hover_value}"
        );
        assert!(
            public_hover_value.contains("[public: live:value__int_"),
            "{public_hover_value}"
        );

        let bool_definition = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 52,
            "method": "textDocument/definition",
            "params": {
                "textDocument": {"uri": uri},
                "position": position_at_offset(source.find("choose(true)").unwrap()),
            },
        }));
        let bool_definition_start =
            position_at_offset(source.find("fn choose(input: Bool)").unwrap() + "fn ".len());
        assert_eq!(
            bool_definition[0]["result"][0]["range"]["start"],
            bool_definition_start
        );
        let int_definition = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 53,
            "method": "textDocument/definition",
            "params": {
                "textDocument": {"uri": uri},
                "position": position_at_offset(source.find("choose(1)").unwrap()),
            },
        }));
        let int_definition_start =
            position_at_offset(source.find("fn choose(input: Int)").unwrap() + "fn ".len());
        assert_eq!(
            int_definition[0]["result"][0]["range"]["start"],
            int_definition_start
        );
        assert_ne!(bool_definition_start, int_definition_start);

        let references = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 54,
            "method": "textDocument/references",
            "params": {
                "textDocument": {"uri": uri},
                "position": position_at_offset(source.find("choose(true)").unwrap()),
                "context": {"includeDeclaration": true},
            },
        }));
        let reference_lines: Vec<u64> = references[0]["result"]
            .as_array()
            .unwrap()
            .iter()
            .map(|location| location["range"]["start"]["line"].as_u64().unwrap())
            .collect();
        assert_eq!(reference_lines, [13, 21], "{reference_lines:?}");

        let rename = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 55,
            "method": "textDocument/rename",
            "params": {
                "textDocument": {"uri": uri},
                "position": position_at_offset(source.find("choose(1)").unwrap()),
                "newName": "pick",
            },
        }));
        let edits = rename[0]["result"]["changes"][uri].as_array().unwrap();
        let rename_lines: Vec<u64> = edits
            .iter()
            .map(|edit| edit["range"]["start"]["line"].as_u64().unwrap())
            .collect();
        assert_eq!(rename_lines, [10, 20], "{rename_lines:?}");
        assert!(
            edits
                .iter()
                .all(|edit| edit["newText"].as_str() == Some("pick"))
        );

        let completion_offset = source.find("let b = choose(true)").unwrap();
        let completion = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 56,
            "method": "textDocument/completion",
            "params": {
                "textDocument": {"uri": uri},
                "position": position_at_offset(completion_offset),
            },
        }));
        let items = completion[0]["result"]["items"].as_array().unwrap();
        let choose_details: Vec<&str> = items
            .iter()
            .filter(|item| item["label"] == "choose")
            .filter_map(|item| item["detail"].as_str())
            .collect();
        assert_eq!(choose_details.len(), 2, "{choose_details:?}");
        assert!(
            choose_details
                .iter()
                .any(|detail| detail.contains("choose(input: Int)"))
        );
        assert!(
            choose_details
                .iter()
                .any(|detail| detail.contains("choose(input: Bool)"))
        );
        let value_details: Vec<&str> = items
            .iter()
            .filter(|item| item["label"] == "value")
            .filter_map(|item| item["detail"].as_str())
            .collect();
        assert_eq!(value_details.len(), 2, "{value_details:?}");
        assert!(
            value_details
                .iter()
                .any(|detail| detail.contains("[public: live:value__int_"))
        );
        assert!(
            value_details
                .iter()
                .any(|detail| detail.contains("[public: live:value__bool_"))
        );

        let signature = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 57,
            "method": "textDocument/signatureHelp",
            "params": {
                "textDocument": {"uri": uri},
                "position": position_at_offset(
                    source.find("choose(true)").unwrap() + "choose(".len(),
                ),
            },
        }));
        let signatures = signature[0]["result"]["signatures"].as_array().unwrap();
        assert_eq!(signatures.len(), 2, "{signatures:?}");
        assert!(
            signatures
                .iter()
                .any(|item| item["label"] == "fn choose(input: Int) -> Int")
        );
        assert!(
            signatures
                .iter()
                .any(|item| item["label"] == "fn choose(input: Bool) -> Int")
        );
        assert_eq!(signature[0]["result"]["activeSignature"], 0);
        assert_eq!(signature[0]["result"]["activeParameter"], 0);
    }

    #[test]
    fn folding_ranges_skip_single_line_declarations_and_cover_blocks() {
        let mut server = Server::new();
        let uri = "file:///fold.bsl";
        let source = "namespace live;\nfn helper(a: Int) -> Int {\n    if a > 0 {\n        return a;\n    }\n    return 0;\n}\nfn main() {\n    let x = 1;\n    while x > 0 {\n        x = x - 1;\n    }\n}\n// note one\n// note two\n";
        let _ = server.handle(&open(uri, source, 1));
        let out = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 50,
            "method": "textDocument/foldingRange",
            "params": {"textDocument": {"uri": uri}},
        }));
        let ranges = out[0]["result"].as_array().unwrap();
        assert!(
            ranges
                .iter()
                .any(|range| range["startLine"] == 1 && range["endLine"] == 6)
        );
        assert!(
            ranges
                .iter()
                .any(|range| range["startLine"] == 2 && range["endLine"] == 4)
        );
        assert!(
            ranges
                .iter()
                .any(|range| range["startLine"] == 9 && range["endLine"] == 11)
        );
        assert!(
            ranges
                .iter()
                .all(|range| range["endLine"].as_u64() > range["startLine"].as_u64())
        );
        assert!(ranges.iter().any(|range| {
            range["kind"] == "comment" && range["startLine"] == 13 && range["endLine"] == 14
        }));
    }

    #[test]
    fn code_actions_add_missing_std_import_after_namespace() {
        let mut server = Server::new();
        let uri = "file:///quickfix.bsl";
        let source = "namespace live;\nfn main() { tellraw(@a, \"hi\"); }\n";
        let _ = server.handle(&open(uri, source, 1));
        let out = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 60,
            "method": "textDocument/codeAction",
            "params": {
                "textDocument": {"uri": uri},
                "range": {
                    "start": {"line": 1, "character": 0},
                    "end": {"line": 1, "character": 30},
                },
                "context": {"diagnostics": [], "only": ["quickfix"]},
            },
        }));
        let actions = out[0]["result"].as_array().unwrap();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0]["title"], "Add `use std.exe`");
        assert_eq!(actions[0]["kind"], "quickfix");
        let edits = actions[0]["edit"]["changes"][uri].as_array().unwrap();
        assert_eq!(edits.len(), 1);
        assert_eq!(edits[0]["newText"], "use std.exe;\n");
        assert_eq!(edits[0]["range"]["start"]["line"], 1);
        assert_eq!(edits[0]["range"]["start"]["character"], 0);
    }

    #[test]
    fn semantic_tokens_return_relative_typed_data() {
        let mut server = Server::new();
        let uri = "file:///semantic.bsl";
        let source = "namespace live;\nconst LIMIT = 2;\nfn main() { let x = LIMIT + 1; }\n";
        let _ = server.handle(&open(uri, source, 1));
        let out = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 70,
            "method": "textDocument/semanticTokens/full",
            "params": {"textDocument": {"uri": uri}},
        }));
        let data = out[0]["result"]["data"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_u64().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(data.len() % 5, 0);
        let kinds = data.chunks(5).map(|chunk| chunk[3]).collect::<Vec<_>>();
        assert!(kinds.contains(&1));
        assert!(kinds.contains(&2));
        assert!(kinds.contains(&5));
        assert!(kinds.contains(&7));
    }

    #[test]
    fn formatting_returns_one_edit_with_requested_indentation() {
        let mut server = Server::new();
        let uri = "file:///format.bsl";
        let source =
            "namespace live;\nfn main() {\nlet x = 1;\nif x > 0 {\ntellraw(@a, \"ok\");\n}\n}\n";
        let _ = server.handle(&open(uri, source, 1));
        let out = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 80,
            "method": "textDocument/formatting",
            "params": {
                "textDocument": {"uri": uri},
                "options": {"tabSize": 2, "insertSpaces": true},
            },
        }));
        let edits = out[0]["result"].as_array().unwrap();
        assert_eq!(edits.len(), 1);
        assert_eq!(
            edits[0]["newText"],
            "namespace live;\nfn main() {\n  let x = 1;\n  if x > 0 {\n    tellraw(@a, \"ok\");\n  }\n}\n"
        );
        let formatted_uri = "file:///formatted.bsl";
        let formatted = "namespace live;\nfn main() {\n  let x = 1;\n  if x > 0 {\n    tellraw(@a, \"ok\");\n  }\n}\n";
        let _ = server.handle(&open(formatted_uri, formatted, 1));
        let already = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 81,
            "method": "textDocument/formatting",
            "params": {
                "textDocument": {"uri": formatted_uri},
                "options": {"tabSize": 2, "insertSpaces": true},
            },
        }));
        assert_eq!(already[0]["result"], json!([]));
    }

    #[test]
    fn workspace_symbols_search_open_documents_and_report_locations() {
        let mut server = Server::new();
        let first = "file:///one.bsl";
        let second = "file:///two.bsl";
        let _ = server.handle(&open(
            first,
            "namespace one;\nfn helper(a: Int) -> Int { return a; }\nfn main() {}\n",
            1,
        ));
        let _ = server.handle(&open(
            second,
            "namespace two;\nconst HELPER_LIMIT = 2;\nfn main() {}\n",
            1,
        ));
        let out = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 90,
            "method": "workspace/symbol",
            "params": {"query": "hel"},
        }));
        let symbols = out[0]["result"].as_array().unwrap();
        assert_eq!(symbols.len(), 2);
        let helper = symbols
            .iter()
            .find(|symbol| symbol["name"] == "helper")
            .unwrap();
        assert_eq!(helper["kind"], 12);
        assert_eq!(helper["location"]["uri"], first);
        assert_eq!(helper["location"]["range"]["start"]["line"], 1);
        let constant = symbols
            .iter()
            .find(|symbol| symbol["name"] == "HELPER_LIMIT")
            .unwrap();
        assert_eq!(constant["kind"], 14);
        assert_eq!(constant["location"]["uri"], second);
    }

    #[test]
    fn completion_offers_supported_hook_events_and_event_members() {
        let mut server = Server::new();
        let uri = "file:///hooks.bsl";
        let source = "namespace live;\nhook player.\n";
        let _ = server.handle(&open(uri, source, 1));
        let before = &source[..source.len() - 1];
        let line = before.matches('\n').count();
        let character = before.rsplit('\n').next().unwrap().len();
        let out = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 100,
            "method": "textDocument/completion",
            "params": {
                "textDocument": {"uri": uri},
                "position": {"line": line, "character": character},
            },
        }));
        let labels = out[0]["result"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|item| item["label"].as_str())
            .collect::<Vec<_>>();
        assert!(labels.contains(&"hurt"));
        assert!(labels.contains(&"hurt_entity"));
        assert!(labels.contains(&"filled_bucket"));
        assert!(!labels.contains(&"tick"));
        let event_items = out[0]["result"]["items"].as_array().unwrap();
        assert!(event_items.iter().all(|item| item["kind"] == 23));
    }

    #[test]
    fn workspace_symbols_scan_closed_files_once_and_use_file_uri() {
        let root = std::env::temp_dir().join(format!("bsc-lsp-workspace-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("src")).unwrap();
        let closed = root.join("src").join("closed.bsl");
        let open_file = root.join("open.bsl");
        fs::write(&closed, "namespace closed;\nfn closed_helper() {}\n").unwrap();
        fs::write(&open_file, "namespace open;\nfn open_helper() {}\n").unwrap();
        let root_uri = path_to_file_uri(&root);
        let open_uri = path_to_file_uri(&open_file);
        let mut server = Server::new();
        let _ = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {"rootUri": root_uri},
        }));
        let _ = server.handle(&open(
            &open_uri,
            "namespace open;\nfn open_helper() {}\n",
            1,
        ));
        let out = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "workspace/symbol",
            "params": {"query": "helper"},
        }));
        let symbols = out[0]["result"].as_array().unwrap();
        assert_eq!(symbols.len(), 2);
        let closed_symbol = symbols
            .iter()
            .find(|symbol| symbol["name"] == "closed_helper")
            .unwrap();
        assert_eq!(closed_symbol["location"]["uri"], path_to_file_uri(&closed));
        assert_eq!(
            symbols
                .iter()
                .filter(|symbol| symbol["name"] == "open_helper")
                .count(),
            1
        );
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn selection_ranges_return_nested_parent_chain_with_utf16_positions() {
        let mut server = Server::new();
        let uri = "file:///selection.bsl";
        let source = "namespace live;\nfn main() {\n    let x = helper(1);\n}\n";
        let _ = server.handle(&open(uri, source, 1));
        let offset = source.find("1)").unwrap();
        let before = &source[..offset];
        let line = before.matches('\n').count();
        let character = before.rsplit('\n').next().unwrap().len();
        let out = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 110,
            "method": "textDocument/selectionRange",
            "params": {
                "textDocument": {"uri": uri},
                "positions": [{"line": line, "character": character}],
            },
        }));
        let selection = &out[0]["result"][0];
        assert_eq!(selection["range"]["start"]["line"], line);
        assert_eq!(selection["range"]["start"]["character"], character);
        assert_eq!(selection["range"]["end"]["character"], character);
        let parentheses = &selection["parent"]["range"];
        assert_eq!(parentheses["start"]["character"], character - 1);
        assert_eq!(parentheses["end"]["character"], character + 2);
        assert!(
            selection["parent"]["parent"]["range"]["end"]["character"]
                .as_u64()
                .unwrap()
                > parentheses["end"]["character"].as_u64().unwrap()
        );
        let mut outer = selection;
        while !outer["parent"].is_null() {
            outer = &outer["parent"];
        }
        assert_eq!(outer["range"]["start"]["line"], 0);
        assert_eq!(outer["range"]["start"]["character"], 0);
        assert_eq!(outer["range"]["end"]["line"], 4);
    }

    #[test]
    fn workspace_backslash_json_selects_target_and_refreshes_documents() {
        let workspace = TempWorkspace::new("target");
        workspace.backend("1.20.1");
        let uri = workspace.document_uri("src/main.bsl");
        let mut server = Server::new();
        let _ = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {"rootUri": workspace.root_uri()},
        }));
        let opened = server.handle(&open(&uri, TARGET_SOURCE, 1));
        assert_ne!(opened[0]["params"]["diagnostics"], json!([]));
        workspace.backend("1.20.4");
        let refreshed = server.handle(&json!({
            "jsonrpc": "2.0",
            "method": "workspace/didChangeWatchedFiles",
            "params": {"changes": []},
        }));
        let published = refreshed
            .iter()
            .find(|message| {
                message["method"] == "textDocument/publishDiagnostics"
                    && message["params"]["uri"] == uri
            })
            .unwrap_or_else(|| unreachable!("missing refreshed diagnostics"));
        assert_eq!(published["params"]["diagnostics"], json!([]));
        let symbols = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "textDocument/documentSymbol",
            "params": {"textDocument": {"uri": uri}},
        }));
        let symbols = symbols[0]["result"].as_array().unwrap();
        assert!(
            symbols
                .iter()
                .any(|symbol| symbol["name"] == "preview_symbol"),
            "{symbols:?}"
        );
        assert!(
            !symbols
                .iter()
                .any(|symbol| symbol["name"] == "default_symbol"),
            "{symbols:?}"
        );
    }

    #[test]
    fn invalid_workspace_backend_falls_back_to_default_target() {
        let workspace = TempWorkspace::new("invalid-target");
        workspace.backend("1.21.2");
        let uri = workspace.document_uri("src/main.bsl");
        let mut server = Server::new();
        let _ = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {"rootUri": workspace.root_uri()},
        }));
        let opened = server.handle(&open(&uri, DEFAULT_SOURCE, 1));
        assert_eq!(opened[0]["params"]["diagnostics"], json!([]));
        assert!(opened.iter().any(|message| {
            message["method"] == "window/showMessage"
                && message["params"]["type"] == 2
                && message["params"]["message"]
                    .as_str()
                    .is_some_and(|text| text.contains("cannot select backend"))
        }));
    }

    #[test]
    fn workspace_without_configuration_uses_default_target() {
        let workspace = TempWorkspace::new("no-config");
        let uri = workspace.document_uri("src/main.bsl");
        let mut server = Server::new();
        let _ = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {"rootUri": workspace.root_uri()},
        }));
        let opened = server.handle(&open(&uri, DEFAULT_SOURCE, 1));
        assert_eq!(opened[0]["params"]["diagnostics"], json!([]));
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn module_graph_serves_cross_file_navigation_and_rename() {
        let workspace = TempWorkspace::new("module-graph");
        workspace.write(
            "backslash.json",
            r#"{"source": "src/main.bsl", "includes": ["src/util.bsl"]}"#,
        );
        let root = "\
namespace app;
use app.util;
fn main() {
    let total = helper(1);
}
";
        let util = "\
namespace app;
export helper;
fn helper(value: Int) -> Int {
    return value + 1;
}
";
        workspace.write("src/main.bsl", root);
        workspace.write("src/util.bsl", util);
        let root_uri = workspace.document_uri("src/main.bsl");
        let util_uri = workspace.document_uri("src/util.bsl");
        let mut server = Server::new();
        let _ = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {"rootUri": workspace.root_uri()},
        }));
        let opened = server.handle(&open(&root_uri, root, 1));
        assert_eq!(opened[0]["params"]["diagnostics"], json!([]));
        let call_offset = root.find("helper(1)").unwrap();
        let hover = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "textDocument/hover",
            "params": {
                "textDocument": {"uri": root_uri},
                "position": position(root, call_offset),
            },
        }));
        assert!(
            hover[0]["result"]["contents"]["value"]
                .as_str()
                .is_some_and(|value| value.contains("fn helper(value: Int) -> Int")),
            "{hover:?}"
        );
        let definition = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "textDocument/definition",
            "params": {
                "textDocument": {"uri": root_uri},
                "position": position(root, call_offset),
            },
        }));
        let locations = definition[0]["result"].as_array().unwrap();
        assert_eq!(locations.len(), 1);
        assert_eq!(locations[0]["uri"], util_uri);
        assert_eq!(locations[0]["range"]["start"]["line"], 2);
        let help_offset = call_offset + "helper(".len();
        let signature = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "textDocument/signatureHelp",
            "params": {
                "textDocument": {"uri": root_uri},
                "position": position(root, help_offset),
            },
        }));
        assert_eq!(
            signature[0]["result"]["signatures"][0]["label"],
            "fn helper(value: Int) -> Int"
        );
        let completion_offset = root.find("let total").unwrap();
        let completion = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "textDocument/completion",
            "params": {
                "textDocument": {"uri": root_uri},
                "position": position(root, completion_offset),
            },
        }));
        let labels = completion[0]["result"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|item| item["label"].as_str())
            .collect::<Vec<_>>();
        assert!(labels.contains(&"helper"), "{labels:?}");
        let references = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 6,
            "method": "textDocument/references",
            "params": {
                "textDocument": {"uri": root_uri},
                "position": position(root, call_offset),
                "context": {"includeDeclaration": true},
            },
        }));
        let locations = references[0]["result"].as_array().unwrap();
        assert_eq!(locations.len(), 2, "{locations:?}");
        assert!(locations.iter().any(|location| location["uri"] == util_uri));
        assert!(locations.iter().any(|location| location["uri"] == root_uri));
        let rename = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 7,
            "method": "textDocument/rename",
            "params": {
                "textDocument": {"uri": root_uri},
                "position": position(root, call_offset),
                "newName": "sum",
            },
        }));
        let changes = rename[0]["result"]["changes"].as_object().unwrap();
        assert_eq!(changes.len(), 2, "{changes:?}");
        assert_eq!(changes[util_uri.as_str()].as_array().unwrap().len(), 1);
        assert_eq!(changes[root_uri.as_str()].as_array().unwrap().len(), 1);
    }

    #[test]
    fn module_graph_analyzes_an_open_included_module() {
        let workspace = TempWorkspace::new("module-included");
        workspace.write(
            "backslash.json",
            r#"{"source": "src/main.bsl", "includes": ["src/util.bsl"]}"#,
        );
        let root = "\
namespace app;
use app.util;
fn main() {
    helper();
}
";
        let util = "\
namespace app;
export helper;
fn helper() {
    let broken = missing_name;
}
";
        workspace.write("src/main.bsl", root);
        let util_uri = workspace.document_uri("src/util.bsl");
        let mut server = Server::new();
        let _ = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {"rootUri": workspace.root_uri()},
        }));
        let opened = server.handle(&open(&util_uri, util, 1));
        let diagnostics = opened[0]["params"]["diagnostics"].as_array().unwrap();
        assert!(
            diagnostics
                .iter()
                .any(|diagnostic| diagnostic["code"] == "BSL3005"),
            "{diagnostics:?}"
        );
        assert!(
            !diagnostics
                .iter()
                .any(|diagnostic| diagnostic["code"] == "BSL3004"),
            "included modules must not be diagnosed as roots: {diagnostics:?}"
        );
        let symbols = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "textDocument/documentSymbol",
            "params": {"textDocument": {"uri": util_uri}},
        }));
        assert!(
            symbols[0]["result"]
                .as_array()
                .unwrap()
                .iter()
                .any(|symbol| symbol["name"] == "helper"),
            "{symbols:?}"
        );
    }

    #[test]
    fn module_graph_derives_source_backed_standard_library_docs() {
        let workspace = TempWorkspace::new("module-stdlib");
        let source = "\
namespace app;
use std.exe;
fn main() {
    translate(1, 2, 3);
}
";
        let uri = workspace.document_uri("src/main.bsl");
        let mut server = Server::new();
        let _ = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {"rootUri": workspace.root_uri()},
        }));
        let _ = server.handle(&open(&uri, source, 1));
        let offset = source.find("translate(1").unwrap();
        let hover = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "textDocument/hover",
            "params": {
                "textDocument": {"uri": uri},
                "position": position(source, offset),
            },
        }));
        assert!(
            hover[0]["result"]["contents"]["value"]
                .as_str()
                .is_some_and(|value| value.contains("standard-library fn translate")),
            "{hover:?}"
        );
        let call_offset = offset + "translate(".len();
        let signature = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "textDocument/signatureHelp",
            "params": {
                "textDocument": {"uri": uri},
                "position": position(source, call_offset),
            },
        }));
        assert_eq!(
            signature[0]["result"]["signatures"][0]["label"],
            "fn translate(x: const Int, y: const Int, z: const Int) -> Void"
        );
        let completion = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "textDocument/completion",
            "params": {
                "textDocument": {"uri": uri},
                "position": position(source, offset),
            },
        }));
        assert!(
            completion[0]["result"]["items"]
                .as_array()
                .unwrap()
                .iter()
                .any(|item| {
                    item["label"] == "translate"
                        && item["detail"].as_str().is_some_and(|detail| {
                            detail.starts_with("standard-library fn translate")
                        })
                }),
            "{completion:?}"
        );
    }

    #[test]
    fn module_changes_republish_dependent_open_documents() {
        let workspace = TempWorkspace::new("module-refresh");
        workspace.write(
            "backslash.json",
            r#"{"source": "src/main.bsl", "includes": ["src/util.bsl"]}"#,
        );
        let root = "\
namespace app;
use app.util;
fn main() {
    helper();
}
";
        let util = "\
namespace app;
export helper;
fn helper() {}
";
        workspace.write("src/main.bsl", root);
        workspace.write("src/util.bsl", util);
        let root_uri = workspace.document_uri("src/main.bsl");
        let util_uri = workspace.document_uri("src/util.bsl");
        let mut server = Server::new();
        let _ = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {"rootUri": workspace.root_uri()},
        }));
        let _ = server.handle(&open(&root_uri, root, 1));
        let _ = server.handle(&open(&util_uri, util, 1));
        let changed = "\
namespace app;
fn helper() {}
";
        let refreshed = server.handle(&json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didChange",
            "params": {
                "textDocument": {"uri": util_uri, "version": 2},
                "contentChanges": [{"text": changed}],
            },
        }));
        let published = refreshed.iter().find(|message| {
            message["method"] == "textDocument/publishDiagnostics"
                && message["params"]["uri"] == root_uri
        });
        let published = published.unwrap_or_else(|| unreachable!("missing root refresh"));
        assert_ne!(published["params"]["diagnostics"], json!([]));
    }

    #[test]
    fn module_configuration_changes_reload_includes() {
        let workspace = TempWorkspace::new("module-config");
        workspace.write("backslash.json", r#"{"source": "src/main.bsl"}"#);
        let root = "\
namespace app;
use app.util;
fn main() {
    helper();
}
";
        workspace.write("src/main.bsl", root);
        workspace.write(
            "src/util.bsl",
            "namespace app;\nexport helper;\nfn helper() {}\n",
        );
        let root_uri = workspace.document_uri("src/main.bsl");
        let mut server = Server::new();
        let _ = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {"rootUri": workspace.root_uri()},
        }));
        let opened = server.handle(&open(&root_uri, root, 1));
        assert_ne!(opened[0]["params"]["diagnostics"], json!([]));
        workspace.write(
            "backslash.json",
            r#"{"source": "src/main.bsl", "includes": ["src/util.bsl"]}"#,
        );
        let refreshed = server.handle(&json!({
            "jsonrpc": "2.0",
            "method": "workspace/didChangeWatchedFiles",
            "params": {"changes": []},
        }));
        let published = refreshed
            .iter()
            .find(|message| {
                message["method"] == "textDocument/publishDiagnostics"
                    && message["params"]["uri"] == root_uri
            })
            .unwrap_or_else(|| unreachable!("missing refreshed diagnostics"));
        assert_eq!(published["params"]["diagnostics"], json!([]));
    }

    #[test]
    fn multiple_workspace_folders_use_their_own_targets() {
        let first = TempWorkspace::new("multi-a");
        let second = TempWorkspace::new("multi-b");
        first.backend("1.20.1");
        second.backend("1.20.4");
        let first_uri = first.document_uri("src/main.bsl");
        let second_uri = second.document_uri("src/main.bsl");
        let mut server = Server::new();
        let _ = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "workspaceFolders": [
                    {"uri": first.root_uri(), "name": "first"},
                    {"uri": second.root_uri(), "name": "second"},
                ],
            },
        }));
        let opened = server.handle(&open(&first_uri, TARGET_SOURCE, 1));
        assert_ne!(opened[0]["params"]["diagnostics"], json!([]));
        let opened = server.handle(&open(&second_uri, TARGET_SOURCE, 1));
        assert_eq!(opened[0]["params"]["diagnostics"], json!([]));
    }

    #[test]
    #[allow(clippy::assert_is_empty, clippy::too_many_lines)]
    fn async_task_and_wait_until_surface_in_hover_completion_signature_and_rename() {
        let mut server = Server::new();
        let uri = "file:///async.bsl";
        let source = "namespace live;\nuse std.time;\nstruct Boxed { value: Int }\nimpl Boxed {\n    async fn read(self) -> Int { return self.value; }\n    async fn make(value: Int) -> Boxed { return Boxed { value: value }; }\n}\nasync fn work(x: Int) -> Int {\n    return x;\n}\nasync fn main() {\n    let t: Task<Int> = spawn work(1);\n    let v = await t;\n    await wait_until(v > 0);\n    let b = await Boxed::make(v);\n    let r = await b.read();\n    t.cancel();\n}\n";
        let opened = server.handle(&open(uri, source, 1));
        assert_eq!(opened[0]["params"]["diagnostics"], json!([]));
        let position_at = |offset: usize| {
            let before = &source[..offset];
            json!({
                "line": before.matches('\n').count(),
                "character": before.rsplit('\n').next().unwrap().len(),
            })
        };
        let mut hover_at = |id: u32, offset: usize| {
            let out = server.handle(&json!({
                "jsonrpc": "2.0",
                "id": id,
                "method": "textDocument/hover",
                "params": {
                    "textDocument": {"uri": uri},
                    "position": position_at(offset),
                },
            }));
            out[0]["result"]["contents"]["value"]
                .as_str()
                .unwrap_or_else(|| panic!("missing hover: {out:?}"))
                .to_owned()
        };
        let work_hover = hover_at(60, source.find("work(1)").unwrap());
        assert!(
            work_hover.contains("async fn work(x: Int) -> Int"),
            "{work_hover}"
        );
        let task_hover = hover_at(61, source.find("Task<Int>").unwrap());
        assert!(task_hover.contains("builtin type Task"), "{task_hover}");
        let wait_hover = hover_at(62, source.find("wait_until(v").unwrap());
        assert!(
            wait_hover.contains("builtin wait_until(condition)"),
            "{wait_hover}"
        );
        let read_hover = hover_at(63, source.find("b.read()").unwrap() + 2);
        assert!(
            read_hover.contains("async fn Boxed::read(self) -> Int"),
            "{read_hover}"
        );

        let completion = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 64,
            "method": "textDocument/completion",
            "params": {
                "textDocument": {"uri": uri},
                "position": position_at(source.find("let v").unwrap()),
            },
        }));
        let labels = completion[0]["result"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|item| item["label"].as_str())
            .collect::<Vec<_>>();
        for expected in ["async", "spawn", "Task", "wait_until"] {
            assert!(labels.contains(&expected), "missing {expected}: {labels:?}");
        }

        let mut signature_at = |id: u32, offset: usize| {
            let out = server.handle(&json!({
                "jsonrpc": "2.0",
                "id": id,
                "method": "textDocument/signatureHelp",
                "params": {
                    "textDocument": {"uri": uri},
                    "position": position_at(offset),
                },
            }));
            out[0]["result"]["signatures"][0]["label"]
                .as_str()
                .unwrap_or_else(|| panic!("missing signature help: {out:?}"))
                .to_owned()
        };
        assert_eq!(
            signature_at(
                65,
                source.find("wait_until(v").unwrap() + "wait_until(".len()
            ),
            "wait_until(condition)"
        );
        assert_eq!(
            signature_at(
                66,
                source.find("spawn work(").unwrap() + "spawn work(".len()
            ),
            "async fn work(x: Int) -> Int"
        );
        assert_eq!(
            signature_at(67, source.find("b.read(").unwrap() + "b.read(".len()),
            "async fn Boxed::read(self) -> Int"
        );

        let tokens = server.handle(&json!({
            "jsonrpc": "2.0",
            "id": 68,
            "method": "textDocument/semanticTokens/full",
            "params": {"textDocument": {"uri": uri}},
        }));
        let data = tokens[0]["result"]["data"]
            .as_array()
            .unwrap_or_else(|| panic!("missing semantic tokens: {:?}", tokens[0]));
        assert!(!data.is_empty());

        let work_offset = source.find("work(1)").unwrap();
        for new_name in ["async", "spawn", "Task", "wait_until"] {
            let invalid = server.handle(&json!({
                "jsonrpc": "2.0",
                "id": 69,
                "method": "textDocument/rename",
                "params": {
                    "textDocument": {"uri": uri},
                    "position": position_at(work_offset),
                    "newName": new_name,
                },
            }));
            assert_eq!(invalid[0]["result"], Value::Null, "{new_name}");
        }
    }

    #[test]
    fn unknown_requests_are_errors_and_exit_requires_shutdown() {
        let mut server = Server::new();
        let out = server.handle(&json!({"jsonrpc": "2.0", "id": 1, "method": "initialize"}));
        assert_eq!(
            out[0]["result"]["capabilities"]["documentSymbolProvider"],
            true
        );
        assert_eq!(out[0]["result"]["capabilities"]["hoverProvider"], true);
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
