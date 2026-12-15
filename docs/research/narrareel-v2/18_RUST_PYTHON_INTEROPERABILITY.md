# 18 · Worker protocol, ownership and failure recovery

**Choose authenticated loopback HTTP between independent clients and the existing FastAPI service. Use a persistent subprocess with private framed stdin/stdout between that service and its model worker.** The two links solve different lifecycle problems. MCP stdio belongs to the client-facing bridge and never shares a byte stream with worker traffic.

|Mechanism|Advantages|Cost and decision|
|---|---|---|
|Spawn per request|Simple exit semantics, fault isolation|Repeated Torch and model load. Reserve for diagnostics or one-shot opt-in|
|Persistent pipes|Parent owns child, no listener or port, works on Windows and Unix|Must implement framing, draining and health. Preferred private worker link|
|Loopback HTTP + SSE|Existing [server](../../../narrareel/server/app.py), OpenAPI, browser, CLI and TS reuse|Authenticated endpoint, origin checks, stale endpoint discovery. Preferred shared client link|
|Windows named pipe|Local ACLs and multiple connectors|Use explicit SID-based [security descriptors](https://learn.microsoft.com/en-us/windows/win32/ipc/named-pipe-security-and-access-rights). Browser needs a bridge. Defer|
|Unix domain socket|Filesystem permissions, local connection|OS-specific lifecycle, paths and browser boundary. Optional Unix headless mode|
|gRPC|Schemas, deadlines, bidirectional streams|Extra generators, transport dependencies and browser integration. Revisit only for multiple services|
|[PyO3](https://pyo3.rs/)|Efficient in-process Rust DSP callable from Python|Native crash shares process, packaging/ABI matrix and interpreter lifetime. Avoid embedding Torch in CLI. Use only for profiled leaf functions|

## Process contract proposal

One user-level daemon takes an exclusive data-root lock, discovers live owners via authenticated probe and serializes lifecycle changes. It launches an absolute trusted worker interpreter and module with a restricted environment and no shell. Use separate backend environments even if a new launcher is Rust. Never run user project code through the worker's import path.

Each UTF-8 JSON frame ends in LF. Escape newlines inside strings. Limit frames, e.g. 256 KiB and enforce before decoding. Reject duplicate keys, unknown versions and unknown operations. Redirect library prints off stdout before imports. Continuously drain stderr with redaction and bounded ring buffer. PCM travels via private job staging with relative artifact IDs. No pickle or model paths from agents.

~~~json
{"v":1,"seq":1,"op":"hello","session":"s1","capabilities":["load","render","cancel","unload"]}
{"v":1,"seq":2,"op":"load","model":"approved-english","revision":"frozen","device":"cuda:0"}
{"v":1,"seq":3,"op":"render","job":"j7","segment":"a","prompt":"grant-bound-key","text":"Try the preview again.","seed":41}
{"v":1,"seq":3,"event":"progress","job":"j7","fraction":0.4}
{"v":1,"seq":3,"event":"done","job":"j7","asset":"pcm-a","samples":72000,"rate":24000}
~~~

Example frames in wire order, not an existing Python API. Require ready acknowledgment after load before render. Use one outstanding render, asynchronous control reader for cancel, heartbeat and shutdown. One terminal event per sequence. Ignore stale session IDs after restart. A prepared prompt is valid only in that worker epoch for an authorized grant, backend and conditioning digest.

~~~mermaid
stateDiagram-v2
  [*] --> Stopped
  Stopped --> Starting: first authorized job
  Starting --> Ready: verified load
  Ready --> Running: one permit
  Running --> Ready: finalized or cancelled
  Ready --> Stopped: idle timeout or switch
  Starting --> Failed: incompatible
  Running --> Failed: crash or deadline
  Failed --> Stopped: reap and reconcile
~~~

## Lifecycle policy

* Admission records canonical request hash, workspace, expiry and principal first. Bound queued characters and pending output bytes. Revalidate consent at dispatch and publication. One CUDA permit includes preview. If moving data, drain and stop the worker first.
* Cache one model and a bounded number of prompt states by active revision. Track private RAM, GPU reserved, allocated and external usage, last success and health age. Unload on idle, revocation, incompatible model, memory pressure or shutdown. Explicitly close worker on model switch if free memory does not recover. Avoid keeping Python CLI, MCP or GUI copies.
* Distinguish heartbeat from render progress. Use measured startup and job deadlines, a cancellation grace interval and hard worker timeout. Cancel pending jobs immediately, running work between safe units. On unresponsive cancellation, kill only the owned process group, delete staging and mark cancelled. On Windows use a [Job Object](https://learn.microsoft.com/en-us/windows/win32/procthread/job-objects) or equivalent tested tree cleanup. Parent exit must not strand GPU children.
* After a crash mark in-flight work interrupted, reconcile committed hashes, isolate malformed output and restart once for future jobs with backoff. Retry unfinished units only under explicit idempotent policy with identical settings. No automatic model downgrade. On repeated failures open the circuit and show a diagnostic. Resume queued jobs only when credentials and profile grants are still valid.

Test with a fixture process that fragments frames, floods stderr, hangs on load, exits after writing partial output, emits stale events or ignores cancel. Verify deterministic client errors, bounded memory, no published partials and a subsequent clean job. Extend the existing [runner](../../../narrareel/jobs/runner.py) instead of creating a second scheduler.
