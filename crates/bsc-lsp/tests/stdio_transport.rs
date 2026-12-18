//! End-to-end stdio transport smoke test against the built bsc-lsp binary.

#![allow(clippy::too_many_lines)]

use bsc_lsp::{read_message, write_message};
use serde_json::{Value, json};
use std::io::{BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

struct Session {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl Session {
    fn start() -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_bsc-lsp"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("bsc-lsp should start");
        let stdin = child.stdin.take().expect("piped stdin");
        let stdout = BufReader::new(child.stdout.take().expect("piped stdout"));
        Self {
            child,
            stdin,
            stdout,
        }
    }

    fn send(&mut self, message: &Value) {
        write_message(&mut self.stdin, message).expect("write framed request");
        self.stdin.flush().expect("flush request");
    }

    fn receive(&mut self) -> Value {
        read_message(&mut self.stdout)
            .expect("read framed response")
            .expect("server should respond before EOF")
    }

    fn finish(mut self) {
        self.send(&json!({
            "jsonrpc": "2.0",
            "id": 99,
            "method": "shutdown",
        }));
        let shutdown = self.receive();
        assert!(shutdown["result"].is_null());
        self.send(&json!({"jsonrpc": "2.0", "method": "exit"}));
        drop(self.stdin);
        let status = self.child.wait().expect("bsc-lsp should exit");
        assert_eq!(status.code(), Some(0));
    }
}

#[test]
fn stdio_binary_serves_live_queries_and_exits_cleanly() {
    let mut session = Session::start();
    let uri = "file:///stdio-smoke.bsl";
    session.send(&json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {"capabilities": {}},
    }));
    let initialize = session.receive();
    let capabilities = &initialize["result"]["capabilities"];
    assert_eq!(capabilities["hoverProvider"], true);
    assert!(
        capabilities["completionProvider"]["triggerCharacters"]
            .as_array()
            .is_some()
    );
    assert_eq!(capabilities["selectionRangeProvider"], true);
    assert_eq!(capabilities["semanticTokensProvider"]["full"], true);

    session.send(&json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}));
    let invalid = "namespace demo;\nuse std.exe;\nfn main() {\n    raw(\"/bad\");\n}\n";
    session.send(&json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didOpen",
        "params": {"textDocument": {
            "uri": uri,
            "languageId": "backslash",
            "version": 1,
            "text": invalid,
        }},
    }));
    let opened = session.receive();
    assert_eq!(opened["method"], "textDocument/publishDiagnostics");
    assert_eq!(opened["params"]["uri"], uri);
    assert_ne!(opened["params"]["diagnostics"].as_array().unwrap().len(), 0);

    let valid = "namespace demo;\nuse std.exe;\nfn helper(a: Int) -> Int { return a; }\nfn main() {\n    let x = helper(1);\n    tellraw(@a, \"ok\");\n}\n";
    session.send(&json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didChange",
        "params": {
            "textDocument": {"uri": uri, "version": 2},
            "contentChanges": [{"text": valid}],
        },
    }));
    let changed = session.receive();
    assert_eq!(changed["method"], "textDocument/publishDiagnostics");
    assert_eq!(changed["params"]["diagnostics"], json!([]));

    let helper_line = valid.lines().nth(4).unwrap();
    let helper_character = helper_line.find("helper").unwrap();
    session.send(&json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "textDocument/hover",
        "params": {
            "textDocument": {"uri": uri},
            "position": {"line": 4, "character": helper_character},
        },
    }));
    let hover = session.receive();
    assert!(
        hover["result"]["contents"]["value"]
            .as_str()
            .is_some_and(|value| value.contains("fn helper"))
    );

    session.send(&json!({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "textDocument/completion",
        "params": {
            "textDocument": {"uri": uri},
            "position": {"line": 4, "character": 4},
        },
    }));
    let completion = session.receive();
    let has_helper = completion["result"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|item| item["label"].as_str())
        .any(|label| label == "helper");
    assert!(has_helper);

    session.send(&json!({
        "jsonrpc": "2.0",
        "id": 4,
        "method": "workspace/symbol",
        "params": {"query": "helper"},
    }));
    let symbols = session.receive();
    assert_eq!(symbols["result"][0]["name"], "helper");
    assert_eq!(symbols["result"][0]["location"]["uri"], uri);

    session.send(&json!({
        "jsonrpc": "2.0",
        "id": 5,
        "method": "textDocument/selectionRange",
        "params": {
            "textDocument": {"uri": uri},
            "positions": [{"line": 4, "character": helper_character}],
        },
    }));
    let selection = session.receive();
    assert!(selection["result"][0]["parent"]["range"].is_object());

    session.finish();
}
