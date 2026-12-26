"""Standalone isolated process. The wire is a JSON line followed by mono float32 PCM."""
import hashlib
import json
import os
import sys
from pathlib import Path


def main():
    wire = sys.stdout.buffer
    # Native dependencies can print even on successful imports. Keep stdout strictly framed.
    sys.stdout = sys.stderr
    os.environ.update(HF_HUB_OFFLINE="1", TRANSFORMERS_OFFLINE="1",
                      HF_HUB_DISABLE_TELEMETRY="1", TOKENIZERS_PARALLELISM="false")

    def reply(data, pcm=b""):
        wire.write(json.dumps(data).encode() + b"\n")
        wire.write(pcm)
        wire.flush()

    try:
        import numpy as np
        import torch
        from qwen_tts import Qwen3TTSModel
    except Exception as exc:
        reply({"error": f"Qwen runtime import failed ({type(exc).__name__}). Repair the isolated runtime."})
        return

    model = prompt = key = None
    torch.set_num_threads(4)
    for line in sys.stdin.buffer:
        try:
            req = json.loads(line)
            if model is None:
                if not torch.cuda.is_available() or not torch.cuda.is_bf16_supported():
                    reply({"error": "Qwen requires a working NVIDIA CUDA driver with BF16 support."})
                    return
                if torch.cuda.mem_get_info()[0] < 4096 * 1024**2:
                    reply({"error": "Qwen needs 4 GiB free VRAM. Close GPU apps and try again."})
                    return
                model = Qwen3TTSModel.from_pretrained(
                    sys.argv[1], device_map="cuda:0", dtype=torch.bfloat16, attn_implementation="sdpa"
                )
            if req.get("prepare"):
                reply({"ready": True})
                continue
            with torch.inference_mode():
                if key != req["key"]:
                    ref = Path(req["reference"])
                    if hashlib.sha256(ref.read_bytes()).hexdigest() != req["digest"]:
                        reply({"error": "Voice reference changed. Reload the profile."})
                        return
                    prompt = model.create_voice_clone_prompt(
                        ref_audio=str(ref), ref_text=req["transcript"] or None,
                        x_vector_only_mode=not req["transcript"],
                    )
                    key = req["key"]
                torch.manual_seed(req["seed"])
                cap = min(1500, max(360, len(req["text"].split()) * 12))
                gen_kwargs = {}
                for k in ("temperature", "top_p", "top_k"):
                    if k in req and req[k] is not None:
                        gen_kwargs[k] = req[k]
                waves, rate = model.generate_voice_clone(
                    text=req["text"], language="English", voice_clone_prompt=prompt,
                    max_new_tokens=cap, **gen_kwargs,
                )
                samples = np.asarray(waves[0], dtype="<f4").reshape(-1)
                if len(samples) / rate >= (cap - 1) / 12:
                    reply({"error": "Qwen reached its audio limit. Split this sentence into shorter lines."})
                    return
                reply({"rate": int(rate), "count": len(samples)}, samples.tobytes())
        except torch.cuda.OutOfMemoryError:
            reply({"error": "Qwen ran out of GPU memory. Close other GPU apps or choose Chatterbox."})
            return
        except Exception as exc:
            # Do not send third-party tracebacks, private paths or spoken text to clients.
            reply({"error": f"Qwen inference failed ({type(exc).__name__}). Check the runtime and profile."})
            return


if __name__ == "__main__":
    main()
