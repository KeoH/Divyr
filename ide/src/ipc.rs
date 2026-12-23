use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const DEFAULT_DEBUG_HOST: &str = "127.0.0.1";
pub const DEFAULT_DEBUG_PORT: u16 = 19890;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct JsonRpcRequest {
    pub jsonrpc: String,
    pub id: u64,
    pub method: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
}

impl JsonRpcRequest {
    pub fn new(id: u64, method: &str, params: Option<Value>) -> Self {
        Self {
            jsonrpc: "2.0".to_string(),
            id,
            method: method.to_string(),
            params,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct JsonRpcError {
    pub code: i64,
    pub message: String,
    #[serde(default)]
    pub data: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct JsonRpcResponse {
    pub jsonrpc: String,
    pub id: Option<Value>,
    #[serde(default)]
    pub result: Option<Value>,
    #[serde(default)]
    pub error: Option<JsonRpcError>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PingResult {
    pub pong: bool,
    pub engine_version: String,
    pub protocol_version: String,
    pub pid: u64,
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub backend: Option<String>,
}

fn default_space_2d() -> String {
    "2d".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProcessSummary {
    pub id: u64,
    #[serde(rename = "type")]
    pub proc_type: String,
    pub state: String,
    pub father_id: Option<u64>,
    pub son_id: Option<u64>,
    pub bigbro_id: Option<u64>,
    pub smallbro_id: Option<u64>,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub graph: i64,
    pub fpg: i64,
    pub size: f64,
    pub angle: f64,
    pub alpha: u8,
    pub flags: u8,
    pub priority: i64,
    #[serde(default = "default_space_2d")]
    pub space: String,
    #[serde(default)]
    pub rot: Option<[f64; 3]>,
    #[serde(default)]
    pub scale3d: Option<[f64; 3]>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub billboard: Option<String>,
    #[serde(default = "default_true")]
    pub visible: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProcessDetail {
    #[serde(flatten)]
    pub summary: ProcessSummary,
    #[serde(default)]
    pub frame_percent: f64,
    #[serde(default)]
    pub children_ids: Vec<u64>,
    #[serde(default)]
    pub locals: HashMap<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProcessTreeResult {
    pub frame_number: u64,
    pub paused: bool,
    pub processes: Vec<ProcessSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TelemetryResult {
    pub fps: f64,
    pub frame_time_ms: f64,
    pub logic_ms: f64,
    pub render_ms: f64,
    #[serde(default)]
    pub ui_ms: f64,
    #[serde(default)]
    pub ui_node_count: u64,
    pub process_count: u64,
    pub paused: bool,
    pub frame_number: u64,
    #[serde(default)]
    pub draw_calls: u64,
    #[serde(default)]
    pub triangles: u64,
    #[serde(default)]
    pub physics_ms: f64,
}

fn default_true() -> bool {
    true
}

fn default_coordinate_space() -> String {
    "logical".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct UiNodeSummary {
    pub node_id: String,
    pub tag: String,
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub classes: Vec<String>,
    #[serde(default)]
    pub rect: [f64; 4],
    #[serde(default = "default_true")]
    pub visible: bool,
    #[serde(default)]
    pub interactive: bool,
    #[serde(default)]
    pub pseudo_states: Vec<String>,
    #[serde(default)]
    pub children: Vec<UiNodeSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct UiDocumentSummary {
    pub doc_id: String,
    pub path: String,
    #[serde(default)]
    pub z: i64,
    #[serde(default = "default_true")]
    pub visible: bool,
    #[serde(default = "default_coordinate_space")]
    pub coordinate_space: String,
    #[serde(default)]
    pub owner_pid: Option<u64>,
    #[serde(default)]
    pub root: Option<UiNodeSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct UiTreeResult {
    #[serde(default)]
    pub frame_number: u64,
    #[serde(default)]
    pub documents: Vec<UiDocumentSummary>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct UiBoxModel {
    #[serde(default)]
    pub content: [f64; 4],
    #[serde(default)]
    pub padding: [f64; 4],
    #[serde(default)]
    pub border: [f64; 4],
    #[serde(default)]
    pub margin: [f64; 4],
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct UiNodeDetail {
    pub doc_id: String,
    pub node_id: String,
    pub tag: String,
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub classes: Vec<String>,
    #[serde(default)]
    pub rect: [f64; 4],
    #[serde(default = "default_true")]
    pub visible: bool,
    #[serde(default)]
    pub interactive: bool,
    #[serde(default)]
    pub pseudo_states: Vec<String>,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub value: Option<Value>,
    #[serde(default)]
    pub scroll_offset: Option<[f64; 2]>,
    #[serde(default)]
    pub attrs: HashMap<String, String>,
    #[serde(default)]
    pub inline_style: HashMap<String, String>,
    #[serde(default)]
    pub computed_style: HashMap<String, String>,
    #[serde(default)]
    pub box_model: UiBoxModel,
    #[serde(default)]
    pub bindings: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct UiReloadError {
    pub file: String,
    #[serde(default)]
    pub line: Option<u64>,
    #[serde(default)]
    pub col: Option<u64>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ReloadUiResult {
    pub ok: bool,
    #[serde(default)]
    pub reloaded: Vec<String>,
    #[serde(default)]
    pub errors: Vec<UiReloadError>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SetUiInlineStyleResult {
    pub ok: bool,
    #[serde(default)]
    pub rect: [f64; 4],
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SendSignalResult {
    pub ok: bool,
    pub affected_ids: Vec<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Camera3DState {
    pub position: [f64; 3],
    pub target: [f64; 3],
    pub up: [f64; 3],
    pub fov: f64,
    pub projection: String,
    #[serde(default)]
    pub near: Option<f64>,
    #[serde(default)]
    pub far: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Light3DState {
    #[serde(default)]
    pub name: Option<String>,
    pub kind: String,
    pub position: [f64; 3],
    #[serde(default)]
    pub direction: Option<[f64; 3]>,
    pub color: [u8; 3],
    pub intensity: f64,
    pub enabled: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct DebugDraw3DState {
    #[serde(default)]
    pub wireframe: bool,
    #[serde(default)]
    pub colliders: bool,
    #[serde(default)]
    pub grid: bool,
    #[serde(default)]
    pub axes: bool,
    #[serde(default)]
    pub raycasts: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Scene3DResult {
    #[serde(default)]
    pub active_camera: Option<Camera3DState>,
    #[serde(default)]
    pub lights: Vec<Light3DState>,
    #[serde(default)]
    pub fog: Option<Value>,
    #[serde(default)]
    pub debug_draw: DebugDraw3DState,
    #[serde(default)]
    pub models_loaded: u64,
    #[serde(default)]
    pub shaders_loaded: u64,
    #[serde(default)]
    pub post_effects: Vec<String>,
    #[serde(default)]
    pub lights_2d_count: u64,
    #[serde(default)]
    pub physics_2d_bodies: u64,
    #[serde(default)]
    pub physics_3d_bodies: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct ProcessTransformUpdate {
    pub process_id: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub z: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rx: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ry: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rz: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale3d: Option<[f64; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub angle: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visible: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SetProcessTransformResult {
    pub ok: bool,
    pub process: ProcessSummary,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SetPostEffectsResult {
    pub ok: bool,
    #[serde(default)]
    pub post_effects: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SetDebugDraw3DResult {
    pub ok: bool,
    pub debug_draw: DebugDraw3DState,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ReloadShaderResult {
    pub ok: bool,
    #[serde(default)]
    pub reloaded: Vec<String>,
    #[serde(default)]
    pub errors: Vec<String>,
}

#[derive(Debug, Clone)]
pub enum IpcCommand {
    Connect { host: String, port: u16 },
    Disconnect,
    Pause,
    Resume,
    StepFrame(u32),
    GetProcessTree,
    GetProcessDetail(u64),
    SendSignal { process_id: u64, signal: String },
    GetTelemetry,
    GetUiTree { doc_id: Option<String> },
    GetUiNodeDetail { doc_id: String, node_id: String },
    ReloadUi { path: Option<String> },
    SetUiInlineStyle {
        doc_id: String,
        node_id: String,
        properties: HashMap<String, String>,
    },
    HighlightUiNode {
        doc_id: Option<String>,
        node_id: Option<String>,
    },
    GetScene3D,
    SetDebugDraw3D(DebugDraw3DState),
    ReloadShader { path: Option<String> },
    SetProcessTransform(ProcessTransformUpdate),
    SetPostEffects { effects: Vec<String> },
}

#[derive(Debug, Clone)]
pub enum IpcEvent {
    Connected(PingResult),
    Disconnected(String),
    ProcessTree(ProcessTreeResult),
    ProcessDetail(ProcessDetail),
    Telemetry(TelemetryResult),
    PausedState { paused: bool, frame_number: u64 },
    SignalAck { process_id: u64, signal: String, affected: Vec<u64> },
    UiTree(UiTreeResult),
    UiNodeDetail(UiNodeDetail),
    UiReloaded(ReloadUiResult),
    UiStyleUpdated { doc_id: String, node_id: String, rect: [f64; 4] },
    Scene3D(Scene3DResult),
    DebugDraw3DUpdated(DebugDraw3DState),
    ShaderReloaded(ReloadShaderResult),
    ProcessTransformUpdated(ProcessSummary),
    PostEffectsUpdated(Vec<String>),
    Error(String),
}

/// Non-blocking IPC client backed by a dedicated worker thread.
pub struct IpcClient {
    tx: Sender<IpcCommand>,
    rx: Receiver<IpcEvent>,
    pub connected: bool,
    pub engine_version: Option<String>,
    pub engine_mode: Option<String>,
    pub engine_backend: Option<String>,
}

impl IpcClient {
    pub fn new() -> Self {
        let (cmd_tx, cmd_rx) = mpsc::channel::<IpcCommand>();
        let (evt_tx, evt_rx) = mpsc::channel::<IpcEvent>();

        thread::spawn(move || {
            ipc_worker_loop(cmd_rx, evt_tx);
        });

        Self {
            tx: cmd_tx,
            rx: evt_rx,
            connected: false,
            engine_version: None,
            engine_mode: None,
            engine_backend: None,
        }
    }

    pub fn send(&self, cmd: IpcCommand) {
        let _ = self.tx.send(cmd);
    }

    pub fn connect(&self, port: u16) {
        self.send(IpcCommand::Connect {
            host: DEFAULT_DEBUG_HOST.to_string(),
            port,
        });
    }

    pub fn disconnect(&self) {
        self.send(IpcCommand::Disconnect);
    }

    pub fn poll_events(&mut self) -> Vec<IpcEvent> {
        let mut out = Vec::new();
        while let Ok(evt) = self.rx.try_recv() {
            match &evt {
                IpcEvent::Connected(ping) => {
                    self.connected = true;
                    self.engine_version = Some(ping.engine_version.clone());
                    self.engine_mode = ping.mode.clone();
                    self.engine_backend = ping.backend.clone();
                }
                IpcEvent::Disconnected(_) => {
                    self.connected = false;
                    self.engine_version = None;
                    self.engine_mode = None;
                    self.engine_backend = None;
                }
                _ => {}
            }
            out.push(evt);
        }
        out
    }
}

struct ActiveConn {
    writer: TcpStream,
    reader: BufReader<TcpStream>,
    next_id: u64,
}

impl ActiveConn {
    fn connect(host: &str, port: u16) -> Result<Self, String> {
        let addr = format!("{host}:{port}");
        let stream = TcpStream::connect_timeout(
            &addr.parse().map_err(|e| format!("Invalid address {addr}: {e}"))?,
            Duration::from_millis(600),
        )
        .map_err(|e| format!("Connect failed ({addr}): {e}"))?;

        let _ = stream.set_read_timeout(Some(Duration::from_millis(1200)));
        let _ = stream.set_write_timeout(Some(Duration::from_millis(1200)));
        let reader_stream = stream
            .try_clone()
            .map_err(|e| format!("Failed to clone socket: {e}"))?;

        Ok(Self {
            writer: stream,
            reader: BufReader::new(reader_stream),
            next_id: 1,
        })
    }

    fn call(&mut self, method: &str, params: Option<Value>) -> Result<Value, String> {
        let id = self.next_id;
        self.next_id += 1;
        let req = JsonRpcRequest::new(id, method, params);
        let mut line = serde_json::to_string(&req)
            .map_err(|e| format!("Serialize request failed: {e}"))?;
        line.push('\n');

        self.writer
            .write_all(line.as_bytes())
            .map_err(|e| format!("Write failed: {e}"))?;
        self.writer
            .flush()
            .map_err(|e| format!("Flush failed: {e}"))?;

        let mut resp_line = String::new();
        let n = self
            .reader
            .read_line(&mut resp_line)
            .map_err(|e| format!("Read failed: {e}"))?;
        if n == 0 {
            return Err("Connection closed by engine".to_string());
        }

        let resp: JsonRpcResponse = serde_json::from_str(resp_line.trim())
            .map_err(|e| format!("Invalid JSON-RPC response: {e}"))?;

        if let Some(err) = resp.error {
            return Err(format!("RPC error {}: {}", err.code, err.message));
        }

        resp.result.ok_or_else(|| "Missing result in JSON-RPC response".to_string())
    }
}

fn ipc_worker_loop(cmd_rx: Receiver<IpcCommand>, evt_tx: Sender<IpcEvent>) {
    let mut conn: Option<ActiveConn> = None;

    while let Ok(cmd) = cmd_rx.recv() {
        match cmd {
            IpcCommand::Connect { host, port } => {
                match ActiveConn::connect(&host, port) {
                    Ok(mut c) => match c.call("ping", Some(serde_json::json!({}))) {
                        Ok(val) => match serde_json::from_value::<PingResult>(val) {
                            Ok(ping) => {
                                conn = Some(c);
                                let _ = evt_tx.send(IpcEvent::Connected(ping));
                            }
                            Err(e) => {
                                let _ = evt_tx.send(IpcEvent::Error(format!("Ping decode: {e}")));
                            }
                        },
                        Err(e) => {
                            let _ = evt_tx.send(IpcEvent::Error(e));
                        }
                    },
                    Err(e) => {
                        let _ = evt_tx.send(IpcEvent::Disconnected(e));
                    }
                }
            }
            IpcCommand::Disconnect => {
                conn = None;
                let _ = evt_tx.send(IpcEvent::Disconnected("Disconnected".to_string()));
            }
            other => {
                let Some(c) = conn.as_mut() else {
                    continue;
                };
                let res = handle_rpc_command(c, other, &evt_tx);
                if let Err(err) = res {
                    // Drop dead connection on I/O errors
                    if err.contains("closed") || err.contains("Write failed") || err.contains("Read failed") {
                        conn = None;
                        let _ = evt_tx.send(IpcEvent::Disconnected(err));
                    } else {
                        let _ = evt_tx.send(IpcEvent::Error(err));
                    }
                }
            }
        }
    }
}

fn handle_rpc_command(
    c: &mut ActiveConn,
    cmd: IpcCommand,
    evt_tx: &Sender<IpcEvent>,
) -> Result<(), String> {
    match cmd {
        IpcCommand::Pause => {
            let v = c.call("pause", Some(serde_json::json!({})))?;
            let frame_number = v.get("frame_number").and_then(|x| x.as_u64()).unwrap_or(0);
            let _ = evt_tx.send(IpcEvent::PausedState {
                paused: true,
                frame_number,
            });
        }
        IpcCommand::Resume => {
            let v = c.call("resume", Some(serde_json::json!({})))?;
            let frame_number = v.get("frame_number").and_then(|x| x.as_u64()).unwrap_or(0);
            let _ = evt_tx.send(IpcEvent::PausedState {
                paused: false,
                frame_number,
            });
        }
        IpcCommand::StepFrame(count) => {
            let v = c.call("step_frame", Some(serde_json::json!({ "count": count.max(1) })))?;
            let frame_number = v.get("frame_number").and_then(|x| x.as_u64()).unwrap_or(0);
            let _ = evt_tx.send(IpcEvent::PausedState {
                paused: true,
                frame_number,
            });
        }
        IpcCommand::GetProcessTree => {
            let v = c.call("get_process_tree", Some(serde_json::json!({})))?;
            let tree: ProcessTreeResult =
                serde_json::from_value(v).map_err(|e| format!("ProcessTree decode: {e}"))?;
            let _ = evt_tx.send(IpcEvent::ProcessTree(tree));
        }
        IpcCommand::GetProcessDetail(process_id) => {
            let v = c.call(
                "get_process_detail",
                Some(serde_json::json!({ "process_id": process_id })),
            )?;
            let detail: ProcessDetail =
                serde_json::from_value(v).map_err(|e| format!("ProcessDetail decode: {e}"))?;
            let _ = evt_tx.send(IpcEvent::ProcessDetail(detail));
        }
        IpcCommand::SendSignal { process_id, signal } => {
            let v = c.call(
                "send_signal",
                Some(serde_json::json!({ "process_id": process_id, "signal": signal })),
            )?;
            let ack: SendSignalResult =
                serde_json::from_value(v).map_err(|e| format!("SendSignal decode: {e}"))?;
            let _ = evt_tx.send(IpcEvent::SignalAck {
                process_id,
                signal,
                affected: ack.affected_ids,
            });
        }
        IpcCommand::GetTelemetry => {
            let v = c.call("get_telemetry", Some(serde_json::json!({})))?;
            let telemetry: TelemetryResult =
                serde_json::from_value(v).map_err(|e| format!("Telemetry decode: {e}"))?;
            let _ = evt_tx.send(IpcEvent::Telemetry(telemetry));
        }
        IpcCommand::GetUiTree { doc_id } => {
            let params = match doc_id {
                Some(id) => serde_json::json!({ "doc_id": id }),
                None => serde_json::json!({}),
            };
            let v = c.call("get_ui_tree", Some(params))?;
            let tree: UiTreeResult =
                serde_json::from_value(v).map_err(|e| format!("UiTree decode: {e}"))?;
            let _ = evt_tx.send(IpcEvent::UiTree(tree));
        }
        IpcCommand::GetUiNodeDetail { doc_id, node_id } => {
            let v = c.call(
                "get_ui_node_detail",
                Some(serde_json::json!({ "doc_id": doc_id, "node_id": node_id })),
            )?;
            let detail: UiNodeDetail =
                serde_json::from_value(v).map_err(|e| format!("UiNodeDetail decode: {e}"))?;
            let _ = evt_tx.send(IpcEvent::UiNodeDetail(detail));
        }
        IpcCommand::ReloadUi { path } => {
            let params = match path {
                Some(p) => serde_json::json!({ "path": p }),
                None => serde_json::json!({}),
            };
            let v = c.call("reload_ui", Some(params))?;
            let reloaded: ReloadUiResult =
                serde_json::from_value(v).map_err(|e| format!("ReloadUi decode: {e}"))?;
            let _ = evt_tx.send(IpcEvent::UiReloaded(reloaded));
        }
        IpcCommand::SetUiInlineStyle {
            doc_id,
            node_id,
            properties,
        } => {
            let v = c.call(
                "set_ui_inline_style",
                Some(serde_json::json!({
                    "doc_id": doc_id,
                    "node_id": node_id,
                    "properties": properties,
                })),
            )?;
            let updated: SetUiInlineStyleResult =
                serde_json::from_value(v).map_err(|e| format!("SetUiInlineStyle decode: {e}"))?;
            let _ = evt_tx.send(IpcEvent::UiStyleUpdated {
                doc_id,
                node_id,
                rect: updated.rect,
            });
        }
        IpcCommand::HighlightUiNode { doc_id, node_id } => {
            let _ = c.call(
                "highlight_ui_node",
                Some(serde_json::json!({
                    "doc_id": doc_id,
                    "node_id": node_id,
                })),
            )?;
        }
        IpcCommand::GetScene3D => {
            let v = c.call("get_scene_3d", Some(serde_json::json!({})))?;
            let scene: Scene3DResult =
                serde_json::from_value(v).map_err(|e| format!("Scene3D decode: {e}"))?;
            let _ = evt_tx.send(IpcEvent::Scene3D(scene));
        }
        IpcCommand::SetDebugDraw3D(state) => {
            let v = c.call(
                "set_debug_draw_3d",
                Some(serde_json::json!({
                    "wireframe": state.wireframe,
                    "colliders": state.colliders,
                    "grid": state.grid,
                    "axes": state.axes,
                    "raycasts": state.raycasts,
                })),
            )?;
            let res: SetDebugDraw3DResult =
                serde_json::from_value(v).map_err(|e| format!("SetDebugDraw3D decode: {e}"))?;
            let _ = evt_tx.send(IpcEvent::DebugDraw3DUpdated(res.debug_draw));
        }
        IpcCommand::ReloadShader { path } => {
            let params = match path {
                Some(p) => serde_json::json!({ "path": p }),
                None => serde_json::json!({}),
            };
            let v = c.call("reload_shader", Some(params))?;
            let reloaded: ReloadShaderResult =
                serde_json::from_value(v).map_err(|e| format!("ReloadShader decode: {e}"))?;
            let _ = evt_tx.send(IpcEvent::ShaderReloaded(reloaded));
        }
        IpcCommand::SetProcessTransform(update) => {
            let params = serde_json::to_value(&update)
                .map_err(|e| format!("SetProcessTransform encode: {e}"))?;
            let v = c.call("set_process_transform", Some(params))?;
            let res: SetProcessTransformResult =
                serde_json::from_value(v).map_err(|e| format!("SetProcessTransform decode: {e}"))?;
            let _ = evt_tx.send(IpcEvent::ProcessTransformUpdated(res.process));
        }
        IpcCommand::SetPostEffects { effects } => {
            let v = c.call(
                "set_post_effects",
                Some(serde_json::json!({ "effects": effects })),
            )?;
            let res: SetPostEffectsResult =
                serde_json::from_value(v).map_err(|e| format!("SetPostEffects decode: {e}"))?;
            let _ = evt_tx.send(IpcEvent::PostEffectsUpdated(res.post_effects));
        }
        IpcCommand::Connect { .. } | IpcCommand::Disconnect => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ipc_request_serialization() {
        let req = JsonRpcRequest::new(
            7,
            "send_signal",
            Some(serde_json::json!({ "process_id": 42, "signal": "S_FREEZE" })),
        );
        let json = serde_json::to_string(&req).unwrap();
        let val: Value = serde_json::from_str(&json).unwrap();
        assert_eq!(val["jsonrpc"], "2.0");
        assert_eq!(val["id"], 7);
        assert_eq!(val["method"], "send_signal");
        assert_eq!(val["params"]["process_id"], 42);
        assert_eq!(val["params"]["signal"], "S_FREEZE");
    }

    #[test]
    fn test_ipc_process_tree_and_telemetry_deserialization() {
        let tree_json = r#"{
            "jsonrpc": "2.0",
            "id": 2,
            "result": {
                "frame_number": 120,
                "paused": false,
                "processes": [
                    {
                        "id": 1,
                        "type": "Player",
                        "state": "ALIVE",
                        "father_id": null,
                        "son_id": 2,
                        "bigbro_id": null,
                        "smallbro_id": null,
                        "x": 160.0,
                        "y": 200.0,
                        "z": 0,
                        "graph": 1,
                        "fpg": 0,
                        "size": 100.0,
                        "angle": 0.0,
                        "alpha": 255,
                        "flags": 0,
                        "priority": 10
                    }
                ]
            }
        }"#;
        let resp: JsonRpcResponse = serde_json::from_str(tree_json).unwrap();
        let tree: ProcessTreeResult = serde_json::from_value(resp.result.unwrap()).unwrap();
        assert_eq!(tree.frame_number, 120);
        assert_eq!(tree.processes.len(), 1);
        assert_eq!(tree.processes[0].proc_type, "Player");
        assert_eq!(tree.processes[0].son_id, Some(2));

        let telemetry_json = r#"{
            "fps": 59.8,
            "frame_time_ms": 16.7,
            "logic_ms": 2.4,
            "render_ms": 4.1,
            "process_count": 54,
            "paused": false,
            "frame_number": 120
        }"#;
        let tel: TelemetryResult = serde_json::from_str(telemetry_json).unwrap();
        assert_eq!(tel.process_count, 54);
        assert!((tel.fps - 59.8).abs() < 0.01);
        assert_eq!(tel.ui_ms, 0.0);
        assert_eq!(tel.ui_node_count, 0);
    }

    #[test]
    fn test_ipc_v11_ui_deserialization() {
        let tree_json = r#"{
            "frame_number": 42,
            "documents": [
                {
                    "doc_id": "hud",
                    "path": "assets/ui/hud.dui",
                    "z": -500,
                    "visible": true,
                    "owner_pid": 1,
                    "root": {
                        "node_id": "n0",
                        "tag": "ui",
                        "id": null,
                        "classes": [],
                        "rect": [0, 0, 320, 240],
                        "visible": true,
                        "interactive": false,
                        "pseudo_states": [],
                        "children": [
                            {
                                "node_id": "n1",
                                "tag": "button",
                                "id": "play_btn",
                                "classes": ["btn", "primary"],
                                "rect": [10, 20, 100, 24],
                                "visible": true,
                                "interactive": true,
                                "pseudo_states": ["hover"],
                                "children": []
                            }
                        ]
                    }
                }
            ]
        }"#;
        let tree: UiTreeResult = serde_json::from_str(tree_json).unwrap();
        assert_eq!(tree.frame_number, 42);
        assert_eq!(tree.documents.len(), 1);
        assert_eq!(tree.documents[0].doc_id, "hud");
        let root = tree.documents[0].root.as_ref().unwrap();
        assert_eq!(root.children[0].id.as_deref(), Some("play_btn"));
        assert_eq!(root.children[0].pseudo_states, vec!["hover"]);

        let detail_json = r##"{
            "doc_id": "hud",
            "node_id": "n1",
            "tag": "button",
            "id": "play_btn",
            "classes": ["btn"],
            "rect": [10, 20, 100, 24],
            "visible": true,
            "interactive": true,
            "pseudo_states": ["hover"],
            "text": "PLAY",
            "attrs": {"on-click": "start"},
            "inline_style": {"color": "#ffffff"},
            "computed_style": {"display": "flex", "color": "#ffffff"},
            "box_model": {
                "content": [14, 22, 92, 20],
                "padding": [2, 4, 2, 4],
                "border": [1, 1, 1, 1],
                "margin": [0, 0, 0, 0]
            },
            "bindings": {"text": "label"}
        }"##;
        let detail: UiNodeDetail = serde_json::from_str(detail_json).unwrap();
        assert_eq!(detail.text, "PLAY");
        assert_eq!(detail.box_model.padding, [2.0, 4.0, 2.0, 4.0]);

        let reload_json = r#"{
            "ok": true,
            "reloaded": ["hud"],
            "errors": []
        }"#;
        let reload: ReloadUiResult = serde_json::from_str(reload_json).unwrap();
        assert!(reload.ok);
        assert_eq!(reload.reloaded, vec!["hud"]);

        let style_json = r#"{ "ok": true, "rect": [10, 20, 120, 28] }"#;
        let style_res: SetUiInlineStyleResult = serde_json::from_str(style_json).unwrap();
        assert!(style_res.ok);
        assert_eq!(style_res.rect, [10.0, 20.0, 120.0, 28.0]);
        assert_eq!(tree.documents[0].coordinate_space, "logical");
        assert_eq!(detail.value, None);
        assert_eq!(detail.scroll_offset, None);

        // Phase 3 optional fields: coordinate_space="window", value, scroll_offset
        let p3_doc: UiDocumentSummary = serde_json::from_str(
            r#"{
                "doc_id": "banner",
                "path": "assets/ui/banner.dui",
                "z": -900,
                "visible": true,
                "coordinate_space": "window",
                "owner_pid": null,
                "root": null
            }"#,
        )
        .unwrap();
        assert_eq!(p3_doc.coordinate_space, "window");

        let p3_detail: UiNodeDetail = serde_json::from_str(
            r#"{
                "doc_id": "hud",
                "node_id": "n5",
                "tag": "slider",
                "value": 120.0,
                "scroll_offset": [0.0, 24.5]
            }"#,
        )
        .unwrap();
        assert_eq!(p3_detail.value, Some(serde_json::json!(120.0)));
        assert_eq!(p3_detail.scroll_offset, Some([0.0, 24.5]));
    }

    #[test]
    fn test_ipc_v12_3d_deserialization() {
        let ping: PingResult = serde_json::from_str(
            r#"{
                "pong": true,
                "engine_version": "0.5.0",
                "protocol_version": "1.2",
                "pid": 1234,
                "mode": "2.5d",
                "backend": "raylib"
            }"#,
        )
        .unwrap();
        assert_eq!(ping.mode.as_deref(), Some("2.5d"));
        assert_eq!(ping.backend.as_deref(), Some("raylib"));

        let proc3d: ProcessSummary = serde_json::from_str(
            r#"{
                "id": 7,
                "type": "Hero3D",
                "state": "ALIVE",
                "father_id": null,
                "son_id": null,
                "bigbro_id": null,
                "smallbro_id": null,
                "x": 1.25,
                "y": 2.5,
                "z": -3.75,
                "graph": 1,
                "fpg": 0,
                "size": 100.0,
                "angle": 0.0,
                "alpha": 255,
                "flags": 0,
                "priority": 0,
                "space": "billboard",
                "rot": [0.0, 45.0, 0.0],
                "scale3d": [1.0, 1.5, 1.0],
                "model": "assets/models/hero.glb",
                "billboard": "quad_upright",
                "visible": true
            }"#,
        )
        .unwrap();
        assert!((proc3d.z - (-3.75)).abs() < 1e-6);
        assert_eq!(proc3d.space, "billboard");
        assert_eq!(proc3d.rot, Some([0.0, 45.0, 0.0]));
        assert_eq!(proc3d.scale3d, Some([1.0, 1.5, 1.0]));
        assert_eq!(proc3d.billboard.as_deref(), Some("quad_upright"));

        let scene: Scene3DResult = serde_json::from_str(
            r#"{
                "active_camera": {
                    "position": [0.0, 4.0, 8.0],
                    "target": [0.0, 1.0, 0.0],
                    "up": [0.0, 1.0, 0.0],
                    "fov": 60.0,
                    "projection": "perspective",
                    "near": 0.1,
                    "far": 500.0
                },
                "lights": [
                    {
                        "name": "sun",
                        "kind": "directional",
                        "position": [10.0, 20.0, 10.0],
                        "direction": [-0.5, -1.0, -0.5],
                        "color": [255, 244, 214],
                        "intensity": 1.2,
                        "enabled": true
                    }
                ],
                "fog": {"enabled": true, "density": 0.02},
                "debug_draw": {
                    "wireframe": false,
                    "colliders": true,
                    "grid": true,
                    "axes": true,
                    "raycasts": false
                },
                "models_loaded": 3,
                "shaders_loaded": 2
            }"#,
        )
        .unwrap();
        assert_eq!(scene.models_loaded, 3);
        assert_eq!(scene.lights.len(), 1);
        assert!(scene.debug_draw.colliders);
        assert_eq!(scene.active_camera.unwrap().projection, "perspective");

        let tel: TelemetryResult = serde_json::from_str(
            r#"{
                "fps": 60.0,
                "frame_time_ms": 16.6,
                "logic_ms": 1.2,
                "render_ms": 3.8,
                "ui_ms": 0.4,
                "ui_node_count": 12,
                "process_count": 15,
                "paused": false,
                "frame_number": 90,
                "draw_calls": 42,
                "triangles": 12800,
                "physics_ms": 0.7
            }"#,
        )
        .unwrap();
        assert_eq!(tel.draw_calls, 42);
        assert_eq!(tel.triangles, 12800);
        assert!((tel.physics_ms - 0.7).abs() < 1e-6);

        let shd: ReloadShaderResult = serde_json::from_str(
            r#"{"ok": true, "reloaded": ["assets/shaders/lit.fs"], "errors": []}"#,
        )
        .unwrap();
        assert!(shd.ok);
        assert_eq!(shd.reloaded, vec!["assets/shaders/lit.fs"]);
    }

    #[test]
    fn test_ipc_v13_live_transform_and_post_effects() {
        let scene: Scene3DResult = serde_json::from_str(
            r#"{
                "active_camera": null,
                "lights": [],
                "fog": null,
                "debug_draw": {
                    "wireframe": false,
                    "colliders": false,
                    "grid": true,
                    "axes": true,
                    "raycasts": false
                },
                "models_loaded": 2,
                "shaders_loaded": 4,
                "post_effects": ["bloom", "vignette"],
                "lights_2d_count": 3,
                "physics_2d_bodies": 5,
                "physics_3d_bodies": 7
            }"#,
        )
        .unwrap();
        assert_eq!(scene.post_effects, vec!["bloom", "vignette"]);
        assert_eq!(scene.lights_2d_count, 3);
        assert_eq!(scene.physics_2d_bodies, 5);
        assert_eq!(scene.physics_3d_bodies, 7);

        let upd = ProcessTransformUpdate {
            process_id: 9,
            x: Some(1.5),
            y: Some(2.0),
            z: Some(-3.0),
            ry: Some(90.0),
            visible: Some(true),
            ..Default::default()
        };
        let encoded = serde_json::to_value(&upd).unwrap();
        assert_eq!(encoded["process_id"], 9);
        assert_eq!(encoded["x"], 1.5);
        assert_eq!(encoded["ry"], 90.0);
        assert!(encoded.get("rx").is_none());

        let tx_res: SetProcessTransformResult = serde_json::from_str(
            r#"{
                "ok": true,
                "process": {
                    "id": 9,
                    "type": "Hero3D",
                    "state": "ALIVE",
                    "father_id": null,
                    "son_id": null,
                    "bigbro_id": null,
                    "smallbro_id": null,
                    "x": 1.5,
                    "y": 2.0,
                    "z": -3.0,
                    "graph": 0,
                    "fpg": 0,
                    "size": 100.0,
                    "angle": 0.0,
                    "alpha": 255,
                    "flags": 0,
                    "priority": 0,
                    "space": "3d",
                    "rot": [0.0, 90.0, 0.0],
                    "scale3d": [1.0, 1.0, 1.0],
                    "visible": true
                }
            }"#,
        )
        .unwrap();
        assert!(tx_res.ok);
        assert_eq!(tx_res.process.id, 9);
        assert_eq!(tx_res.process.rot, Some([0.0, 90.0, 0.0]));

        let fx_res: SetPostEffectsResult = serde_json::from_str(
            r#"{"ok": true, "post_effects": ["bloom", "crt"]}"#,
        )
        .unwrap();
        assert!(fx_res.ok);
        assert_eq!(fx_res.post_effects, vec!["bloom", "crt"]);
    }
}
