# 08 · MCP contract proposal

Use an optional local **stdio** bridge over the same owner-scoped service as the CLI. MCP supplies discovery, typed validation and predictable job handling. It is unnecessary for shell-only integrations. Start with [official Python SDK v2](https://py.sdk.modelcontextprotocol.io/whats-new/). Compare [RMCP](20_RUST_CLI_AND_MCP.md) once rather than maintaining competing implementations.

[Stable 2026-07-28](https://modelcontextprotocol.io/specification/2026-07-28) uses a stateless core, server/discover and negotiated extensions. Earlier clients can use initialize on [compatible SDKs](https://py.sdk.modelcontextprotocol.io/protocol-versions/). Test both flows. [Tasks](https://blog.modelcontextprotocol.io/posts/2026-07-28/) is an extension. Do not require it. Use ordinary tools/list and tools/call, [object outputSchema and structuredContent](https://modelcontextprotocol.io/specification/2026-07-28/server/tools) plus a short serialized JSON text equivalent. Avoid base64. No private resources or prompts by default. Put workflow guidance in the Skill. A static public format guide could later be a resource.

## Four tools, one schema vocabulary

Proposed v1 contract, independent of SDK. Required fields unless marked ?. Reject unknown keys, non-finite numbers and oversized requests. IDs are opaque, 1–80 ASCII letters, digits, hyphen or underscore. Path is a returned absolute path inside the client's approved local output root. A remote future transport must use scoped expiring artifact handles instead.

~~~text
Style = conversation | technical | demo | reel | announcement | calm | custom
Format = wav | mp3 | flac | srt | vtt | words | segments
Segment = {id:ID, text:string[1..4000], language?:BCP47, style?:Style, pause_after_ms?:integer[0..3000]}
Model = {id:ID, revision:string, installed:boolean, ready:boolean, languages:string[], controls:string[]}
Voice = {id:ID, label:string, styles:Style[], languages:string[], default:boolean}
File = {kind:Format, path:string, sha256:hex64, bytes:integer}
Job = {job_id:ID, state:queued|running|cancelling|cancelled|failed|succeeded,
       progress:number[0..1], stage:string, poll_ms?:integer, warnings:string[],
       result?:{files:File[], duration_s:number, sample_rate_hz:integer,
                voice_id:ID, model_id:ID, revision:string, settings:object,
                timing:native|aligned|estimated|mixed|none, target_met?:boolean,
                manifest_path:string}, error?:Error}
Error = {code:string, message:string, retryable:boolean, request_id:ID, hint?:string}
~~~

1. **nr_status** checks local engine, versions and authorized inventory. Input `{include?:("voices"|"models")[], voice_id?:ID}`. Empty means health only, voice_id narrows voices. Output `{api:1, ready:boolean, device:string, queue_depth:integer, models?:Model[], voices?:Voice[], warnings:string[]}`. Scope read, metadata only, no load or download. Denied IDs return NOT_FOUND. Example `{"include":["voices","models"]}`.
2. **nr_generate** queues one script or ordered batch. Input `{request_id:ID, voice_id:ID, text?:string, segments?:Segment[], style?:Style, model_id?:ID, reference_id?:ID, target_s?:number, formats?:Format[], output_name?:ID}`. Exactly one nonempty text or 1–100 segments with unique IDs. Proposed 20,000 total characters, target >0 and ≤1800 s, account quotas may be smaller. Custom needs authorized reference_id. Defaults profile style/model and WAV, words, SRT. Output Job immediately. Scope generate plus profile grant and restricted artifact write. High cost. No absolute paths, URLs, model installs or raw enrollment. Errors INVALID_INPUT, UNAUTHORIZED_PROFILE, UNSUPPORTED, MODEL_MISSING, QUEUE_FULL, REQUEST_CONFLICT. Duplicate ID and same payload returns prior authorized job. Example `{"request_id":"reel-7","voice_id":"owner","text":"I made one small change.","style":"conversation","formats":["wav","words","srt"]}`.
3. **nr_job** reads owned progress and results. Input `{job_id:ID}`, output Job. Scope read own job. Cheap indexed query, no inference. Errors NOT_FOUND or EXPIRED. Example `{"job_id":"j7"}`. Client waits poll_ms with jitter and increases delay. A failed job returns its typed error. Success requires finalized artifacts and checksums.
4. **nr_cancel** requests cooperative cancellation. Input `{job_id:ID}`, output Job. Scope cancel own. Low cost, may wait for a chunk boundary. Terminal jobs return existing state unchanged. NOT_FOUND hides other principals. Example `{"job_id":"j7"}`.

Illustrative completion only, using a placeholder digest.

~~~json
{"job_id":"j7","state":"succeeded","progress":1,"stage":"complete","warnings":[],
 "result":{"duration_s":2.41,"sample_rate_hz":48000,"voice_id":"owner","model_id":"english","revision":"demo",
 "timing":"none","settings":{"style":"conversation","speed":1},
 "files":[{"kind":"wav","path":"C:/Exports/j7/voice.wav","bytes":231404,"sha256":"0000000000000000000000000000000000000000000000000000000000000000"}],
 "manifest_path":"C:/Exports/j7/manifest.json"}}
~~~

## Lifecycle and trust

Use SDK protocol errors for invalid RPC or unknown tool. Domain failures use isError with a safe error object in the declared result union. Never return tracebacks or hidden paths. GPU_OOM suggests unloading competitors or a caller-approved smaller backend. RETRY_LATER has a delay. Never retry consent, invalid input or model changes automatically.

Only stdout for protocol, redacted logs on stderr. Derive scope from the installed bridge and private service credentials, never a tool argument. Notifications for negotiated progress may enhance waiting calls. Cancelling an RPC stops the wait. A submitted job survives disconnect unless explicitly cancelled. Ignore late progress after terminal state. No reliance on agent connection persistence.

Streamable HTTP is optional for an explicit remote use case. Require HTTPS, audience-bound authorization, least scopes, origin and host checks, rate limits and [deployment hardening](https://py.sdk.modelcontextprotocol.io/run/deploy/). Never forward unrelated tokens. Local REST and existing SSE event routes are not MCP endpoints. Test all three [clients](10_AGENT_SKILLS.md) with owner-approved dummy profiles and a fixture worker before any personal run.
