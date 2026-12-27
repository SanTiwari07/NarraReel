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
    "narrareel_analyze",
    "narrareel_direct",
    "narrareel_list_presets",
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
        {
            "name": "narrareel_analyze",
            "description": "Analyze a script for word/sentence/paragraph counts, warnings, and duration plan.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "text": { "type": "string", "description": "Script text to analyze." },
                    "voice": { "type": "string", "description": "Optional <engine>:<voice> reference." },
                    "target": { "type": "string", "description": "Optional target duration (e.g. '60s', '1:30')." }
                },
                "required": ["text"]
            }
        },
        {
            "name": "narrareel_direct",
            "description": "Build the phrase-by-phrase conversational direction plan (moods, pauses, transitions, reactions, emphasis, emotion refs).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "text": { "type": "string", "description": "Script text (supports [mood], [sigh], [pause 0.7s], *emphasis*)." },
                    "emotion_ref": { "type": ["string", "null"], "description": "Reference mode: 'auto', emotion name (e.g. 'relief'), local WAV path, or null to disable." }
                },
                "required": ["text"]
            }
        },
        {
            "name": "narrareel_list_presets",
            "description": "List available caption styles, video formats, fonts, and emotion references.",
            "inputSchema": {
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }
        },
    ])
}

fn opt_str<'a>(args: &'a Value, key: &str) -> Result<Option<&'a str>> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.as_str())),
        Some(_) => Err(NarraReelError::Script(format!("'{key}' must be a string."))),
    }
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
        "narrareel_analyze" => {
            let text = opt_str(args, "text")?
                .ok_or_else(|| NarraReelError::Script("Missing required 'text' parameter.".into()))?;
            let voice = opt_str(args, "voice")?;
            let target = opt_str(args, "target")?
                .filter(|s| !s.trim().is_empty())
                .map(duration::parse_duration)
                .transpose()?;
            let a = analyze_script(text);
            let (cps, basis) = duration::get_cps(voice, &a.language_hint);
            let p = duration::plan(&a, Some(cps), target, basis);
            Ok(json!({
                "words": a.word_count,
                "sentences": a.sentences.len(),
                "paragraphs": a.paragraph_count,
                "language_hint": a.language_hint,
                "director_tags": a.director_tags,
                "warnings": a.warnings,
                "plan": p,
            }))
        }
        "narrareel_direct" => {
            let text = opt_str(args, "text")?
                .ok_or_else(|| NarraReelError::Script("Missing required 'text' parameter.".into()))?;
            // Distinguish omitted key (default "auto"), explicit null (disabled), blank string (disabled), and invalid type.
            let emotion_ref: Option<&str> = match args.get("emotion_ref") {
                None => Some("auto"),
                Some(Value::Null) => None,
                Some(Value::String(s)) => {
                    let t = s.trim();
                    if t.is_empty() {
                        None
                    } else {
                        Some(t)
                    }
                }
                Some(_) => {
                    return Err(NarraReelError::Script(
                        "'emotion_ref' must be a string or null.".into(),
                    ))
                }
            };
            let a = analyze_script(text);
            let beats = director::build_performance_plan(&a, emotion_ref);
            Ok(json!({
                "words": a.word_count,
                "director_tags": a.director_tags,
                "beats": beats,
            }))
        }
        "narrareel_list_presets" => {
            let styles = captions::list_styles()?;
            let formats = captions::list_formats()?;
            let fonts = captions::list_fonts(None)?;
            let refs = emotion_refs::list_emotion_references();
            Ok(json!({
                "styles": styles.iter().map(|s| json!({"id": s.id, "name": s.name})).collect::<Vec<_>>(),
                "formats": formats.iter().map(|f| json!({"id": f.id, "name": f.name, "width": f.width, "height": f.height})).collect::<Vec<_>>(),
                "fonts": fonts.iter().map(|f| json!({"id": f.id, "name": f.name, "scripts": f.scripts})).collect::<Vec<_>>(),
                "emotion_references": refs.iter().map(|r| json!({"emotion": r.emotion, "speaker": r.speaker, "seconds": r.seconds})).collect::<Vec<_>>(),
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
