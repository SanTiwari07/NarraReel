//! Native stdio JSON-RPC 2.0 MCP server for NarraReel (protocol 2024-11-05).

use narrareel_core::analyze::analyze_script;
use narrareel_core::audio;
use narrareel_core::captions;
use narrareel_core::config;
use narrareel_core::director;
use narrareel_core::duration;
use narrareel_core::emotion_refs;
use narrareel_core::error::{NarraReelError, Result};
use narrareel_core::models::{ProjectConfig, VoiceSelection};
use narrareel_core::pipeline::{self, SpeakOptions, Workspace};
use narrareel_core::worker::SpeechBackend;
use serde_json::{json, Value};
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

const PROTOCOL_VERSION: &str = "2024-11-05";

const KNOWN_TOOLS: &[&str] = &[
    "narrareel_doctor",
];

fn tool_definitions() -> Value {
    json!([
        {
            "name": "narrareel_doctor",
            "description": "Check NarraReel version, FFmpeg/libass availability, data directory, and Python ML worker path.",
            "inputSchema": {
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }
        },
    ])
}

fn call_tool(name: &str, args: &Value, backend: &SpeechBackend) -> Result<Value> {
    match name {
        "narrareel_doctor" => {
            let have_ff = audio::ffmpeg_available();
            Ok(json!({
                "version": narrareel_core::VERSION,
                "runtime": "rust",
                "ffmpeg": have_ff,
                "ffmpeg_version": if have_ff { audio::ffmpeg_version().ok() } else { None },
                "libass": if have_ff { audio::has_libass() } else { false },
                "data_dir": config::data_dir(),
                "python_worker": config::find_python(),
                "emotion_references": emotion_refs::list_emotion_references().len(),
            }))
        }
        other => Err(NarraReelError::Script(format!("Unknown MCP tool '{other}'."))),
    }
}

fn jsonrpc_err(id: Value, code: i32, message: impl Into<String>) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": message.into() }
    })
}

/// Process a single raw JSON-RPC 2.0 request line. Returns `Some(Value)` if a response
/// should be emitted, or `None` for valid notifications.
pub(crate) fn handle_rpc_line(trimmed: &str, backend: &SpeechBackend) -> Option<Value> {
    let req: Value = match serde_json::from_str(trimmed) {
        Ok(v) => v,
        Err(err) => return Some(jsonrpc_err(Value::Null, -32700, format!("Parse error: {err}"))),
    };
    let Some(obj) = req.as_object() else {
        return Some(jsonrpc_err(
            Value::Null,
            -32600,
            "Invalid Request: expected JSON object.",
        ));
    };

    // Validate `id`: omitted => notification; present => must be String or Number (MCP RequestId).
    let req_id = match obj.get("id") {
        None => None,
        Some(v @ (Value::String(_) | Value::Number(_))) => Some(v.clone()),
        Some(_) => {
            return Some(jsonrpc_err(
                Value::Null,
                -32600,
                "Invalid Request: 'id' must be a string or number.",
            ))
        }
    };

    if obj.get("jsonrpc").and_then(|v| v.as_str()) != Some("2.0") {
        return Some(jsonrpc_err(
            req_id.unwrap_or(Value::Null),
            -32600,
            "Invalid Request: 'jsonrpc' must be '2.0'.",
        ));
    }
    let Some(method) = obj.get("method").and_then(|v| v.as_str()) else {
        return Some(jsonrpc_err(
            req_id.unwrap_or(Value::Null),
            -32600,
            "Invalid Request: 'method' must be a string.",
        ));
    };

    // Valid notification (no `id`) -> never emit a response.
    let id = req_id?;

    let response = match method {
        "initialize" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "protocolVersion": PROTOCOL_VERSION,
                "capabilities": { "tools": {} },
                "serverInfo": {
                    "name": "narrareel",
                    "version": narrareel_core::VERSION
                }
            }
        }),
        "ping" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {}
        }),
        "tools/list" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": { "tools": tool_definitions() }
        }),
        "tools/call" => {
            let Some(params) = obj.get("params").and_then(|v| v.as_object()) else {
                return Some(jsonrpc_err(
                    id,
                    -32602,
                    "Invalid params: 'params' must be an object.",
                ));
            };
            let Some(tool_name) = params.get("name").and_then(|v| v.as_str()) else {
                return Some(jsonrpc_err(
                    id,
                    -32602,
                    "Invalid params: 'params.name' must be a string.",
                ));
            };
            if !KNOWN_TOOLS.contains(&tool_name) {
                return Some(jsonrpc_err(
                    id,
                    -32602,
                    format!("Unknown tool: '{tool_name}'."),
                ));
            }
            let empty_obj = json!({});
            let tool_args = match params.get("arguments") {
                None | Some(Value::Null) => &empty_obj,
                Some(v) if v.is_object() => v,
                Some(_) => {
                    return Some(jsonrpc_err(
                        id,
                        -32602,
                        "Invalid params: 'params.arguments' must be an object.",
                    ))
                }
            };
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                call_tool(tool_name, tool_args, backend)
            }));
            match outcome {
                Ok(Ok(val)) => {
                    let text = serde_json::to_string_pretty(&val).unwrap_or_default();
                    json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "content": [{ "type": "text", "text": text }],
                            "isError": false
                        }
                    })
                }
                Ok(Err(err)) => json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "content": [{ "type": "text", "text": err.to_string() }],
                        "isError": true
                    }
                }),
                Err(_) => jsonrpc_err(id, -32603, "Internal server error while executing tool."),
            }
        }
        _ => jsonrpc_err(id, -32601, format!("Method not found: {method}")),
    };
    Some(response)
}

fn write_frame(resp: &Value) -> io::Result<()> {
    let stdout = io::stdout();
    let mut lock = stdout.lock();
    writeln!(lock, "{resp}")?;
    lock.flush()
}

pub fn run_mcp_stdio() -> Result<()> {
    let stdin = io::stdin();
    let backend = SpeechBackend::new();

    for line_res in stdin.lock().lines() {
        let line = match line_res {
            Ok(l) => l,
            Err(_) => break,
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(resp) = handle_rpc_line(trimmed, &backend) {
            if let Err(err) = write_frame(&resp) {
                if err.kind() == io::ErrorKind::BrokenPipe {
                    break;
                }
                backend.shutdown();
                return Err(err.into());
            }
        }
    }

    backend.shutdown();
    Ok(())
}
