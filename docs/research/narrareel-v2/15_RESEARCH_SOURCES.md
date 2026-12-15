# 15 · Evidence register

**Cutoff 15 December 2026, local India date.** This register describes how to update the evidence. Direct links next to claims in [model inventory](02_VOICE_MODEL_RESEARCH.md), [decision matrix](03_MODEL_COMPARISON.md), [hardware](06_HARDWARE_COMPATIBILITY.md), [licensing](12_SECURITY_AND_LICENSING.md) and [Rust inventory](16_RUST_ECOSYSTEM_RESEARCH.md) are part of the bibliography. Use those tables for artifact-level links rather than a second copy of every version.

## Evidence hierarchy

|Label|What was actually checked|Limit|
|---|---|---|
|Local|Working tree based on [ed1e2a4](https://github.com/SanTiwari07/NarraReel/commit/ed1e2a4), [package declaration](../../../pyproject.toml), installed Python source and distribution metadata, cached snapshot file list, anonymized profile and job summary counts, hardware and CPU probes|No assertion about which exported file friends heard or its acoustic quality|
|Primary artifact|Upstream release notes, source, model card/license, Hub model API with blobs=true, GitHub repository metadata, PyPI/npm/crates.io registry JSON|A card label is not a full legal clearance. A Hub creation date need not be public release. A repository push need not be a maintained release.|
|Publisher evaluation|Papers, speed notes, training guides|Machine, precision, reference and datasets often differ|
|Independent and community|Third-party test reports, comparison gallery, tracker issues, ports|Useful for hypotheses and fixtures. No transfer of headline results to this speaker|
|Estimate or design|Memory reserves, staffing, proposed schema limits and future commands|Requires measurement and owner review|

## Speech research and evaluation

* [Qwen3-TTS technical report](https://arxiv.org/abs/2601.15621), [Base and style feature table](https://github.com/QwenLM/Qwen3-TTS) and [training recipe](https://github.com/QwenLM/Qwen3-TTS/tree/main/finetuning) determine which control arms are legitimate.
* [VoxCPM2 technical report](https://arxiv.org/abs/2606.06928), [runtime FAQ](https://voxcpm.readthedocs.io/en/latest/faq.html) and [adaptation requirements](https://voxcpm.readthedocs.io/en/latest/finetuning/finetune.html) distinguish prompt style from continuation and training hardware.
* [MOSS family paper](https://arxiv.org/abs/2603.18090), [Nano implementation](https://github.com/OpenMOSS/MOSS-TTS-Nano) and [training setup](https://github.com/OpenMOSS/MOSS-TTS-Nano/tree/main/finetuning) distinguish the smaller export from original models. [Continuous Audio Language Models](https://arxiv.org/abs/2509.06926) and [Pocket releases](https://github.com/kyutai-labs/pocket-tts/releases) do the same for English checkpoints.
* [F5](https://arxiv.org/abs/2410.06885), [E2](https://arxiv.org/abs/2406.18009), [OpenVoice](https://github.com/myshell-ai/OpenVoice) and [OmniVoice](https://huggingface.co/k2-fsa/OmniVoice) support the flow, conversion and licensing comparisons. [Chatterbox retirement and inference guidance](https://github.com/resemble-ai/chatterbox) must be distinguished from [installed distribution](https://pypi.org/project/chatterbox-tts/0.1.7/).
* [Open TTS methodology](https://github.com/huggingface/open-tts-leaderboard), [VoiceArena listening protocol](https://voicearena.com/tts-methodology), [VIPBench](https://arxiv.org/abs/2611.05638), [ECAPA](https://huggingface.co/speechbrain/spkrec-ecapa-voxceleb), [ITU MOS terminology](https://www.itu.int/ITU-T/recommendations/rec.aspx?rec=P.800.1) and [Spashta Audio-Bench](https://www.isca-archive.org/interspeech_2026/dutta26_interspeech.pdf) inform [personal evaluation](04_BENCHMARKING_PLAN.md). These sources do not establish Indian English identity preservation for an individual.
* [Independent Qwen DGX report](https://github.com/jlacroix82/qwen3-tts-dgx-spark-independent-test/blob/master/docs/RESULTS.md), [samples and speed harness](https://github.com/5uck1ess/tts-bench), [Qwen issues](https://github.com/QwenLM/Qwen3-TTS/issues) and [Chatterbox issues](https://github.com/resemble-ai/chatterbox/issues) expose differences between deployment paths. Gallery methodology reviewed, no listening result claimed.

## Platform and agent references

* [NVIDIA capabilities](https://developer.nvidia.com/cuda/gpus), [PyTorch Blackwell release](https://pytorch.org/blog/pytorch-2.7/), [WSL guide](https://docs.nvidia.com/cuda/wsl-user-guide/), [ORT CUDA matrix](https://onnxruntime.ai/docs/execution-providers/CUDA-ExecutionProvider) and [Rust MSVC targets](https://doc.rust-lang.org/stable/rustc/platform-support/windows-msvc.html) bound the hardware recommendation.
* [MCP stable revision](https://modelcontextprotocol.io/specification/2026-07-28), [SDK tier list](https://modelcontextprotocol.io/docs/sdk), [Python protocol versions](https://py.sdk.modelcontextprotocol.io/protocol-versions/), [TypeScript v2](https://ts.sdk.modelcontextprotocol.io/v2/), [Rust SDK](https://github.com/modelcontextprotocol/rust-sdk) and [FastMCP](https://gofastmcp.com/getting-started/welcome) inform the protocol recommendation.
* Cross-check [Claude MCP](https://code.claude.com/docs/en/mcp) and [Skills](https://code.claude.com/docs/en/skills), [Codex MCP](https://developers.openai.com/codex/mcp/) and [Skills](https://developers.openai.com/codex/skills/), [Antigravity MCP](https://antigravity.google/docs/mcp/) and [Skills](https://antigravity.google/docs/skills/) against [Agent Skills specification](https://agentskills.io/specification). Test actual installed versions before publishing compatibility claims.
* [uv tools](https://docs.astral.sh/uv/guides/tools/), [npm exec](https://docs.npmjs.com/cli/v11/commands/npm-exec/), [Maturin distribution](https://www.maturin.rs/distribution.html), [FFmpeg filters](https://ffmpeg.org/ffmpeg-filters.html), [Remotion captions](https://www.remotion.dev/docs/captions/api) and [WhisperX](https://github.com/m-bain/whisperX) govern install and export examples.

## Refresh procedure

1. Record date, exact commit, dirty files, device/driver and package lock. Repeat read-only registry checks in [distribution](09_CLI_NPX_DISTRIBUTION.md). A 404 is expected for the unclaimed-name probes in this snapshot.
2. Read Hub metadata, e.g. [0.6B file sizes](https://huggingface.co/api/models/Qwen/Qwen3-TTS-12Hz-0.6B-Base?blobs=true). Store immutable revision, gated flag and license text digest. Sum only required files, keep codec and tokenizer entries. Check runtime configuration for separate pinned downloads. Never infer memory from parameter count alone.
3. Re-query [crates.io RMCP example](https://crates.io/api/v1/crates/rmcp) and release-specific records. Check yanked status, stable versus preview and upstream CI. Confirm source and binary rights at lock time. Docs may lag registry versions.
4. Archive evidence privately with rubric, environment, errors, revisions and consent. Public reviews receive sanitized aggregates. Reopen comparison when defaults, license text, weight revisions, provider kernels or supported clients change. Use independent frozen holdouts for substantive changes.
