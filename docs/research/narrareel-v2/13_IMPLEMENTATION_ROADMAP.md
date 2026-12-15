# 13 · Incremental delivery plan

One experienced engineer, focused engineering days. Estimates include planned tests and documentation, exclude approval delays, listener scheduling, long training and optional ports. Paths relative to repo root, “new” marks proposed files. Freeze scope after each gate. No release or code change is authorized by this document.

|Stage|Priority|Dependencies|Effort|Gate|
|---|---|---|---:|---|
|1 · Reproduce and protect|P0|Owner review and preserved working state|3–5 d|Baseline and privacy inventory|
|2 · Compare voices|P0|1, approved recordings and licenses|6–10 d|Predeclared listener and device decision|
|3 · Integrate one engine|P0|2, contract and security review|8–13 d|Replay and recovery|
|4 · Agent workflow|P1|3 and stable schemas|5–8 d|Three clients, one generation each|
|5 · Distribution|P1|4, locked environments|4–7 d|Clean install and rollback|
|6 · Qualification|P0 before release|1–5|5–8 d|Owner accepts release evidence|

Total **31–51 engineering days** (roughly 6–10 working weeks). A smaller early milestone is stages 1–2, 9–15 days. Approve or stop there before production migration.

## 1 · Preserve the baseline

* Record Git base plus local changes, freeze environment metadata and actual model digests outside Git. Inspect [audit](01_REPOSITORY_AUDIT.md) and back up the private vault independently. Reconcile storage route schemas with frontend declarations. Add offline fixture tests for variant routing, energy mappings, profile checks, cache isolation, demo restrictions, rerender identity and forced offline mode.
* Touch points after approval: [config](../../../narrareel/config.py), [storage](../../../narrareel/model_store.py), [server](../../../narrareel/server/app.py), [Chatterbox](../../../narrareel/engines/chatterbox.py), [CLI](../../../narrareel/cli.py), tests/unit/test_cloning.py, test_server.py, test_model_store.py and frontend/src/api. Plan staged-file and release allowlists before using recordings.
* Pass G0/G1 in [criteria](14_ACCEPTANCE_CRITERIA.md). Risk of dependency breakage or profile migration. Preserve the original venv, config and data read-only, rollback by selecting previous root. Never reset unrelated edits.

## 2 · Choose by evidence

* Build a private research harness outside production, then a synthetic-only tests/benchmarks suite after approval. Use [recordings](05_VOICE_RECORDING_GUIDE.md), [benchmark](04_BENCHMARKING_PLAN.md) and [device procedure](06_HARDWARE_COMPATIBILITY.md). Compare controls, then 0.6B, 1.7B, Vox if fit, Nano and Pocket subject to terms. Run fresh installs in isolated test roots. Collect failures, raw results and blinded preferences. Treat a native backend as its own configuration.
* Pass G2–G4. Risk of leakage or picking the best seed. Seal E, choose once on D, carry baseline forward on uncertainty. Delete experimental environments only after preserving approved evidence. No migration on inconclusive results.

## 3 · Integrate one selected backend

* Introduce new narrareel/contracts.py, service.py and worker protocol alongside [base](../../../narrareel/engines/base.py) and registry. Add one adapter and revision manifest. Add profile schema v2 and grant ledger to voices.py. Keep v1 readable. Implement verified installation, single owner, handshake, health and cancellation. Keep one GPU slot.
* Extend script/analyze.py, script/duration.py, pipeline/speak.py and cache.py with spoken spans, context versioning, separated DSP and timing provenance. Expose real capabilities in frontend/src/steps/MyVoiceStep.tsx and VoiceStep.tsx. Preserve legacy settings for old projects. Decouple optional caption/render modules.
* Pass G3–G6. Risk of stale states, worker death or boundary drift. Use per-profile opt-in, side-by-side storage and cache namespaces. Switch back to v1 worker and legacy project reader without destructive downgrade.

## 4 · First-class agent operation

* Reuse jobs/runner.py and server/schemas.py. Extend server/app.py and cli.py, generate types via scripts/export_openapi.py. Add narrareel/mcp_server.py and skills/narrareel only after contract fixtures. [Agent workflow](10_AGENT_SKILLS.md) and [video handoff](11_VIDEO_INTEGRATION.md) include paths, timing, cache and failures. No second planner.
* Pass G5–G7. Risk of long calls, leaked audio, or unsupported client extensions. Disable bridge and revert callers to versioned CLI. Keep service jobs accessible after disconnect.

## 5 · Distribution without giant packages

* Update pyproject.toml, release metadata, platform worker locks, .github/workflows/ci.yml and release.yml. Document uv install, signed manifests, offline cache, download plan, trusted publisher scope and cleanup. Test [npm design](09_CLI_NPX_DISTRIBUTION.md) only if needed. Avoid tag triggers during testing.
* Pass G8. Risk of name conflicts, supply-chain drift and native DLL mismatch. Restrict to a private wheel until clean, use versioned environments and rollback pointer. No automated public release.

## 6 · Validate and obtain release approval

* Extend tests/unit, frontend tests, golden fixtures and CI. Add opt-in hardware and agent matrix. Repeat held-out quality evaluation on release build. Maintain README, docs/install.md, docs/voice-cloning.md, SECURITY.md and THIRD_PARTY_LICENSES.md. Inspect all archive members.
* Require G0–G9 where applicable. Risk of regression after dependency upgrade. Retain signed N−1 and vault backup, disable affected model manifest and revert defaults. Release only on explicit approval.

## Optional branches and cost

After performance traces, budget 2–4 days for a Clap/RMCP spike, 5–10 more for supported signed binaries if justified, 2–4 for npm, 3–6 for a targeted DSP comparison, 5–10 for a Nano ORT parity study, and 4–8 for an adaptation pilot excluding training. A full native model rewrite has no defensible estimate before operator coverage. Do not sum alternatives into the core plan.

Local inference needs no third-party synthesis subscription. Budget developer time, disk, bandwidth, electricity and optional signing. Cash cost = metered kWh × local tariff + optional approved GPU hours × quoted rate + storage/egress. No current cloud quote or booking. Use the existing mic first. Only price a high-memory trial after quality evidence and informed permission for off-device processing.
