# 03 · Selection matrix for one familiar voice

**Decision order, no simulated scores.** First test Qwen3-TTS 0.6B Base, then 1.7B Base under the same constraints. The latter is my provisional overall candidate for English if it fits and listeners prefer it. VoxCPM2 is the strongest independent alternative for delivery, Hindi and adaptation. A tuned Chatterbox control can still win. Keep the default unchanged until [blind confirmation](04_BENCHMARKING_PLAN.md).

## Identity and speech

|Checkpoint, release evidence and paper|Reference and style|Identity, naturalness and language risks|Adaptation and maintenance|
|---|---|---|---|
|[Qwen 0.6B Base](https://huggingface.co/Qwen/Qwen3-TTS-12Hz-0.6B-Base), [Jan 22 2026](https://github.com/QwenLM/Qwen3-TTS), [report](https://arxiv.org/abs/2601.15621)|3 s demonstrated, no guaranteed minimum. Use exact transcript and reusable prompt. Compare vector-only.|Compact English control. Test consonant texture, Indian vowels and technical compounds. No official Hindi or mixed-language guarantee.|[Single-speaker SFT](https://github.com/QwenLM/Qwen3-TTS/tree/main/finetuning). qwen-tts 0.1.1, Feb 6. Check older pinned dependencies and [cache reports](https://github.com/QwenLM/Qwen3-TTS/issues).|
|[Qwen 1.7B Base](https://huggingface.co/Qwen/Qwen3-TTS-12Hz-1.7B-Base), [same release](https://github.com/QwenLM/Qwen3-TTS), [report](https://arxiv.org/abs/2601.15621)|Same 3 s claim. Audition 8–10 s matched style. No Base instruction guarantee.|Test whether added capacity improves rhythm and identity enough to justify memory. Same language limits. Larger is not evidence of preference.|Same official SFT path and release risks. Keep the same preprocessing so size has a meaningful control.|
|[VoxCPM2](https://huggingface.co/openbmb/VoxCPM2), [April 2026](https://github.com/OpenBMB/VoxCPM), [report](https://arxiv.org/abs/2606.06928)|No hard minimum verified. Use same 8–10 s clip for reference and continuation with exact transcript. Separately try reference-only plus mild instruction.|Best test of speaker/style separation. English and Hindi listed, test intra-sentence Hinglish separately. Continuation can copy prompt emotion.|Official [LoRA and SFT](https://voxcpm.readthedocs.io/en/latest/finetuning/finetune.html). voxcpm 2.0.3 May 11, repository activity Nov.|
|[MOSS Nano 100M](https://huggingface.co/OpenMOSS-Team/MOSS-TTS-Nano-100M), [Apr 10, ONNX Apr 17 2026](https://github.com/OpenMOSS/MOSS-TTS-Nano), [family report](https://arxiv.org/abs/2603.18090)|Reference audio, no verified hard minimum. Test 8 s. No assumed style dial.|Local CPU fallback. Listen for flattened inflection, name errors, stereo-to-mono changes. English among 20, Hindi absent.|[Fine-tuning guide](https://github.com/OpenMOSS/MOSS-TTS-Nano/tree/main/finetuning), re-export needed for ONNX. Nov activity. Family report does not score this export.|
|[Pocket English 2026-10](https://huggingface.co/kyutai/pocket-tts), [4.0.1 Oct 21 2026](https://github.com/kyutai-labs/pocket-tts/releases/tag/v4.0.1), [underlying work](https://arxiv.org/abs/2509.06926)|Reference state, test 8 s. No verified universal minimum. Avoid tiny experimental versions.|Streaming CPU counterpoint. Check final numbers, pauses, accent and cadence. Separate community Hindi models cannot establish code-switching.|No production speaker tuning recipe verified for this checkpoint. Active Dec repository. Gate requires owner action.|

## Eligibility and deployment

|Choice|Code / weights and commercial screen|Windows, memory and speed evidence|Integration burden|
|---|---|---|---|
|0.6B|Apache / Apache, candidate|Likely 8 GB, no laptop RTF. Separate DGX streaming RTF ~.40–.41|Medium, pinned Transformers and SoX|
|1.7B|Apache / Apache, candidate|Plausible with headroom test. DGX clone ~.73–.75|Medium, monitor long contexts|
|VoxCPM2|Apache / Apache, candidate|Borderline ~8 GB official, ~.30 RTX 4090, Windows optimization issues|Higher, AudioVAE, text and optional denoising stack|
|MOSS|Apache / Apache incl. ONNX codec, candidate|CPU first, no dedicated VRAM needed. No transferable RTF|Medium, port orchestration only if beneficial|
|Pocket|MIT / CC BY 4.0 plus gate. Conditional on attribution and use terms|CPU, publisher ~6× realtime M4. No Windows throughput claim|Low–medium, gated cloning files and versioned states|

Apache here means Apache-2.0. Review [dependencies](12_SECURITY_AND_LICENSING.md) before distribution. [Measured context and links](06_HARDWARE_COMPATIBILITY.md) distinguish publisher claims, third-party machines and hypotheses. No entry has a verified Indian English identity score for this speaker. Do not use secondary Hindi performance to make up for poor English.

## Evidence hierarchy and recommendation

1. **Personal authenticity remains undecided.** Familiar-listener preference with a real anchor outranks predicted MOS or embeddings. The most informative comparison is Qwen full prompt versus Vox continuation versus a neutral legacy control, retaining the real track as the ceiling.
2. [Open TTS Leaderboard](https://github.com/huggingface/open-tts-leaderboard) provides useful independent WavLM similarity, ASR error, English UTMOS and hardware-specific speed methodology. [VoiceArena](https://voicearena.com/tts-methodology) evaluates naturalness. Neither answers recognition by friends. Do not blend tables with different references.
3. [Community listening gallery](https://github.com/5uck1ess/tts-bench) offers paired references and clips. Use to identify failure cases, not as personal listening results. [VIPBench](https://arxiv.org/abs/2611.05638) motivates human-calibrated identity evaluation. Treat recent preprints as preliminary.
4. **Best for hardware** is the 0.6B trial. **Best lightweight path** is MOSS Nano ONNX because both tokenizer and generation artifacts are available without an account gate. Pocket offers a separate CPU test. **Best adaptation route** is Vox LoRA if hardware is available. For this laptop, Nano is the most concrete small training pilot given its [published 3.23 GiB configuration](https://github.com/OpenMOSS/MOSS-TTS-Nano/tree/main/finetuning). Prefer an approved Qwen SFT trial only if its zero-shot voice is already the preferred one. **Best long-term design** isolates these choices behind a shared worker. Selection by trial is reversible.
