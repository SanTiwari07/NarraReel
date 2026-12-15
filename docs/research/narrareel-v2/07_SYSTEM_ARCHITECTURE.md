# 07 · One narration pipeline

Adopt a Python application service and a persistent, isolated model worker. Preserve [engine registration](../../../narrareel/engines/registry.py), [speak](../../../narrareel/pipeline/speak.py), [jobs](../../../narrareel/jobs/runner.py), [make_video](../../../narrareel/pipeline/make.py) and the React flow. Keep orchestration deterministic. The calling agent writes the script and chooses visuals. NarraReel validates, synthesizes and exports.

~~~mermaid
flowchart TD
  GUI[React UI] --> API[Loopback FastAPI]
  CLI[Typer CLI or qualified Rust client] --> API
  AI[Agent Skill] --> CLI
  AI --> MCP[Optional stdio MCP bridge]
  MCP --> API
  SDK[Python and TS clients] --> API
  API --> Core[Authorization and narration service]
  Core --> DB[Jobs and artifact ledger]
  Core --> Profiles[Private profiles and verified model registry]
  Core --> Plan[Display to spoken mapping and context plan]
  Plan --> Queue[One GPU queue]
  Queue --> Worker[Persistent isolated Python worker]
  Queue -. optional .-> Native[Validated ONNX or Rust backend]
  Worker --> Mix[PCM assembly and timing]
  Native --> Mix
  Mix --> Export[Manifest and audio]
  Export --> Video[Optional captions FFmpeg or Remotion]
~~~

## Boundaries and ownership

* **Core** lives in the existing local service. Add a typed NarrationRequest, ResolvedPlan, JobSnapshot and ArtifactManifest in a small contracts module. Pydantic validates and generates JSON Schema and OpenAPI. CLI, REST, MCP and SDKs use those types. Optional clients consume JSON fixtures in CI. Avoid a second Axum gateway unless [comparison](19_ARCHITECTURE_COMPARISON.md) changes.
* **Daemon** extends the existing serve command with user-private endpoint discovery and an OS lock. One Uvicorn worker per data root. On cold start a client may launch the trusted installed service, wait for an authenticated version probe and fail clearly if busy. A one-shot offline option uses the same service class in process only with exclusive ownership. Preserve legacy commands. Do not spawn a worker per CLI invocation or MCP session.
* **Jobs** reuse runner events and cancellation. Persist state and idempotency in local SQLite or an equivalent transactional index, keyed by principal, request ID and canonical payload hash. Recover incomplete jobs explicitly. Serialize GPU work including preview. Queue count and input limits apply before admission. The [worker protocol](18_RUST_PYTHON_INTEROPERABILITY.md) sends IDs and metadata, keeping large WAV files in private staging.
* **Adapter** wraps current TTSEngine as a single-unit compatibility backend. Add capability discovery per exact revision, supported language tags, maximum text/audio context, prompt preparation, native timing, instruction control, streaming and supported formats. New adapters accept bounded groups and return PCM, actual sample rate, token-to-span map if present and warnings. Keep old engine signatures until callers migrate. Worker owns Torch imports and GPU memory. Model install is a separate verified operation.
* **Audio layer** performs resampling, edits and timing once. Captions and renderers consume the manifest. A pure Python client calls the service over loopback. Generate an optional TS client from OpenAPI using [existing scripts](../../../scripts/export_openapi.py). No SDK loads weights. First-party code stays MIT.

## Profile v2, private illustrative data

~~~json
{
  "schema": 2, "id": "owner", "revision": 4, "display_name": "Everyday",
  "authorization": {"subject": "local-subject-1", "grant": "grant-7", "scopes": ["local_narration"], "revoked": false},
  "language": "en-IN", "model": "approved-english",
  "references": [{"id":"r1","audio":"asset-1","transcript":"text-1","style":"conversation","language":"en-IN","quality":"reviewed"}],
  "defaults": {"style":"conversation","rate":1.0,"intensity":"subtle","allow_fallback":false},
  "lexicon_revision": "terms-3", "adapter": null, "prompt_cache": []
}
~~~

Resolve asset IDs only inside the vault. Grant ledger holds acceptance text version, signer, timestamp, expiry, provenance and allowed use. Keep literal transcripts private. Adapter records bind base digest and dataset grant. Prompt states bind reference, transcript, encoder version, preprocessing and dtype. Invalidate on revocation, trim change or model update. Never copy states across architectures. Read v1 in place, require confirmation for missing scope, write v2 side by side, preserve IDs and seeds, compare a dry export before switching. Never auto-export raw material.

## How a style becomes audio

|Requested preset|Resolution in order|
|---|---|
|Conversation, default|Everyday R1, ordinary punctuation, no directive, no hype or master EQ|
|Technical|Technical R2, approved lexicon and phrase boundaries, ordinary rate|
|Demo|Explanatory R2 with explicit visual cue boundaries|
|Casual Reel|Everyday R1 and shorter writing. No inferred increased energy|
|Announcement|Restrained R3, one mild supported instruction only if requested|
|Calm story|Matched calm R4, preserve breathing and narrative groups|
|Custom|Explicit authorized take. Never silently substitute another speaker|

Map en-IN to English for a backend that has only English and preserve the original locale in metadata. No accent conversion. If style is unavailable, return unsupported or use an explicitly approved reference fallback with a warning. Never feed direction text to an ordinary TTS tokenizer. Separate profile style, model controls and mastering.

Store original text and spoken spans independently. Resolve user overrides before project and general lexicons. Preserve “API”, “₹1,24,999” and “3.12” in display. Expand each after context review, e.g. letters, Indian lakh grouping, version versus decimal. Let the speaker pick SQL, GitHub, npm and names. Flag ambiguous currency, dates, URLs and code. Mark Hindi spans explicitly. Reject unsupported switches instead of routing to an unrelated voice.

Cache key includes resolved model and runtime digests, profile revision and grant scope, reference and transcript digests, adapter, locale, spoken spans, neighboring context, segmentation version, seed, sampling and precision. Cache dry samples losslessly, then key mastering and timing separately. Reauthorize every hit. Changed caption design reuses audio. Changed script invalidates affected spans and context. For 45 s, estimate from profile, request edits before stretching, measure the final samples and expose any miss. See [video handoff](11_VIDEO_INTEGRATION.md).
