use anyhow::Context;
use serde::Deserialize;
use serde_json::json;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

#[derive(Debug, Clone)]
pub struct LspServerConfig {
    pub name: &'static str,
    pub command: &'static str,
    pub args: &'static [&'static str],
    pub extensions: &'static [&'static str],
    pub install_cmd_unix: &'static [&'static str],
    pub install_cmd_windows: &'static [&'static str],
}

#[derive(Default, Debug)]
pub struct LspManager {
    pub configs: Vec<LspServerConfig>,
}

impl LspManager {
    pub fn new() -> Self {
        Self {
            configs: default_configs(),
        }
    }

    pub fn find_config_for_ext(&self, ext: Option<&str>) -> Option<usize> {
        let ext = ext?;
        self.configs
            .iter()
            .position(|cfg| cfg.extensions.iter().any(|e| *e == ext))
    }

    pub fn is_installed(&self, idx: usize) -> bool {
        if let Some(cfg) = self.configs.get(idx) {
            check_command(cfg.command)
        } else {
            false
        }
    }

    pub fn install_commands(&self, idx: usize) -> Option<&'static [&'static str]> {
        let cfg = self.configs.get(idx)?;
        Some(if cfg!(windows) {
            cfg.install_cmd_windows
        } else {
            cfg.install_cmd_unix
        })
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Diagnostic {
    pub message: String,
    pub range: Range,
    pub severity: Option<u32>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Position {
    pub line: u32,
    pub character: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Range {
    pub start: Position,
    pub end: Position,
}

#[derive(Debug)]
pub enum LspEvent {
    Diagnostics { uri: String, diagnostics: Vec<Diagnostic> },
    Log(String),
}

pub struct LspSession {
    sender: Sender<String>,
    receiver: Receiver<serde_json::Value>,
    child: Option<Child>,
    id_counter: u64,
    pub server_name: String,
    pub root_uri: String,
}

impl LspSession {
    pub fn start(cfg: &LspServerConfig, root_uri: String) -> anyhow::Result<Self> {
        let mut child = Command::new(cfg.command)
            .args(cfg.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .with_context(|| format!("Failed to launch LSP server: {}", cfg.command))?;

        let stdin = child.stdin.take().context("Missing stdin for LSP server")?;
        let stdout = child.stdout.take().context("Missing stdout for LSP server")?;

        let (tx_out, rx_out) = mpsc::channel::<String>();
        let (tx_in, rx_in) = mpsc::channel::<serde_json::Value>();

        spawn_writer(stdin, rx_out);
        spawn_reader(stdout, tx_in);

        let mut session = Self {
            sender: tx_out,
            receiver: rx_in,
            child: Some(child),
            id_counter: 1,
            server_name: cfg.name.to_string(),
            root_uri,
        };

        session.initialize()?;
        Ok(session)
    }

    fn next_id(&mut self) -> u64 {
        let id = self.id_counter;
        self.id_counter += 1;
        id
    }

    fn send_raw(&self, body: &str) -> anyhow::Result<()> {
        self.sender
            .send(body.to_string())
            .map_err(|e| anyhow::anyhow!("LSP send failed: {}", e))
    }

    fn request(&mut self, method: &str, params: serde_json::Value) -> anyhow::Result<u64> {
        let id = self.next_id();
        let msg = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params
        });
        let body = serde_json::to_string(&msg)?;
        self.send_raw(&body)?;
        Ok(id)
    }

    fn notification(&self, method: &str, params: serde_json::Value) -> anyhow::Result<()> {
        let msg = json!({
            "jsonrpc": "2.0",
            "method": method,
            "params": params
        });
        let body = serde_json::to_string(&msg)?;
        self.send_raw(&body)
    }

    fn wait_for_id(&self, id: u64, timeout_ms: u64) -> anyhow::Result<Option<serde_json::Value>> {
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(timeout_ms);
        while std::time::Instant::now() < deadline {
            if let Ok(v) = self.receiver.try_recv() {
                if v.get("id").and_then(|i| i.as_u64()) == Some(id) {
                    return Ok(Some(v));
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        Ok(None)
    }

    pub fn poll_events(&self) -> Vec<LspEvent> {
        let mut events = Vec::new();
        while let Ok(v) = self.receiver.try_recv() {
            if let Some(method) = v.get("method").and_then(|m| m.as_str()) {
                match method {
                    "textDocument/publishDiagnostics" => {
                        if let Some(params) = v.get("params") {
                            if let (Some(uri), Some(diags)) = (
                                params.get("uri").and_then(|u| u.as_str()),
                                params.get("diagnostics"),
                            ) {
                                if let Ok(diagnostics) =
                                    serde_json::from_value::<Vec<Diagnostic>>(diags.clone())
                                {
                                    events.push(LspEvent::Diagnostics {
                                        uri: uri.to_string(),
                                        diagnostics,
                                    });
                                }
                            }
                        }
                    }
                    "window/logMessage" => {
                        if let Some(params) = v.get("params") {
                            if let Some(msg) = params.get("message").and_then(|m| m.as_str()) {
                                events.push(LspEvent::Log(msg.to_string()));
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        events
    }

    fn initialize(&mut self) -> anyhow::Result<()> {
        let params = json!({
            "processId": std::process::id(),
            "rootUri": self.root_uri,
            "capabilities": {
                "textDocument": {
                    "synchronization": { "didSave": true }
                }
            },
            "trace": "off"
        });
        let id = self.request("initialize", params)?;
        let _ = self.wait_for_id(id, 3000)?;
        let _ = self.notification("initialized", json!({}))?;
        Ok(())
    }

    pub fn did_open(&mut self, uri: &str, language_id: &str, version: i32, text: &str) {
        let _ = self.notification(
            "textDocument/didOpen",
            json!({
                "textDocument": {
                    "uri": uri,
                    "languageId": language_id,
                    "version": version,
                    "text": text,
                }
            }),
        );
    }

    pub fn did_change(&mut self, uri: &str, version: i32, text: &str) {
        let _ = self.notification(
            "textDocument/didChange",
            json!({
                "textDocument": { "uri": uri, "version": version },
                "contentChanges": [ { "text": text } ]
            }),
        );
    }

    pub fn did_save(&mut self, uri: &str, text: &str) {
        let _ = self.notification(
            "textDocument/didSave",
            json!({
                "textDocument": { "uri": uri },
                "text": text
            }),
        );
    }

    pub fn shutdown(mut self) {
        let _ = self.request("shutdown", json!({}));
        let _ = self.notification("exit", json!({}));
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn spawn_writer(mut stdin: ChildStdin, rx: Receiver<String>) {
    thread::spawn(move || {
        while let Ok(body) = rx.recv() {
            let header = format!("Content-Length: {}\r\n\r\n", body.len());
            if stdin.write_all(header.as_bytes()).is_err() {
                break;
            }
            if stdin.write_all(body.as_bytes()).is_err() {
                break;
            }
            let _ = stdin.flush();
        }
    });
}

fn spawn_reader(stdout: impl std::io::Read + Send + 'static, tx: Sender<serde_json::Value>) {
    thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        loop {
            let mut header = String::new();
            if reader.read_line(&mut header).ok().filter(|&n| n > 0).is_none() {
                break;
            }
            if !header.to_lowercase().starts_with("content-length") {
                continue;
            }
            let len_opt = header
                .split(':')
                .nth(1)
                .and_then(|v| v.trim().parse::<usize>().ok());
            let _ = reader.read_line(&mut String::new());
            let len = match len_opt {
                Some(l) => l,
                None => continue,
            };
            let mut buf = vec![0u8; len];
            if reader.read_exact(&mut buf).is_err() {
                break;
            }
            if let Ok(value) = serde_json::from_slice::<serde_json::Value>(&buf) {
                let _ = tx.send(value);
            }
        }
    });
}

fn check_command(cmd: &str) -> bool {
    // For rust-analyzer, we need to actually try to run it since the rustup proxy
    // exists even when the component isn't installed
    if cmd == "rust-analyzer" {
        Command::new("rust-analyzer")
            .arg("--version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    } else if cfg!(windows) {
        Command::new("where")
            .arg(cmd)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    } else {
        Command::new("sh")
            .args(["-c", &format!("command -v {} >/dev/null 2>&1", cmd)])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }
}

fn default_configs() -> Vec<LspServerConfig> {
    vec![
        LspServerConfig {
            name: "pyright",
            command: "pyright-langserver",
            args: &["--stdio"],
            extensions: &["py"],
            install_cmd_unix: &["npm install -g pyright"],
            install_cmd_windows: &["npm install -g pyright"],
        },
        LspServerConfig {
            name: "rust-analyzer",
            command: "rust-analyzer",
            args: &[],
            extensions: &["rs"],
            install_cmd_unix: &["rustup component add rust-analyzer"],
            install_cmd_windows: &["rustup component add rust-analyzer"],
        },
        LspServerConfig {
            name: "typescript-language-server",
            command: "typescript-language-server",
            args: &["--stdio"],
            extensions: &["ts", "tsx", "js", "jsx"],
            install_cmd_unix: &["npm install -g typescript-language-server typescript"],
            install_cmd_windows: &["npm install -g typescript-language-server typescript"],
        },
    ]
}
