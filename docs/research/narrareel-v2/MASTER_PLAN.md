# NarraReel 2.0 · Implementation handoff

**Decision state, 15 December 2026.** Research only. No production migration, weight installation, enrollment, package publishing, cloud processing or release authorized here. Once the owner approves engineering, implement in small reversible changes. First deliver an evidence packet. Do not make a model or a language migration a prerequisite for fixing the voice.

## Read first

[Executive summary](00_EXECUTIVE_SUMMARY.md) · [working-tree audit](01_REPOSITORY_AUDIT.md) · [quality gates](14_ACCEPTANCE_CRITERIA.md) · [costed stages](13_IMPLEMENTATION_ROADMAP.md) · [sources](15_RESEARCH_SOURCES.md).

The working copy diverges from ed1e2a4 in storage, UI, CLI, API and tests. Preserve user work. The current profile is a cleaned recording, not a trained model. 114/118 saved clone summaries used Hype. Normal also changes delivery. First determine whether the voice complaint survives removal of those effects. Current CUDA arithmetic works, but the legacy environment conflicts with declared Torch requirements. Do not rebuild it in place.

## Work order

### A. Capture and contain

1. Record working revision, diff inventory and private environment lock, FFmpeg build, active device, downloader settings, filenames and verified content hashes. Do not commit logs, prompt states, WAVs, adapter data or job folders. Keep a read-only rollback copy. Refuse concurrent data migration and running jobs.
2. Establish separate synthetic, personal and demo roots. Prioritize authenticated access to profile, install, storage and export routes. For demo mode use a positive route list and empty personal store. Add fixtures for denied grant, deleted profile, old cache, invalid import and interrupted upload. See [threat register](12_SECURITY_AND_LICENSING.md).
3. Reconcile local storage screens, Pydantic schema, exported OpenAPI and generated TS. Preserve legacy CLI aliases, existing JSON files, caption styles, WAV/MP3, SRT, ASS and video rerender. Run existing checks in a disposable test environment. Production data is never the test root.

~~~powershell
venv\Scripts\python.exe -B -m pytest -m "not network and not models"
venv\Scripts\python.exe -B -m ruff check narrareel tests scripts
npm --prefix frontend run typecheck
npm --prefix frontend test
~~~

Commands assume approved dev dependencies are present. Run CI matrix separately. No tag push during development. Deliver G0 and G1 inventory and tests.

### B. Establish the voice decision before integrating a replacement

1. Use [R/A/D/E recording split](05_VOICE_RECORDING_GUIDE.md). Record two minutes of informal speech for references and separate real evaluation takes. Get a native-style pronunciation list, a locked target-duration policy and a private output folder. Preserve the existing reference as one controlled arm.
2. Run [pilot and corpus](04_BENCHMARKING_PLAN.md). First compare .85, .50 and 1/3 with and without energy processing on Original. Hold the reference, seed and text fixed. Next isolate final normalization and compression, prompt choice and phrase grouping. Capture raw, assembled and final audio separately. Keep Perth. Tune only on D. Keep a legacy-compatible preset for prior projects.
3. Read [model evidence](02_VOICE_MODEL_RESEARCH.md), [matrix](03_MODEL_COMPARISON.md) and [hardware budgets](06_HARDWARE_COMPATIBILITY.md). Resolve approvals per artifact and install **one** isolated candidate at a time. Try Qwen3-TTS-12Hz-0.6B-Base with accurate transcript and vector-only control, then 1.7B Base at the same settings. If memory qualifies, test VoxCPM2 reference-plus-continuation versus mild style instructions. Test Nano ONNX CPU and optionally gated Pocket English. No silent language downgrade. No public benchmark determines the winner.
4. Record device cold/warm trials, errors and listener intervals. Require G2–G4. If tuned Original wins, keep it with a documented upstream maintenance plan. If identity still fails but speech is intelligible, try speaker-specific adaptation only after a separate data and hardware review. No training from scratch. If results are inconclusive, stop model promotion and keep the approved baseline.

**Decision artifact.** Private comparison table, approved backend ID and immutable revision, supported controls, prompt recipe, precision, Windows lock, measured budget, known failure examples and owner preference. Publish only sanitized methodology with permission.

### C. Build the smallest service that can reuse the result

|Increment|Existing extension points|New behavior and tests|
|---|---|---|
|Contracts|[models.py](../../../narrareel/models.py), project.py, server/schemas.py|One versioned request, resolved plan, event, typed error and manifest. Preserve v1 readers. Golden JSON round-trip in Python and TS.|
|Profiles|[voices.py](../../../narrareel/voices.py), config.py, model_store.py|Private grants, labeled references and transcripts, per-locale lexicon, optional base-bound adapter. Read v1 in place. Write v2 side by side. Test revocation and opt-in migration.|
|Engine|[base.py](../../../narrareel/engines/base.py), registry.py, selected adapter|Versioned capabilities, preflight, prepare prompt, generate group, release. Keep existing TTSEngine compatibility wrapper. Verify device, output rate, consent and nonempty finite audio.|
|Planning|[analyze.py](../../../narrareel/script/analyze.py), duration.py, pipeline/speak.py|Display and spoken spans, contextual phrase grouping up to actual model limits, explicit language policy, rate and pause plan. No hype inferred from video format. Test prices, names and version strings.|
|Caching|[cache.py](../../../narrareel/pipeline/cache.py), pipeline/make.py|Versioned lossless dry sample key and separate assembly/export keys. Include context, prompt, seed, runtime, weights and lexicon. Require authorization and matching digest on rerender.|
|Jobs|[runner.py](../../../narrareel/jobs/runner.py), workspace.py, new service and worker|Bounded durable admission, owner-scoped idempotency, one active model, cancellable boundaries, atomic publication and crash recovery. Test simultaneous GUI, CLI and bridge requests.|
|Export|[audio](../../../narrareel/audio/process.py), timing, captions, render|Master once, label timestamps, optional VTT/FLAC and sample-indexed segments. Test codec round trips and exact-frame refusal.|
|UI|[MyVoiceStep](../../../frontend/src/steps/MyVoiceStep.tsx), VoiceStep, ExportStep|Default conversational reference, show capability limits and scope. Restore prior project settings without silently changing sound.|

[Architecture](07_SYSTEM_ARCHITECTURE.md) defines ownership, profile and cache fields. [IPC](18_RUST_PYTHON_INTEROPERABILITY.md) defines messages and recovery. Default to existing FastAPI with one owner and persistent private worker. Clients use authenticated loopback HTTP, events and polling. Worker uses dedicated framed pipes. Route preview through the same queue. Keep GPU memory in one process. Return terminal failures for unknown profiles or missing dependencies.

### D. Expose and ship incrementally

1. Add owner-scoped, versioned narration endpoints beside existing /api/jobs. Suggested **new** routes GET /api/v2/status, POST /api/v2/narrations, GET /api/v2/jobs/{id}, POST /api/v2/jobs/{id}/cancel. Validate the [tool types](08_MCP_INTEGRATION.md) once in the service, with opaque locations and explicit files. Keep install and enrollment off agent credentials.
2. Implement [CLI and installer](09_CLI_NPX_DISTRIBUTION.md) compatibility first. Test script positional, --file, --text, stdin, spaces, Unicode and JSON-only output. Add the [Skill](10_AGENT_SKILLS.md) and verify CLI-only use. Add optional official Python MCP stdio, four tools and dual protocol tests. Avoid tool proliferation and duplicated SDK logic.
3. Prove a full [video run](11_VIDEO_INTEGRATION.md) from one 45 s request. Use exact measured duration, synchronize cues and captions, change the visual without inference, inspect final multiplexed timing. Verify metadata-only edits across clients reuse the same job artifacts.
4. Test clean Windows install from a private built wheel with a preflight plan, locked worker environment and rollback. Confirm registry names again. Only then consider a lightweight pinned npm launcher. Build and inspect all packages before explicit release approval.

### E. Conditional Rust decisions

[Inventory](16_RUST_ECOSYSTEM_RESEARCH.md) · [port feasibility](17_RUST_NATIVE_INFERENCE.md) · [architecture trade-offs](19_ARCHITECTURE_COMPARISON.md) · [CLI/MCP packaging](20_RUST_CLI_AND_MCP.md) · [performance results](21_PERFORMANCE_OPTIMIZATION.md).

Use traces to choose a single experiment. If repeated client startups or broken Python bootstrap matter, compare a release Clap/RMCP client with identical warm service. If native inference portability matters, compare Nano Python ORT to Rust ort using identical graphs. If the preferred English voice is Qwen, test the specific Candle Base path separately. For audio, compare optimized existing libraries before custom Rust. Require G9. Never port the entire stack on the basis of a serialization microbenchmark.

## Definition of done and rollback

Ship only after G0–G8 and any relevant G9 pass, with signed-off limits, actual agents and clean installs verified, notices, threat review, data deletion test and rollback rehearsal. Maintain prior profile and model manifests, cache namespaces, worker locks and legacy CLI compatibility. On a quality or security regression disable the affected backend, stop publication, stop its worker, restore the approved pointer and revalidate grants. Never automatically substitute an online voice.

Open decisions remain which reference friends recognize, whether English-only wins despite secondary Hindi needs, how much headroom sustained workloads leave, which optional components have cleared all terms, and whether Rust materially reduces user-visible cost. Resolve each from evidence at its gate.
