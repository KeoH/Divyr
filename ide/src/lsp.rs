//! Pure-Rust Language Server Protocol (LSP) client over stdio (`Content-Length` JSON-RPC 2.0).
//!
//! Automatically detects the best available Python language server (`basedpyright-langserver`,
//! `pyright-langserver`, `pylsp`, `jedi-language-server`, or `ruff server`) and provides live
//! diagnostics, completions, hover documentation, and go-to-definition without blocking the UI.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

use serde_json::{json, Value};

use crate::editors::code::{CompletionItem, LintDiagnostic};

#[derive(Debug, Clone)]
pub enum LspEvent {
    Ready {
        server_name: String,
    },
    Status(String),
    Diagnostics {
        path: PathBuf,
        diagnostics: Vec<LintDiagnostic>,
    },
    Completions {
        path: PathBuf,
        items: Vec<CompletionItem>,
    },
    Hover {
        path: PathBuf,
        contents: String,
    },
    Definition {
        path: PathBuf,
        line: usize,
        col: usize,
    },
}

#[derive(Debug, Clone)]
enum PendingRequest {
    Initialize,
    Completion { path: PathBuf },
    Hover { path: PathBuf },
    Definition,
}

#[derive(Debug, Clone)]
struct LspServerSpec {
    name: &'static str,
    program: PathBuf,
    args: Vec<String>,
}

pub struct LspClient {
    child: Option<Child>,
    tx_raw: Option<Sender<String>>,
    rx_events: Option<Receiver<LspEvent>>,
    pending: Arc<Mutex<HashMap<u64, PendingRequest>>>,
    next_id: u64,
    pub server_name: Option<String>,
    pub ready: bool,
    open_docs: HashMap<PathBuf, i32>,
    project_dir: Option<PathBuf>,
    engine_dir: Option<PathBuf>,
}

impl Default for LspClient {
    fn default() -> Self {
        Self::new()
    }
}

impl LspClient {
    pub fn new() -> Self {
        Self {
            child: None,
            tx_raw: None,
            rx_events: None,
            pending: Arc::new(Mutex::new(HashMap::new())),
            next_id: 1,
            server_name: None,
            ready: false,
            open_docs: HashMap::new(),
            project_dir: None,
            engine_dir: None,
        }
    }

    pub fn is_running(&self) -> bool {
        self.tx_raw.is_some()
    }

    /// Starts the best available Python LSP server for `project_dir`.
    pub fn start(&mut self, project_dir: &Path, engine_dir: Option<&Path>) {
        self.stop();
        self.project_dir = Some(project_dir.to_path_buf());
        self.engine_dir = engine_dir.map(Path::to_path_buf);

        let Some(spec) = detect_python_lsp(project_dir, engine_dir) else {
            return;
        };

        let mut cmd = Command::new(&spec.program);
        cmd.args(&spec.args)
            .current_dir(project_dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(_) => return,
        };

        let Some(mut stdin) = child.stdin.take() else {
            let _ = child.kill();
            return;
        };
        let Some(stdout) = child.stdout.take() else {
            let _ = child.kill();
            return;
        };

        let (tx_raw, rx_raw) = mpsc::channel::<String>();
        let (tx_ev, rx_ev) = mpsc::channel::<LspEvent>();

        // Writer thread: frames outgoing JSON-RPC payloads with `Content-Length`
        thread::spawn(move || {
            while let Ok(payload) = rx_raw.recv() {
                let framed = encode_lsp_message(&payload);
                if stdin.write_all(framed.as_bytes()).is_err() {
                    break;
                }
                let _ = stdin.flush();
            }
        });

        let pending_reader = Arc::clone(&self.pending);
        let tx_raw_reply = tx_raw.clone();
        let server_name_owned = spec.name.to_string();
        let engine_dir_owned = engine_dir.map(Path::to_path_buf);

        // Reader thread: reads `Content-Length` framed JSON-RPC messages from server stdout
        thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            while let Some(body) = read_lsp_message(&mut reader) {
                let Ok(msg) = serde_json::from_str::<Value>(&body) else {
                    continue;
                };

                // 1. Server -> Client request (has both `id` and `method`)
                if msg.get("id").is_some() && msg.get("method").is_some() {
                    let id = msg.get("id").cloned().unwrap_or(Value::Null);
                    let method = msg.get("method").and_then(|m| m.as_str()).unwrap_or("");
                    let result = if method == "workspace/configuration" {
                        let count = msg
                            .pointer("/params/items")
                            .and_then(|v| v.as_array())
                            .map(|a| a.len())
                            .unwrap_or(1);
                        Value::Array(vec![json!({}); count])
                    } else {
                        Value::Null
                    };
                    let reply = json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": result,
                    });
                    let _ = tx_raw_reply.send(reply.to_string());
                    continue;
                }

                // 2. Response to one of our requests (`id` without `method`)
                if let Some(id) = msg.get("id").and_then(|v| v.as_u64()) {
                    let req = pending_reader.lock().ok().and_then(|mut map| map.remove(&id));
                    let Some(req) = req else {
                        continue;
                    };
                    let Some(result) = msg.get("result") else {
                        continue;
                    };

                    match req {
                        PendingRequest::Initialize => {
                            let initialized = json!({
                                "jsonrpc": "2.0",
                                "method": "initialized",
                                "params": {}
                            });
                            let _ = tx_raw_reply.send(initialized.to_string());

                            // Inform Pyright/Basedpyright where the Divyr engine package lives
                            if let Some(eng) = &engine_dir_owned {
                                let cfg = json!({
                                    "jsonrpc": "2.0",
                                    "method": "workspace/didChangeConfiguration",
                                    "params": {
                                        "settings": {
                                            "python": {
                                                "analysis": {
                                                    "extraPaths": [eng.to_string_lossy()],
                                                    "autoSearchPaths": true,
                                                    "useLibraryCodeForTypes": true
                                                }
                                            }
                                        }
                                    }
                                });
                                let _ = tx_raw_reply.send(cfg.to_string());
                            }

                            let _ = tx_ev.send(LspEvent::Ready {
                                server_name: server_name_owned.clone(),
                            });
                        }
                        PendingRequest::Completion { path } => {
                            let items = parse_completion_result(result);
                            if !items.is_empty() {
                                let _ = tx_ev.send(LspEvent::Completions { path, items });
                            }
                        }
                        PendingRequest::Hover { path } => {
                            if let Some(contents) = parse_hover_result(result) {
                                let _ = tx_ev.send(LspEvent::Hover { path, contents });
                            }
                        }
                        PendingRequest::Definition => {
                            if let Some((path, line, col)) = parse_definition_result(result) {
                                let _ = tx_ev.send(LspEvent::Definition { path, line, col });
                            }
                        }
                    }
                    continue;
                }

                // 3. Server notification (`method` without `id`)
                if let Some(method) = msg.get("method").and_then(|m| m.as_str()) {
                    if method == "textDocument/publishDiagnostics" {
                        if let Some(params) = msg.get("params") {
                            if let Some((path, diagnostics)) = parse_publish_diagnostics(params) {
                                let _ = tx_ev.send(LspEvent::Diagnostics { path, diagnostics });
                            }
                        }
                    }
                }
            }
            let _ = tx_ev.send(LspEvent::Status("LSP server exited".to_string()));
        });

        self.child = Some(child);
        self.tx_raw = Some(tx_raw);
        self.rx_events = Some(rx_ev);
        self.server_name = Some(spec.name.to_string());
        self.ready = false;
        self.open_docs.clear();

        // Send LSP `initialize` request
        let root_uri = path_to_file_uri(project_dir);
        let init_params = json!({
            "processId": std::process::id(),
            "clientInfo": {
                "name": "Divyr Studio",
                "version": env!("CARGO_PKG_VERSION")
            },
            "rootUri": root_uri,
            "workspaceFolders": [{
                "uri": root_uri,
                "name": project_dir.file_name().and_then(|n| n.to_str()).unwrap_or("workspace")
            }],
            "capabilities": {
                "textDocument": {
                    "synchronization": {
                        "didSave": true
                    },
                    "completion": {
                        "completionItem": {
                            "snippetSupport": false,
                            "documentationFormat": ["plaintext", "markdown"]
                        }
                    },
                    "hover": {
                        "contentFormat": ["plaintext", "markdown"]
                    },
                    "definition": {
                        "linkSupport": true
                    },
                    "publishDiagnostics": {
                        "relatedInformation": false
                    }
                },
                "workspace": {
                    "configuration": true
                }
            }
        });
        self.send_request("initialize", init_params, PendingRequest::Initialize);
    }

    pub fn stop(&mut self) {
        if self.tx_raw.is_some() {
            let shutdown = json!({
                "jsonrpc": "2.0",
                "id": self.next_id,
                "method": "shutdown",
                "params": Value::Null
            });
            self.next_id += 1;
            self.send_raw(shutdown.to_string());
            let exit = json!({
                "jsonrpc": "2.0",
                "method": "exit",
                "params": Value::Null
            });
            self.send_raw(exit.to_string());
        }
        self.tx_raw = None;
        self.rx_events = None;
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Ok(mut p) = self.pending.lock() {
            p.clear();
        }
        self.open_docs.clear();
        self.ready = false;
        self.server_name = None;
    }

    pub fn poll(&mut self) -> Vec<LspEvent> {
        let mut out = Vec::new();
        if let Some(rx) = &self.rx_events {
            while let Ok(ev) = rx.try_recv() {
                if let LspEvent::Ready { .. } = &ev {
                    self.ready = true;
                }
                out.push(ev);
            }
        }
        out
    }

    pub fn did_open(&mut self, path: &Path, text: &str) {
        if !self.is_running() || !is_python_path(path) {
            return;
        }
        let canon = canonical_or_owned(path);
        if self.open_docs.contains_key(&canon) {
            return;
        }
        self.open_docs.insert(canon.clone(), 1);
        let uri = path_to_file_uri(&canon);
        let msg = json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {
                "textDocument": {
                    "uri": uri,
                    "languageId": "python",
                    "version": 1,
                    "text": text
                }
            }
        });
        self.send_raw(msg.to_string());
    }

    pub fn did_change(&mut self, path: &Path, version: i32, text: &str) {
        if !self.is_running() || !is_python_path(path) {
            return;
        }
        let canon = canonical_or_owned(path);
        if !self.open_docs.contains_key(&canon) {
            self.did_open(&canon, text);
            return;
        }
        let next_ver = version.max(self.open_docs.get(&canon).copied().unwrap_or(1) + 1);
        self.open_docs.insert(canon.clone(), next_ver);
        let uri = path_to_file_uri(&canon);
        let msg = json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didChange",
            "params": {
                "textDocument": {
                    "uri": uri,
                    "version": next_ver
                },
                "contentChanges": [{
                    "text": text
                }]
            }
        });
        self.send_raw(msg.to_string());
    }

    pub fn did_save(&mut self, path: &Path, text: &str) {
        if !self.is_running() || !is_python_path(path) {
            return;
        }
        let canon = canonical_or_owned(path);
        if !self.open_docs.contains_key(&canon) {
            self.did_open(&canon, text);
        }
        let uri = path_to_file_uri(&canon);
        let msg = json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didSave",
            "params": {
                "textDocument": { "uri": uri },
                "text": text
            }
        });
        self.send_raw(msg.to_string());
    }

    pub fn did_close(&mut self, path: &Path) {
        if !self.is_running() || !is_python_path(path) {
            return;
        }
        let canon = canonical_or_owned(path);
        if self.open_docs.remove(&canon).is_none() {
            return;
        }
        let uri = path_to_file_uri(&canon);
        let msg = json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didClose",
            "params": {
                "textDocument": { "uri": uri }
            }
        });
        self.send_raw(msg.to_string());
    }

    pub fn request_completion(&mut self, path: &Path, line_0: u32, col_0: u32) {
        if !self.ready || !is_python_path(path) {
            return;
        }
        let canon = canonical_or_owned(path);
        let uri = path_to_file_uri(&canon);
        let params = json!({
            "textDocument": { "uri": uri },
            "position": { "line": line_0, "character": col_0 }
        });
        self.send_request(
            "textDocument/completion",
            params,
            PendingRequest::Completion { path: canon },
        );
    }

    pub fn request_hover(&mut self, path: &Path, line_0: u32, col_0: u32) {
        if !self.ready || !is_python_path(path) {
            return;
        }
        let canon = canonical_or_owned(path);
        let uri = path_to_file_uri(&canon);
        let params = json!({
            "textDocument": { "uri": uri },
            "position": { "line": line_0, "character": col_0 }
        });
        self.send_request(
            "textDocument/hover",
            params,
            PendingRequest::Hover { path: canon },
        );
    }

    pub fn request_definition(&mut self, path: &Path, line_0: u32, col_0: u32) {
        if !self.ready || !is_python_path(path) {
            return;
        }
        let canon = canonical_or_owned(path);
        let uri = path_to_file_uri(&canon);
        let params = json!({
            "textDocument": { "uri": uri },
            "position": { "line": line_0, "character": col_0 }
        });
        self.send_request("textDocument/definition", params, PendingRequest::Definition);
    }

    fn send_request(&mut self, method: &str, params: Value, pending: PendingRequest) {
        let id = self.next_id;
        self.next_id += 1;
        if let Ok(mut map) = self.pending.lock() {
            map.insert(id, pending);
        }
        let msg = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params
        });
        self.send_raw(msg.to_string());
    }

    fn send_raw(&self, payload: String) {
        if let Some(tx) = &self.tx_raw {
            let _ = tx.send(payload);
        }
    }
}

impl Drop for LspClient {
    fn drop(&mut self) {
        self.stop();
    }
}

// -----------------------------------------------------------------------------
// Server Discovery
// -----------------------------------------------------------------------------

fn detect_python_lsp(project_dir: &Path, engine_dir: Option<&Path>) -> Option<LspServerSpec> {
    let candidates: &[(&str, &str, &[&str])] = &[
        ("basedpyright", "basedpyright-langserver", &["--stdio"]),
        ("pyright", "pyright-langserver", &["--stdio"]),
        ("pylsp", "pylsp", &[]),
        ("jedi", "jedi-language-server", &[]),
        ("ruff", "ruff", &["server"]),
    ];

    let mut search_dirs: Vec<PathBuf> = Vec::new();
    search_dirs.push(project_dir.join(".venv").join("bin"));
    if let Some(eng) = engine_dir {
        search_dirs.push(eng.join(".venv").join("bin"));
    }
    if let Some(home) = std::env::var_os("HOME") {
        search_dirs.push(PathBuf::from(home).join(".local").join("bin"));
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        search_dirs.extend(std::env::split_paths(&path_var));
    }

    for &(name, bin, args) in candidates {
        for dir in &search_dirs {
            let full = dir.join(bin);
            if full.is_file() {
                return Some(LspServerSpec {
                    name,
                    program: full,
                    args: args.iter().map(|s| (*s).to_string()).collect(),
                });
            }
        }
    }
    None
}

fn is_python_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("py"))
        .unwrap_or(false)
}

fn canonical_or_owned(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

// -----------------------------------------------------------------------------
// LSP Framing & URI Helpers
// -----------------------------------------------------------------------------

pub fn encode_lsp_message(json_body: &str) -> String {
    format!("Content-Length: {}\r\n\r\n{}", json_body.len(), json_body)
}

pub fn read_lsp_message<R: BufRead>(reader: &mut R) -> Option<String> {
    let mut content_length: Option<usize> = None;
    let mut header_line = String::new();

    loop {
        header_line.clear();
        let n = reader.read_line(&mut header_line).ok()?;
        if n == 0 {
            return None; // EOF
        }
        let trimmed = header_line.trim();
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            if k.trim().eq_ignore_ascii_case("Content-Length") {
                content_length = v.trim().parse::<usize>().ok();
            }
        }
    }

    let len = content_length?;
    let mut buf = vec![0u8; len];
    reader.read_exact(&mut buf).ok()?;
    String::from_utf8(buf).ok()
}

pub fn path_to_file_uri(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let mut encoded = String::with_capacity(raw.len() + 8);
    encoded.push_str("file://");
    if !raw.starts_with('/') {
        encoded.push('/');
    }
    for byte in raw.as_bytes() {
        let ch = *byte as char;
        if ch.is_ascii_alphanumeric() || matches!(ch, '/' | '-' | '_' | '.' | '~' | ':') {
            encoded.push(ch);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

pub fn file_uri_to_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let bytes = rest.as_bytes();
    let mut decoded: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    decoded.push(val);
                    i += 3;
                    continue;
                }
            }
        }
        decoded.push(bytes[i]);
        i += 1;
    }
    let s = String::from_utf8(decoded).ok()?;
    Some(PathBuf::from(s))
}

// -----------------------------------------------------------------------------
// LSP Payload Parsers
// -----------------------------------------------------------------------------

pub fn parse_publish_diagnostics(params: &Value) -> Option<(PathBuf, Vec<LintDiagnostic>)> {
    let uri = params.get("uri")?.as_str()?;
    let path = file_uri_to_path(uri)?;
    let arr = params.get("diagnostics")?.as_array()?;
    let mut out = Vec::with_capacity(arr.len());
    for d in arr {
        let line = d
            .pointer("/range/start/line")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as usize
            + 1;
        let col = d
            .pointer("/range/start/character")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as usize
            + 1;
        let code = d
            .get("code")
            .and_then(|c| {
                c.as_str()
                    .map(|s| s.to_string())
                    .or_else(|| c.as_i64().map(|n| n.to_string()))
            })
            .or_else(|| {
                d.get("source")
                    .and_then(|s| s.as_str())
                    .map(|s| s.to_string())
            })
            .unwrap_or_else(|| "LSP".to_string());
        let message = d
            .get("message")
            .and_then(|m| m.as_str())
            .unwrap_or("")
            .to_string();
        if !message.is_empty() {
            out.push(LintDiagnostic {
                line,
                col,
                code,
                message,
            });
        }
    }
    Some((path, out))
}

pub fn parse_completion_result(result: &Value) -> Vec<CompletionItem> {
    let items_arr = if let Some(arr) = result.as_array() {
        arr
    } else if let Some(arr) = result.get("items").and_then(|v| v.as_array()) {
        arr
    } else {
        return Vec::new();
    };

    items_arr
        .iter()
        .take(24)
        .filter_map(|item| {
            let label = item.get("label")?.as_str()?.to_string();
            let kind_num = item.get("kind").and_then(|k| k.as_u64()).unwrap_or(0);
            let kind = match kind_num {
                2 | 3 | 4 => "fn",
                5 | 6 | 10 => "var",
                7 | 8 | 22 => "class",
                9 => "mod",
                14 => "kw",
                21 => "const",
                _ => "lsp",
            };
            let detail = item
                .get("detail")
                .and_then(|d| d.as_str())
                .unwrap_or("")
                .to_string();
            Some(CompletionItem {
                label,
                kind,
                detail,
            })
        })
        .collect()
}

pub fn parse_hover_result(result: &Value) -> Option<String> {
    let contents = result.get("contents")?;
    if let Some(s) = contents.as_str() {
        let trimmed = s.trim();
        return if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        };
    }
    if let Some(val) = contents.get("value").and_then(|v| v.as_str()) {
        let trimmed = val.trim();
        return if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        };
    }
    if let Some(arr) = contents.as_array() {
        let parts: Vec<String> = arr
            .iter()
            .filter_map(|el| {
                el.as_str()
                    .map(|s| s.to_string())
                    .or_else(|| el.get("value").and_then(|v| v.as_str()).map(|s| s.to_string()))
            })
            .filter(|s| !s.trim().is_empty())
            .collect();
        if !parts.is_empty() {
            return Some(parts.join("\n\n"));
        }
    }
    None
}

pub fn parse_definition_result(result: &Value) -> Option<(PathBuf, usize, usize)> {
    let loc = if let Some(arr) = result.as_array() {
        arr.first()?
    } else {
        result
    };

    // Standard `Location` (`uri` + `range`) or `LocationLink` (`targetUri` + `targetSelectionRange`)
    let uri = loc
        .get("uri")
        .or_else(|| loc.get("targetUri"))
        .and_then(|v| v.as_str())?;
    let range = loc
        .get("range")
        .or_else(|| loc.get("targetSelectionRange"))
        .or_else(|| loc.get("targetRange"))?;
    let line = range.pointer("/start/line").and_then(|v| v.as_u64()).unwrap_or(0) as usize + 1;
    let col = range
        .pointer("/start/character")
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as usize
        + 1;
    let path = file_uri_to_path(uri)?;
    Some((path, line, col))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn test_lsp_framing_roundtrip_utf8() {
        let body1 = r#"{"jsonrpc":"2.0","id":1,"result":{"msg":"hola niño"}}"#;
        let body2 = r#"{"jsonrpc":"2.0","method":"initialized","params":{}}"#;
        let wire = format!("{}{}", encode_lsp_message(body1), encode_lsp_message(body2));
        let mut cursor = Cursor::new(wire.as_bytes());

        assert_eq!(read_lsp_message(&mut cursor).as_deref(), Some(body1));
        assert_eq!(read_lsp_message(&mut cursor).as_deref(), Some(body2));
        assert_eq!(read_lsp_message(&mut cursor), None);
    }

    #[test]
    fn test_file_uri_roundtrip_with_spaces() {
        let p = PathBuf::from("/home/dev/my game/main.py");
        let uri = path_to_file_uri(&p);
        assert_eq!(uri, "file:///home/dev/my%20game/main.py");
        assert_eq!(file_uri_to_path(&uri), Some(p));
    }

    #[test]
    fn test_parse_diagnostics_completions_hover_and_definition() {
        let diag_params = json!({
            "uri": "file:///tmp/demo.py",
            "diagnostics": [{
                "range": { "start": { "line": 4, "character": 8 }, "end": { "line": 4, "character": 12 } },
                "code": "F821",
                "message": "Undefined name `ship`"
            }]
        });
        let (path, diags) = parse_publish_diagnostics(&diag_params).unwrap();
        assert_eq!(path, PathBuf::from("/tmp/demo.py"));
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].line, 5);
        assert_eq!(diags[0].col, 9);
        assert_eq!(diags[0].code, "F821");

        let comp_res = json!({
            "isIncomplete": false,
            "items": [
                { "label": "load_fpg", "kind": 3, "detail": "(path: str) -> int" },
                { "label": "Process", "kind": 7, "detail": "class" }
            ]
        });
        let items = parse_completion_result(&comp_res);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].kind, "fn");
        assert_eq!(items[1].kind, "class");

        let hover_res = json!({
            "contents": { "kind": "markdown", "value": "```python\ndef frame(percent: float = 100.0)\n```" }
        });
        assert!(parse_hover_result(&hover_res).unwrap().contains("def frame"));

        let def_res = json!([{
            "targetUri": "file:///tmp/player.py",
            "targetSelectionRange": { "start": { "line": 11, "character": 4 }, "end": { "line": 11, "character": 10 } }
        }]);
        let (dpath, dline, dcol) = parse_definition_result(&def_res).unwrap();
        assert_eq!(dpath, PathBuf::from("/tmp/player.py"));
        assert_eq!(dline, 12);
        assert_eq!(dcol, 5);
    }
}
