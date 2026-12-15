# NarraReel 2.0 · Decision brief

15 December 2026 · [Implementation handoff](MASTER_PLAN.md) · [Evidence and limits](15_RESEARCH_SOURCES.md)

**Run a controlled listening test before changing engines. Keep Python inference and make one warm worker available to every interface.** The biggest actionable finding came from the saved project settings.

## Why the voice may sound wrong

114 of 118 saved Chatterbox job records used Hype. All used 1× speed without target fitting. On Original, Hype changes exaggeration to .81 and CFG to .345, then applies compression and a +2.4 dB presence boost. Even Normal gives .60/.45 instead of the upstream .50/.50. The guided recorder starts on energetic text. Each sentence is regenerated from the same prompt and seed, trimmed and joined with prescribed pauses. These are verified mechanisms, not proof of causation. The one current 10.44 s reference passed the app's basic checks. No measured evidence establishes a pitch defect, insufficient duration or identity score. See [local audit](01_REPOSITORY_AUDIT.md) and [upstream guidance](https://github.com/resemble-ai/chatterbox).

**First experiment.** Fix one script, authorized take and seed. Compare Hype, Normal and energy 1/3 with the energy filters on and off. Test loudness separately. Then compare two new everyday prompts and sentence grouping. Ask friends which sounds like the speaker they know, with real anchors, blind labels and loudness matching. The baseline harness completed six synthetic fixture exports. No personal voice inference or listening trial was run.

## Follow-up listening trial

After the audit, the speaker compared six Chatterbox samples. The opening seconds of A and C sounded closest to the speaker, but the match weakened as the passage continued. A second comparison used A with four ways of splitting the same seven sentences. The speaker preferred W (groups of two, two and three sentences) and Z (one sentence per generation). Keep both as candidates for a longer blind test with new scripts. One listener and one passage cannot establish a general improvement. These are experiment labels only. The recordings and profile remain private.

## Proposed choices

|Decision|Recommendation and condition|
|---|---|
|English identity|[Qwen3-TTS Base](https://github.com/QwenLM/Qwen3-TTS) 1.7B provisional overall candidate. Run 0.6B first for the 8 GB system. Use transcript prompting. Neither has proved it preserves this speaker's accent.|
|Alternative|[VoxCPM2](https://github.com/OpenBMB/VoxCPM) for Hindi, style control, continuation and LoRA. Official ~8 GB leaves little room. Keep experimental pending load and long-run tests.|
|CPU|[MOSS Nano ONNX](https://github.com/OpenMOSS/MOSS-TTS-Nano) first, [Pocket English](https://huggingface.co/kyutai/pocket-tts) if the owner accepts gated conditions. A fallback requires explicit selection.|
|Training|Begin zero-shot. Record two minutes conversationally and choose complete 8–12 s takes. Collect separate real evaluation reads. Try 10–30 minutes of adaptation only after a repeated identity miss. Nano has a small documented training configuration. Vox LoRA is a higher-memory option.|
|Installation|CUDA arithmetic passed on the RTX 5060. Current clone requirements conflict with installed Torch/audio. Preserve working setup and isolate new workers. [Chatterbox](https://github.com/resemble-ai/chatterbox) is retired upstream. Keep a reproducible legacy comparator.|
|Agents|Skill plus existing Typer CLI, then optional four-tool stdio MCP over the shared service. Python distribution first. npm as a small verified launcher after demand. Names returned 404 on three registries, with no reservation.|
|Rust|Prototype a signed client if bootstrap or idle cost matters, or host Nano graphs with ort. No full rewrite. The local Rust-backed serialization probe showed most improvement also came from uncompressed NumPy.|
|Privacy|Protect demo reads and exports, move future private storage outside Git, gate every cache hit by consent and verify all release dependencies. No public release cleared.|

## Funding and next decision

Stages 1–2 require an estimated **9–15 engineering days**. Full core plan **31–51 days**, plus listener scheduling and optional experiments. No subscription necessary for proposed local paths. No spend, training, weight installation or release was performed. Remaining unknowns include individual voice quality, real model memory and latency, clean Windows dependencies, client interoperability and complete redistribution rights. Keep the current production choice pending those tests.

## Document map

- [01_REPOSITORY_AUDIT.md](01_REPOSITORY_AUDIT.md)
- [02_VOICE_MODEL_RESEARCH.md](02_VOICE_MODEL_RESEARCH.md)
- [03_MODEL_COMPARISON.md](03_MODEL_COMPARISON.md)
- [04_BENCHMARKING_PLAN.md](04_BENCHMARKING_PLAN.md)
- [05_VOICE_RECORDING_GUIDE.md](05_VOICE_RECORDING_GUIDE.md)
- [06_HARDWARE_COMPATIBILITY.md](06_HARDWARE_COMPATIBILITY.md)
- [07_SYSTEM_ARCHITECTURE.md](07_SYSTEM_ARCHITECTURE.md)
- [08_MCP_INTEGRATION.md](08_MCP_INTEGRATION.md)
- [09_CLI_NPX_DISTRIBUTION.md](09_CLI_NPX_DISTRIBUTION.md)
- [10_AGENT_SKILLS.md](10_AGENT_SKILLS.md)
- [11_VIDEO_INTEGRATION.md](11_VIDEO_INTEGRATION.md)
- [12_SECURITY_AND_LICENSING.md](12_SECURITY_AND_LICENSING.md)
- [13_IMPLEMENTATION_ROADMAP.md](13_IMPLEMENTATION_ROADMAP.md)
- [14_ACCEPTANCE_CRITERIA.md](14_ACCEPTANCE_CRITERIA.md)
- [15_RESEARCH_SOURCES.md](15_RESEARCH_SOURCES.md)
- [16_RUST_ECOSYSTEM_RESEARCH.md](16_RUST_ECOSYSTEM_RESEARCH.md)
- [17_RUST_NATIVE_INFERENCE.md](17_RUST_NATIVE_INFERENCE.md)
- [18_RUST_PYTHON_INTEROPERABILITY.md](18_RUST_PYTHON_INTEROPERABILITY.md)
- [19_ARCHITECTURE_COMPARISON.md](19_ARCHITECTURE_COMPARISON.md)
- [20_RUST_CLI_AND_MCP.md](20_RUST_CLI_AND_MCP.md)
- [21_PERFORMANCE_OPTIMIZATION.md](21_PERFORMANCE_OPTIMIZATION.md)
- [MASTER_PLAN.md](MASTER_PLAN.md)
