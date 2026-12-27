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
    "narrareel_speak",
    "narrareel_make",
];

// Keep the assistant's default consistent with the installation. Personal models
// need a user-selected profile and must never silently switch to an online voice.
fn default_voice(engine: Option<&str>) -> Option<&'static str> {
    match engine {
        None | Some("edge") => Some("edge:en-US-AvaNeural"),
        Some("kokoro") => Some("kokoro:af_heart"),
        _ => None,
    }
}

fn setup_voice() -> Option<&'static str> {
    default_voice(std::env::var("NARRAREEL_SETUP_ENGINE").ok().as_deref())
}

fn missing_voice() -> NarraReelError {
    NarraReelError::Script("Choose an approved voice profile or specify a voice explicitly.".into())
}

fn tool_definitions() -> Value {
    let voice = setup_voice();
    let mut voice_schema = json!({"type": "string"});
    if let Some(default) = voice {
        voice_schema["default"] = json!(default);
    }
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
        {
            "name": "narrareel_speak",
            "description": "Synthesize narration audio (voice.wav, voice.mp3, words.json, captions.srt, captions.vtt) with optional expressive mode and emotion reference transfer.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "text": { "type": "string" },
                    "voice": voice_schema,
                    "speed": { "type": "number" },
                    "target": { "type": "string" },
                    "energy": { "type": "number", "default": 0.5 },
                    "voice_style": { "type": "string", "enum": ["default", "turbo"], "default": "default" },
                    "expressive": { "type": "boolean", "default": false },
                    "emotion_ref": { "type": ["string", "null"] },
                    "emotion_strength": { "type": "number", "default": 0.5 },
                    "timing": { "type": "string", "enum": ["auto", "estimated", "aligned"], "default": "auto" },
                    "output_dir": { "type": "string" }
                },
                "required": if voice.is_some() { vec!["text"] } else { vec!["text", "voice"] }
            }
        },
        {
            "name": "narrareel_make",
            "description": "Generate a complete narrated and captioned video from a NarraReel ProjectConfig JSON object.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project": { "type": "object", "description": "NarraReel ProjectConfig object." },
                    "output_dir": { "type": "string", "description": "Optional output workspace directory." }
                },
                "required": ["project"]
            }
        }
    ])
}

fn opt_str<'a>(args: &'a Value, key: &str) -> Result<Option<&'a str>> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.as_str())),
        Some(_) => Err(NarraReelError::Script(format!("'{key}' must be a string."))),
    }
}

fn opt_f64(args: &Value, key: &str) -> Result<Option<f64>> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_f64()
            .filter(|n| n.is_finite())
            .map(Some)
            .ok_or_else(|| NarraReelError::Script(format!("'{key}' must be a finite number."))),
    }
}

fn opt_bool(args: &Value, key: &str) -> Result<Option<bool>> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(b)) => Ok(Some(*b)),
        Some(_) => Err(NarraReelError::Script(format!("'{key}' must be a boolean."))),
    }
}

fn resolve_abs_dir(raw: &str) -> Result<PathBuf> {
    let expanded = config::expand_tilde(raw.trim());
    let abs = if expanded.is_absolute() {
        expanded
    } else {
        std::env::current_dir()?.join(expanded)
    };
    fs::create_dir_all(&abs)?;
    let canon = fs::canonicalize(&abs).unwrap_or(abs);
    Ok(strip_win_verbatim(&canon))
}

fn strip_win_verbatim(p: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(s) = p.to_str() {
            if let Some(rest) = s.strip_prefix(r"\\?\") {
                if !rest.starts_with("UNC\\") {
                    return PathBuf::from(rest);
                }
            }
        }
    }
    p.to_path_buf()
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
        "narrareel_speak" => {
            let text = opt_str(args, "text")?
                .ok_or_else(|| NarraReelError::Script("Missing required 'text' parameter.".into()))?;
            if text.trim().is_empty() {
                return Err(NarraReelError::Script(
                    "Your script is empty. Paste or type some text first.".into(),
                ));
            }
            let voice_ref = opt_str(args, "voice")?.or(setup_voice()).ok_or_else(missing_voice)?;
            let speed = opt_f64(args, "speed")?;
            let target_str = opt_str(args, "target")?.filter(|s| !s.trim().is_empty());
            if speed.is_some() && target_str.is_some() {
                return Err(NarraReelError::Script(
                    "Use either 'speed' or 'target', not both.".into(),
                ));
            }
            let target_s = target_str.map(duration::parse_duration).transpose()?;
            let energy = opt_f64(args, "energy")?.unwrap_or(0.5);
            let style = opt_str(args, "voice_style")?.unwrap_or("default");
            let emotion_ref = opt_str(args, "emotion_ref")?
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .map(String::from);
            let expressive = opt_bool(args, "expressive")?.unwrap_or(false) || emotion_ref.is_some();
            let emotion_strength = opt_f64(args, "emotion_strength")?.unwrap_or(0.5);
            let timing = opt_str(args, "timing")?.unwrap_or("auto");
            if !matches!(timing, "auto" | "estimated" | "aligned") {
                return Err(NarraReelError::Script(
                    "'timing' must be auto, estimated or aligned.".into(),
                ));
            }
            let selection = VoiceSelection::parse(
                voice_ref,
                speed.unwrap_or(1.0),
                energy,
                style,
                expressive,
                emotion_ref,
                emotion_strength,
            )?;
            // Validate script has spoken tokens BEFORE creating a workspace folder.
            let analysis = analyze_script(text);
            if analysis.word_count == 0 {
                return Err(NarraReelError::Script(
                    "Your script is empty. Paste or type some text first.".into(),
                ));
            }
            let out_dir_opt = opt_str(args, "output_dir")?.filter(|s| !s.trim().is_empty());
            let ws = match out_dir_opt {
                Some(dir) => Workspace::new(resolve_abs_dir(dir)?)?,
                None => Workspace::create(None)?,
            };
            let opts = SpeakOptions {
                target_seconds: target_s,
                timing: timing.to_string(),
                ..SpeakOptions::default()
            };
            let res = pipeline::speak_analysis(&analysis, &selection, &ws, &opts, backend, None, None)?;
            Ok(json!({
                "folder": ws.path,
                "audio_wav": res.audio_wav,
                "audio_mp3": res.audio_mp3,
                "captions_srt": ws.file("captions.srt"),
                "captions_vtt": ws.file("captions.vtt"),
                "words_json": ws.file("words.json"),
                "duration": res.duration,
                "sample_rate": res.sample_rate,
                "words": res.words.len(),
                "sentence_spans": res.sentence_spans,
                "speed": res.speed,
                "pause_scale": res.pause_scale,
                "target_seconds": res.target_seconds,
                "target_met": res.target_met,
                "note": res.note,
            }))
        }
        "narrareel_make" => {
            let proj_val = args
                .get("project")
                .filter(|v| v.is_object())
                .cloned()
                .ok_or_else(|| {
                    NarraReelError::Script("Missing required 'project' object.".into())
                })?;
            let needs_voice = proj_val.get("voice").is_none();
            let mut project: ProjectConfig = serde_json::from_value(proj_val)?;
            if needs_voice {
                let voice = setup_voice().ok_or_else(missing_voice)?;
                project.voice = VoiceSelection::parse(voice, 1.0, 0.5, "default", false, None, 0.5)?;
            }
            // Fail fast BEFORE creating any workspace directory.
            project.normalize_and_validate()?;
            if analyze_script(&project.script).word_count == 0 {
                return Err(NarraReelError::Script(
                    "Your script is empty. Paste or type some text first.".into(),
                ));
            }
            let _ = captions::get_format(&project.format)?;
            let _ = captions::resolve_style(
                &project.captions.preset,
                Some(&project.captions.overrides),
                project.captions.font.as_deref(),
            )?;
            let out_dir_opt = opt_str(args, "output_dir")?.filter(|s| !s.trim().is_empty());
            let ws = match out_dir_opt {
                Some(dir) => Workspace::new(resolve_abs_dir(dir)?)?,
                None => Workspace::create(None)?,
            };
            let res = pipeline::make_video(&project, &ws, backend, None, None, false)?;
            Ok(serde_json::to_value(&res)?)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_setups_never_default_to_online_speech() {
        assert_eq!(default_voice(None), Some("edge:en-US-AvaNeural"));
        assert_eq!(default_voice(Some("kokoro")), Some("kokoro:af_heart"));
        for engine in ["chatterbox", "qwen", "unknown"] {
            assert_eq!(default_voice(Some(engine)), None);
        }
    }

    #[test]
    fn test_mcp_jsonrpc_protocol_compliance() {
        let backend = SpeechBackend::new();

        // Non-object / array -> -32600
        let r = handle_rpc_line("123", &backend).unwrap();
        assert_eq!(r["error"]["code"], json!(-32600));
        let r = handle_rpc_line("[]", &backend).unwrap();
        assert_eq!(r["error"]["code"], json!(-32600));

        // Wrong jsonrpc version -> -32600
        let r = handle_rpc_line(r#"{"jsonrpc":"1.0","id":1,"method":"ping"}"#, &backend).unwrap();
        assert_eq!(r["error"]["code"], json!(-32600));

        // id: null rejected per MCP RequestId = string | number
        let r = handle_rpc_line(r#"{"jsonrpc":"2.0","id":null,"method":"ping"}"#, &backend).unwrap();
        assert_eq!(r["error"]["code"], json!(-32600));

        // Valid notification (no id) returns None
        assert!(handle_rpc_line(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#, &backend).is_none());

        // Non-string method -> -32600
        let r = handle_rpc_line(r#"{"jsonrpc":"2.0","id":1,"method":42}"#, &backend).unwrap();
        assert_eq!(r["error"]["code"], json!(-32600));

        // Unknown tool -> -32602 Invalid params
        let r = handle_rpc_line(
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"bogus"}}"#,
            &backend,
        )
        .unwrap();
        assert_eq!(r["error"]["code"], json!(-32602));

        // narrareel_direct with explicit emotion_ref: null disables emotion reference resolution
        let r = handle_rpc_line(
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"narrareel_direct","arguments":{"text":"[relief] Oh, thank goodness.","emotion_ref":null}}}"#,
            &backend,
        )
        .unwrap();
        assert_eq!(r["result"]["isError"], json!(false));
        let txt = r["result"]["content"][0]["text"].as_str().unwrap();
        let parsed: Value = serde_json::from_str(txt).unwrap();
        assert_eq!(parsed["beats"][0]["emotion_reference"], Value::Null);

        // narrareel_speak rejects wrong arg types and allows speed + empty target without false conflict
        let r = handle_rpc_line(
            r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"narrareel_speak","arguments":{"text":"Hi.","speed":"1.2"}}}"#,
            &backend,
        )
        .unwrap();
        assert_eq!(r["result"]["isError"], json!(true));
        assert!(r["result"]["content"][0]["text"].as_str().unwrap().contains("number"));
    }
}
