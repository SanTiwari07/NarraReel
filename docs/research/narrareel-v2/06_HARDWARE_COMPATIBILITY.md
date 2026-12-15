# 06 · Legion 5 deployment and memory budget

## Verified on the target

On 15 December 2026 nvidia-smi reported RTX 5060 Laptop, **8151 MiB**, WDDM, driver 621.01, CUDA driver capability 13.5, 0 MiB in use at one idle snapshot. The checkout Python 3.12.16 loaded torch 2.11.0+cu128. CUDA available, compiled list includes sm_120 and runtime capability was (12,0). The driver number is not a toolkit version. Intel i7-13650HX, Windows 11 and 16 GB RAM were checked via Windows CIM (16,890,322,944 bytes physical). No sustained power/thermal or model load test.

[NVIDIA capability list](https://developer.nvidia.com/cuda/gpus) and [PyTorch 2.7](https://pytorch.org/blog/pytorch-2.7/) establish Blackwell/CUDA 12.8 support. That does not cover every custom extension. Local `pip check` reports [Chatterbox 0.1.7](https://pypi.org/pypi/chatterbox-tts/0.1.7/json) wants torch and torchaudio 2.6.0 on Python <3.14 while both are 2.11.0+cu128. Do not repair the working venv in place or blindly downgrade. Preserve it as an explicitly conflicted comparator. For clean legacy support test a reviewed compatible dependency build in isolation or keep legacy opt-in with an explicit support boundary.

## Download inventory and planning estimates

Decimal GB from Hub file metadata, not local RAM. Revisions pin the search snapshot, not signed approvals. Idle means **loaded** and ready, excluding the monitor. No target loaded idle, peak, host RSS, cold, first-audio or warm timing measurements exist for any row. System memory figures below are rough **available headroom to reserve** for the worker during tests, based on serialized sizes, staging and library overhead, not verified minimums. Keep Windows and display memory outside those budgets.

|Backend and weights|Model files|Idle / peak GPU planning|Host headroom and warm speed|Fine-tuning and installation|
|---|---:|---|---|---|
|[Qwen 0.6B](https://huggingface.co/Qwen/Qwen3-TTS-12Hz-0.6B-Base/tree/5d83992436eae1d760afd27aff78a71d676296fc)|2.516 GB incl. .682 GB tokenizer|~2.34 GiB tensor-file equivalent if resident at saved precision, actual idle/peak unknown. Most promising GPU fit|Allow ~5–8 GiB free. RTF unknown locally|SFT available, do not budget full training on 8 GB. Native Windows Python first|
|[Qwen 1.7B](https://huggingface.co/Qwen/Qwen3-TTS-12Hz-1.7B-Base/tree/fd4b254389122332181a7c3db7f27e918eec64e3)|4.544 GB incl. tokenizer|~4.23 GiB equivalent before overhead. 8 GB plausible at batch one, measure growth|Allow ~8–11 GiB free. RTF unknown locally|Same packaging, greater staging and training risk|
|[VoxCPM2 2B](https://huggingface.co/openbmb/VoxCPM2/tree/7936080b41163874f38610f46f438e2c0757f9fd)|4.961 GB incl. .377 GB AudioVAE|~4.62 GiB equivalent, [official ~8 GB](https://voxcpm.readthedocs.io/en/latest/faq.html) unspecified idle/peak split. **Borderline**|Allow ~9–12 GiB free. Close renderers. RTF unknown locally|[~20 GB LoRA, ~40 GB full](https://voxcpm.readthedocs.io/en/latest/finetuning/finetune.html). Windows optimize=False first, then WSL2|
|[Nano 100M ONNX](https://huggingface.co/OpenMOSS-Team/MOSS-TTS-Nano-100M-ONNX/tree/1a901c370ea95b087bb36ed0b6e227c51c9801ef) and [codec](https://huggingface.co/OpenMOSS-Team/MOSS-Audio-Tokenizer-Nano-ONNX/tree/ceff0d0749bfb3fa2d61149794ec6feef0d1e1ae)|.673 + .091 GB|CPU provider by design, zero dedicated CUDA allocation expected idle and peak|Allow ~2–4 GiB free, test realtime. Unknown local RTF|[Training guide](https://github.com/OpenMOSS/MOSS-TTS-Nano/tree/main/finetuning) reports ~3.23 GiB process peak at BF16, batch 1, accumulation 1, length 1024. Verify locally in Torch, then re-export. Windows CPU first|
|[Pocket ~100M English](https://github.com/kyutai-labs/pocket-tts/blob/main/pocket_tts/config/english_2026-10.yaml)|.219 GB principal file plus tokenizer and runtime|Choose CPU, zero CUDA expected idle and peak|Allow ~2–4 GiB free. Unknown local RTF|Use CPU wheels or validated binary. No supported local tuning budget|

Actual residence can be higher or lower with casting, memory maps, duplicate allocations, graph capture or offload. Framework installs and cached wheels are extra. Do not add both Qwen tokenizer copies to a single install if already bundled. Count staging, rollback, all required files and working disk before download.

**Speed context.** [Independent DGX Spark tests](https://github.com/jlacroix82/qwen3-tts-dgx-spark-independent-test/blob/master/docs/RESULTS.md) report ~80 s startup and .40–.41 warm RTF on optimized 0.6B streaming, ~40 s and .73–.75 for 1.7B clone. Different modes, compiled graphs and unified memory make this unsuitable as a laptop forecast. [Vox FAQ](https://voxcpm.readthedocs.io/en/latest/faq.html) uses RTX 4090, compile and ten steps for ~.30. [Pocket](https://huggingface.co/kyutai/pocket-tts) claims ~6× real time on M4. [Nano](https://github.com/OpenMOSS/MOSS-TTS-Nano) describes CPU realtime. No reliable exact Windows cold/warm numbers. For planning, RTF .5/1/2 would make 45 seconds take 22.5/45/90 seconds plus loading, queue and export. These are scenarios only.

## How to qualify a configuration

1. Native Windows x64, fresh isolated 3.12 environment per backend, matching CUDA-enabled torch/audio pair. Validate versions and execute a small synchronized GPU operation before claiming readiness. Qwen pins Transformers 4.57.3 versus Chatterbox 5.2.0, Pocket needs NumPy ≥2 versus legacy <2 on this Python. Check SoX, FFmpeg DLL needs and libass individually. Use eager or supported SDPA first. No mandatory FlashAttention build. [Vox FAQ](https://voxcpm.readthedocs.io/en/latest/faq.html) documents Windows Triton problems.
2. Prefer BF16 where model and kernels support it, FP16 as a separate candidate, FP32 for required stages and CPU controls. FP32 can double half-precision storage. Test INT8 then INT4 mainly on backbone if an audited path exists. Keep speaker encoder, codec and sensitive sampling in original precision initially. Log provider fallbacks. No assumed universal quantizer or speed gain.
3. Batch one, bound prompt length and output tokens, one loaded model, CPU alignment, optional denoiser off, no compile. Compare CPU offload only after a near miss. Watch paging on 16 GB. Test compilation separately including cold capture and extra memory. Never run video GPU encoders concurrently during sizing. Worker exit gives a clean allocation boundary.
4. [WSL2](https://docs.nvidia.com/cuda/wsl-user-guide/) as secondary Linux environment for unsupported dependencies. Use host NVIDIA driver, avoid installing Linux display driver. Keep environments in guest filesystem, test memory cap, path mapping and local transport. It cannot increase physical VRAM. If neither fits, retain smaller model. Consider an approved larger GPU only for an already demonstrated gain or justified adaptation.

~~~powershell
nvidia-smi --query-gpu=name,driver_version,memory.total,memory.used --format=csv
venv\Scripts\python.exe -B -m pip check
venv\Scripts\python.exe -B -c "import torch as t; print(t.__version__,t.version.cuda,t.cuda.get_arch_list(),t.cuda.get_device_capability()); print((t.ones(8,device='cuda')*2).sum().item()); t.cuda.synchronize()"
~~~

The arithmetic smoke test returned 16.0 and synchronized successfully. Torch also returned true for is_bf16_supported(). See [measurement procedure](04_BENCHMARKING_PLAN.md) and [native parity](17_RUST_NATIVE_INFERENCE.md).
