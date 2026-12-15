# 04 · Can friends recognize the speaker?

**Status.** Protocol ready for an authorized private trial. No new voice synthesis, training, listener ratings, personal identity metrics or candidate speed tests completed. The six-cell pilot was smoke-tested in a temporary directory with a synthetic tone replacing Chatterbox and model loading blocked. All six WAV exports completed. That verifies orchestration only. Only [metadata](01_REPOSITORY_AUDIT.md) and [synthetic probes](21_PERFORMANCE_OPTIMIZATION.md) were measured. No approved matched ground-truth set was identified. Do not score from old projects alone.

## Fixed evaluation corpus E

Each numbered line is a display script. Record two genuine reads on separate occasions, one as the target and one for real-to-real variation. Keep a separate real introduction as identity anchor. Freeze readings, pronunciations and scripts before revealing candidate names. Use separate development D prompts on the same topics, never these sentences for tuning.

1. **Casual.** I thought I'd lost the file. Turns out I'd saved it in the other folder, right next to the first one.
2. **Technical.** The server keeps the model in memory. When a new request comes in, it only has to prepare the text and generate the next clip.
3. **Reel.** Here's what I changed this weekend. I can fix one line in a video without recording the whole thing again.
4. **Short.** Can you hear the gap after that word? I moved the cut by three frames. Listen again.
5. **Demo.** Open the project, select the second clip and press Preview. The waveform should line up with the cursor.
6. **Restrained pleasure.** Okay, that's the first time it's worked on battery. I'm quite happy with that.
7. **Story.** It was nearly dark when we got to Pune. The tea shop was still open, so we sat down for a while.
8. **Terms.** The REST API sends JSON over HTTP. Run npm install, then check GitHub Actions, PostgreSQL, CUDA, C++ and Python 3.12. The 8 GB version costs ₹1,24,999. Transfer 2.5 MB at 10 Mbps.
9. **Names.** Aditi called Shreyas in Bengaluru. They took the train from Prayagraj to Varanasi and met Ritu near the station.
10. **Mixed.** पहले preview देख लेते हैं। अगर audio ठीक है, तो I'll push the fix tonight. Repeat as a separate Roman-script condition with “Pehle preview dekh lete hain. Agar audio theek hai, toh I'll push the fix tonight.” Also record a Hindi-only control, “पहले आवाज़ सुन लेते हैं। फिर तय करेंगे कि क्या बदलना है।”
11. **Continuity.** Use the six paragraphs below in order, as one request. Verify actual audio exceeds 120 s for every compared run. If it falls short, add the same new paragraph to **all** versions before locking E. Never pad or repeat.
12. **Nuance.** I was sure we'd fixed it. Then the last test failed. At least now we know where to look.

### E11 · One small delay

On Monday I tried to record a short walkthrough before breakfast. I had a clean desktop, a working build, and about twenty minutes before my first call. The plan was simple. I'd open a project, change the title, play the preview and show you the result. I didn't expect the preview to be the difficult part.

The first time I pressed play, everything looked fine. The second time, the little blue line moved before I heard anything. It was only a fraction of a second. I probably wouldn't have noticed it if I hadn't been pointing at that particular word with the mouse. Once I saw it, though, I couldn't ignore it.

So I opened the recording in another player. The sound and the picture were still slightly apart. I put on headphones, switched off Bluetooth, and tried the laptop speakers as well. Exactly the same thing happened each time. That was useful, because it meant I could stop changing settings on the laptop and start looking at the file.

Here's the part I found interesting. The audio was the right length. The video was the right length too. But the first caption was starting at zero, and I don't start speaking the moment I hit record. I usually take a small breath first. We'd removed it from the preview and kept it in the exported file.

I changed one line and ran the export again. This time I watched the cursor at the beginning, somewhere in the middle, and right at the end. Then I sent the clip to a friend without telling him what I'd changed. He asked me why I'd sent him the same video twice. Fair enough. It was a fairly small change.

That evening I recorded the walkthrough again. I left the pause in, kept the first take, and made a note to check the sound before I started cutting the next video. It took a little longer than twenty minutes in the end. But if you try the preview now, you should hear each word just as the line reaches it.

## Pilot and executable baseline

Start with a development line such as “I changed the build last night. Could you play that part again?” Run only after owner approval, with an existing authorized profile and cached Original. From repo root save this block as a private file outside Git and run with the checkout interpreter, passing the profile slug and a new private output directory. It reads the existing profile, isolates settings/calibration and uses the existing Hub cache offline. No target, no cache, CPU alignment disabled. It writes private generated samples. No production patch is required.

~~~python
# PowerShell: $env:PYTHONPATH=(Get-Location).Path
# venv\Scripts\python.exe -B "$HOME\private_pilot.py" authorized-slug "$HOME\nr-pilot-01"
import os, sys, time, json, pathlib, random
from narrareel import config, model_store
from narrareel.voices import get_profile
from narrareel.models import VoiceSelection
from narrareel.pipeline.speak import speak
root = pathlib.Path(sys.argv[2]).resolve()
if root.is_relative_to(pathlib.Path.cwd().resolve()):
    raise SystemExit("Use a private path outside the checkout")
vid = sys.argv[1]
if not get_profile(vid).consent.accepted:
    raise SystemExit("Consent missing")
data = config.data_dir().resolve()
hub = model_store.hub_cache().resolve()
root.mkdir(parents=True, exist_ok=False)
os.environ.update(NARRAREEL_HOME=str(root), NARRAREEL_MODEL_DIR=str(data),
                  NARRAREEL_CLONE_MODEL="original", NARRAREEL_DEVICE="cuda",
                  HF_HUB_OFFLINE="1", HF_HUB_CACHE=str(hub), NARRAREEL_LUFS="-14")
# Keep the existing read-only profile resolution but redirect the calibration cache.
from unittest.mock import patch
cache_path = root / "cache"
cache_path.mkdir()
patch.object(config, "cache_dir", return_value=cache_path).start()
import torch
script = "I changed the build last night. Could you play that part again?"
cells = [(e,dsp) for e in (.85,.5,1/3) for dsp in (True,False)]
random.Random(71).shuffle(cells)
for i,(e,dsp) in enumerate(cells):
    path = root / f"cell-{i}"
    torch.cuda.synchronize()
    torch.cuda.reset_peak_memory_stats()
    t = time.perf_counter()
    r = speak(script, VoiceSelection.parse("chatterbox:"+vid,energy=e), path,
              cache=False, timing="estimated", energy_processing=dsp)
    torch.cuda.synchronize()
    wall = time.perf_counter()-t
    print(json.dumps(dict(cell=i,energy=e,dsp=dsp,seconds=r.duration,wall=wall,
          rtf=wall/r.duration,peak=torch.cuda.max_memory_allocated(),
          reserved=torch.cuda.max_memory_reserved(),first=(i==0))))
~~~

Run in a clean shell without imported Hub modules. Confirm [calibration path](../../../narrareel/script/duration.py) is private before use. Energy 1/3 yields exactly .5/.5 on Original. All six cells still include final loudnorm and Perth. The first includes load. Compare within-energy bypass pairs and between-energy bypass versions. This pilot couples CFG and exaggeration. Follow up independently varying each with the other fixed using direct engine calls, then compare fixed generated PCM with and without loudnorm, MP3 and platform re-encode. No causal conclusion from changing several variables together.

## First challenger, after approval only

For either [Qwen Base model](https://github.com/QwenLM/Qwen3-TTS), use a separate approved qwen-tts environment and an already verified full snapshot. From a private directory run the following saved script as `python qwen_trial.py SNAPSHOT ref.wav ref.txt D.txt new-output`. Use a short development paragraph in D.txt. CUDA eager mode avoids requiring a third-party FlashAttention build. This proposed diagnostic has not been run. Compare raw output to raw legacy, never directly to the mastered listening copies.

~~~python
import os, sys, time, json
from pathlib import Path
os.environ["HF_HUB_OFFLINE"] = "1"
import torch, soundfile as sf
from qwen_tts import Qwen3TTSModel
model_dir, ref, transcript, script, out = map(Path, sys.argv[1:])
if not model_dir.is_dir() or not ref.is_file():
    raise SystemExit("Missing local assets")
out.mkdir(exist_ok=False)
def stamp():
    torch.cuda.synchronize()
    return time.perf_counter()
torch.cuda.reset_peak_memory_stats()
t0 = stamp()
model = Qwen3TTSModel.from_pretrained(str(model_dir.resolve()),
    device_map="cuda:0", dtype=torch.bfloat16, attn_implementation="eager")
t1 = stamp()
prompt = model.create_voice_clone_prompt(ref_audio=str(ref.resolve()),
    ref_text=transcript.read_text(encoding="utf-8-sig").strip(), x_vector_only_mode=False)
t2 = stamp()
print(json.dumps(dict(load_s=t1-t0, prompt_s=t2-t1,
    peak_load_prompt=torch.cuda.max_memory_allocated())))
text = script.read_text(encoding="utf-8-sig").strip()
for seed in (17,41,73):
    torch.manual_seed(seed)
    torch.cuda.reset_peak_memory_stats()
    start = stamp()
    wavs, sr = model.generate_voice_clone(text=text, language="English",
                                         voice_clone_prompt=prompt)
    elapsed = stamp()-start
    seconds = len(wavs[0])/sr
    sf.write(out/f"{seed}.wav", wavs[0], sr, subtype="FLOAT")
    print(json.dumps(dict(seed=seed, seconds=seconds, rtf=elapsed/seconds,
        peak=torch.cuda.max_memory_allocated(), reserved=torch.cuda.max_memory_reserved())))
~~~

For [VoxCPM2](https://github.com/OpenBMB/VoxCPM) load the reviewed local folder with optimize=False and load_denoiser=False. Use model.generate with reference_wav_path, prompt_wav_path set to that same clip, prompt_text, text and seed. Compare reference-only as a separate arm. For [MOSS](https://github.com/OpenMOSS/MOSS-TTS-Nano) start with infer_onnx.py --execution-provider cpu --prompt-audio-path ref.wav --text "..." using pre-staged assets in its isolated directory. For [Pocket](https://kyutai-labs.github.io/pocket-tts/) use the authorized cloning model and get_state_for_audio_prompt once before generate_audio. Verify installed signatures for the pinned revision and deny network. All arms write raw private WAVs under distinct trial IDs before level matching.

## Confirmation experiment

1. Split [R/A/D/E](05_VOICE_RECORDING_GUIDE.md) by session and script. Choose on D only. Keep both historical Hype and best tuned legacy as controls. Vary reference first, then segmentation, then model. Match clips, transcripts, textual intent and postprocessing. For the pure model arm use dry output with level-matching only. For product tests apply the same approved mastering. Compare prompt-only and native enhancements separately. Test 3/8/12 s where supported. Report unsupported cells explicitly.
2. Use three fixed seed labels (17, 41, 73) where supported. Existing adapter reseeds from profile, so changing global seed is insufficient. Later use isolated profile copies with seed changed, same WAV and cache disabled. Never edit the original. Record failures and first attempts. No cherry-picking. Do not force unsupported Hindi into English scores. Score E10 separately, require Hindi-specific approval to advertise.
3. Record each run as JSONL with trial, split, script and reference digests, engine and revision, runtime lock, seed support, dtype, token settings, context, preprocessing, DSP, timings source, duration, latency, peaks, errors and artifact hashes. Synchronize CUDA around measured sections. Fresh process with local files for cold, same process new text for warm, separate cached replay. Record load, prompt build, first actual chunk if streamed, waveform complete, export complete. RTF = synthesis seconds / output seconds, lower is better. Also report full job RTF. Poll device memory and process-tree private bytes during load and generation. Torch peaks omit non-Torch allocations. Repeat after a long run to catch leaks.
4. A non-rating coordinator strips metadata, assigns random filenames, level-matches by constant gain to the quietest safe common loudness, preserves pauses and hides the key. Use headphones, fixed volume, balanced A/B order and rotated subsets. Include hidden real reads, repeated pairs and a consented different voice where available. Start with 5–8 familiar listeners as a pilot, then size confirmation from paired variance. Keep the owner's ratings separate. Get permission before any sharing. No public upload.
5. Ask “Which sounds more like the person you know?” with tie allowed. In reference matching give real X of different words and two same-text candidates. For classic ABX discrimination give A and B then X randomly identical to A or B. This tests detectability, not preference. Collect separate 1–5 identity, naturalness, accent, emotion fit and pronunciation ratings, with 1 clearly wrong, 3 plausible but different, 5 very close. Ask where it changed. Rate start/middle/end plus full E11 continuity. Use short sessions and an Indian English listener for names. [ITU terminology](https://www.itu.int/ITU-T/recommendations/rec.aspx?rec=P.800.1) guides reporting. This is a custom panel.
6. [ECAPA](https://huggingface.co/speechbrain/spkrec-ecapa-voxceleb) cosine against held-out real anchor centroid, optionally WavLM as independent check. Use each verifier's required rate, fixed speech windows and L2 normalization. Compare real-real, real-different and generated-real distributions. Measure ASR WER = (substitutions + insertions + deletions)/reference words and CER analogously, with raw and frozen spoken-form normalization. Manually score entities, invented words, breaths and repetitions. Score ASR on real reads to reveal accent bias. Compare voiced median F0, 10–90% semitone span, clause contours, articulation rate, pause frequency/length and energy envelope against real takes. Inspect octave errors. No automatic identity cutoff.

## Scoring and inference

|Dimension|Weight|Input|
|---|---:|---|
|Identity|30|Familiar listener similarity MOS|
|Naturalness|20|Human MOS|
|Emotion|15|Human fit to intended subtlety|
|Indian English accent|10|Human match to real reads|
|Pronunciation|8|Reviewed intelligibility and named-term MOS|
|Long form|7|Human E11 continuity rating|
|Efficiency|5|Pilot-fixed rubric for warm RTF, peak memory and cold wait|
|Integration|5|Clean install, offline replay, supported cancellation, redistributable dependencies and maintenance evidence|

Map 1–5 means to (mean−1)/4. Efficiency uses the mean of three clipped linear utilities between preferred and unacceptable pilot anchors, frozen before E. Integration gives one fifth per demonstrated item. Sum weight × utility. No composite until all inputs exist. Gate legal, consent, security and minimum hardware independently. Macro-average by script and listener after averaging seeds. Report missing and failed cases separately. Estimate paired preference as wins plus half ties over all pairs. Resample listeners and scripts as clusters with replacement, preserving pairs and seeds, 10,000 draws and a recorded seed. Report 95% interval, individual votes and sensitivity leaving one friend out. Preselect one finalist on D. Require confirmation against both controls and no material loss on accent or intelligibility under [predeclared criteria](14_ACCEPTANCE_CRITERIA.md). If uncertain, retain baseline.
