//! The real binary over stdio: stdout must carry nothing but JSON-RPC.

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

use serde_json::{Value, json};

fn server() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_mcp-server"));
    command.env_remove("PAPERZ_DATA_DIR");
    command
}

#[test]
fn answers_over_stdio_and_logs_only_to_stderr() {
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let mut child = server()
        .arg("--data-dir")
        .arg(dir.path().join("library"))
        .env("RUST_LOG", "debug")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap_or_else(|e| panic!("spawn: {e}"));
    let mut stdin = child.stdin.take().unwrap_or_else(|| panic!("stdin"));
    let stdout = child.stdout.take().unwrap_or_else(|| panic!("stdout"));
    let mut lines = BufReader::new(stdout).lines();
    let mut send = |message: Value| {
        writeln!(stdin, "{message}").unwrap_or_else(|e| panic!("write: {e}"));
    };
    let mut receive = || -> Value {
        let line = lines
            .next()
            .unwrap_or_else(|| panic!("server closed stdout"))
            .unwrap_or_else(|e| panic!("read: {e}"));
        serde_json::from_str(&line).unwrap_or_else(|e| panic!("not JSON-RPC: {line:?}: {e}"))
    };

    send(
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": {"name": "test", "version": "1"}
        }}),
    );
    let initialized = receive();
    assert_eq!(initialized["result"]["serverInfo"]["name"], "paperz");
    assert!(
        initialized["result"]["instructions"]
            .to_string()
            .contains("untrusted")
    );
    send(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
    send(
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {
            "name": "list_papers", "arguments": {}
        }}),
    );
    let papers = receive();
    assert_eq!(papers["id"], 2);
    assert_eq!(papers["result"]["structuredContent"], json!({"papers": []}));

    // Closing stdin ends the server.
    drop(stdin);
    let status = child.wait().unwrap_or_else(|e| panic!("wait: {e}"));
    assert!(status.success(), "{status}");
}

#[test]
fn refuses_to_start_without_a_library_directory() {
    for args in [&[][..], &["--data-dir"], &["--wrong", "x"]] {
        let output = server()
            .args(args)
            .stdin(Stdio::null())
            .output()
            .unwrap_or_else(|e| panic!("run: {e}"));
        assert!(!output.status.success(), "{args:?}");
        assert!(output.stdout.is_empty());
        assert!(String::from_utf8_lossy(&output.stderr).contains("usage: mcp-server"));
    }
}
