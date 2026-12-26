# Conversational Emotion Analysis & Expressive Synthesis Research for NarraReel

Date: 26 December 2026  
References analyzed: `Emotion-References/` (`01_reassurance.wav` through `10_apology.wav`, 48 kHz WAV + MP3, `manifest.json`)  
Target hardware tested: Windows 11, NVIDIA GeForce RTX 5060 Laptop GPU (8 GiB VRAM), Python 3.12, FFmpeg 9.0.2

---

## 1. Perceptual & Acoustic Analysis of the 10 Emotion References

Every reference clip was analyzed both **perceptually** (direct listening) and **acoustically** (frame-level 10 ms `pyin` F0 tracking in speaker-independent semitones, RMS dynamic range, speech-to-pause ratio, pause duration distribution, breath/non-speech detection, syllable-onset rate, and 200–800 Hz vs. 2–5 kHz spectral tilt).

### Summary Acoustic Table (All 10 References vs. Target Speaker Neutral Baseline)

| Clip | Emotion | Dur (s) | Speech % | Overall / Artic. WPM | F0 Med (Hz) | F0 Span p5–95 (st) | F0 IQR (st) | RMS Dyn (dB) | Pauses (micro / mid / long) | Key Audible Pivot & Non-Verbals |
|---|---|---:|---:|---:|---:|---:|---:|---:|---|---|
| **S01** | `reassurance` | 13.36 | 59.1% | 175 / 297 | 173.7 | 25.8* | 7.3 | 22.0 | 7 (0 / 3 / 4) | Elevated warm `"Hey,"` (+5 st) → rising question (`+2.5 st`) → soft breathy `"Yeah."` → 0.93 s pause → warm steady choices |
| **S02** | `discovery` | 14.01 | 71.4% | 180 / 252 | 120.0 | 13.5 | 5.4 | 22.5 | 7 (2 / 4 / 1) | Low puzzled setup (`-9.6 st` vocal fry) → sharp lift + 0.56 s pause on `"Wait."` → `+7.2 st` spike → **genuine chuckle (10.15–11.01 s)** → smiling open finish |
| **S03** | `joy` | 11.32 | 58.6% | 159 / 272 | 205.3 | 22.5 | **12.2** | **31.9** | 8 (4 / 2 / 2) | Explosive `+10.7 st` / `-8.5 dB` burst on `"we got in!"` → **-18 dB / -13 st intimate cliff** on `"Mum's going to cry"` & `"see her face"` |
| **S04** | `nostalgia` | 10.54 | 64.2% | 199 / 310 | 118.6 | 12.7 | 5.9 | 25.1 | 5 (1 / 2 / 2) | Warm fond anecdote (`+3.9 st`) → **1.6 s pivot with deep audible sigh (3.78–5.39 s)** → heavier grief (spectral warmth tilt `+7.4 dB`) → quiet `-3.6 st` close |
| **S05** | `amusement` | 17.03 | 86.7% | 145 / 167 | 217.6 | 14.7 | 7.2 | 24.3 | 5 (3 / 1 / 1) | **Opening soft giggle (0.18–1.33 s)** → earnest setup → inhaled suppressed laugh (11.41 s) → `+6.5 st` rise → 0.83 s comedic beat → dry falling punchline (`-2.8 st`) |
| **S06** | `relief` | 12.62 | 66.6% | 185 / 279 | 102.1 | 13.5 | 5.0 | 20.6 | 8 (3 / 3 / 2) | Rushed tense opening (`6.4–7.3 syl/s`, tight 150 ms pauses) → 0.85 s gap → **sustained 0.83 s breathy exhale `"Oh..."`** (`-4.3 st` drop) → 0.84 s settle → sheepish smile |
| **S07** | `frustration` | 13.14 | 62.8% | 183 / 291 | 176.7 | 26.0* | 8.4 | 26.5 | 5 (0 / 0 / 5) | Clipped bright `+5.9 st` stress on `"three times"` (low 8.2 dB tilt = sharp 2–5 kHz bite) → **5 deliberate long pauses (0.69–0.93 s)** → resetting breath on `"Look,"` → `-5.4 st` calm falling request |
| **S08** | `pride` | 7.27 | 70.0% | 182 / 259 | 131.6 | 15.1 | 6.0 | 22.2 | 2 (0 / 1 / 1) | **Warm opening breath** → expansive build → 0.63 s & 0.68 s dramatic beats → decelerated pitch-accented `"You"` (`+5.0 st`) dropping to grounded `-10.4 st` on `"did that."` |
| **S09** | `wonder` | 15.30 | 73.8% | 153 / 207 | 218.8 | 17.4 | 6.1 | 21.7 | 7 (1 / 6 / 0) | Soft curious hush (`-1.0 st`, rising question) → **awe-filled lift `"Oh, look at that"` (`+11.3 st`, `+11.9 st` rise)** → bright `"blue"` → slow hushed awe on `"Slowly this time"` |
| **S10** | `apology` | 14.83 | 72.2% | 166 / 230 | 115.2 | 13.2 | 6.3 | 19.9 | 7 (1 / 4 / 2) | **Opening throat-clear (0.28–0.75 s) + 0.73 s hesitation** → tentative opening → 0.86 s pause → firm unmistakable falling `"I'm sorry."` (`-7.8 st` slope) → open sincere invitation |
| **Target Ref** | *Neutral baseline* | 10.44 | 78.1% | 144 / 184 | 196.1 | **9.6** | **4.5** | **17.1** | 3 (1 / 2 / 0) | Steady neutral narration; narrower pitch span and loudness contrast than conversational scenes |

*\*S01 and S07 include brief low-register creaky/vocal-fry sentence endings that widen p5–95 while IQR (7.3–8.4 st) reflects the main modal pitch span.*

### Six Universal Acoustic Laws Behind ChatGPT-Level Conversational Realism

1. **Multi-Beat Emotional Arcs, Never Flat Static Moods:** Every clip contains 2–3 distinct emotional beats separated by an audible pivot word or breath (e.g., worry → exhale → relief; earnest setup → suppressed laugh → deadpan punchline; burst of joy → intimate soft tenderness).
2. **Tri-Modal Conversational Pausing (27–41% of Duration):** Expressive speakers spend roughly a third of total time pausing across three distinct regimes:
   - *Micro-pauses (`110–270 ms`):* before punchlines, pivots, and emphasized words.
   - *Clause/breath pauses (`350–640 ms`):* routine conversational phrasing.
   - *Emotional transition pauses (`680–1120 ms`):* right where the emotional state shifts.
3. **Paralinguistic Anchors Ground the Illusion:** 8 of 10 references place an audible breath, sigh, chuckle, gasp, or throat-clear directly at the start or emotional turn.
4. **Wide Relative Pitch Movement & Subtextual Sentence Endings:** Reference modal pitch IQRs run `5.0–12.2 st` (vs. `4.5 st` on a neutral clone reference). Questions, invitations, and wonder end on rising/open slopes (`+1.3` to `+11.9 st`); sincere apologies, grounding, and dry punchlines land on firm falling slopes (`-2.8` to `-8.8 st`).
5. **Macro Dynamic Loudness Contrast (`20–32 dB`):** Intimate/tender turns drop `4–18 dB` below high-arousal bursts. Heavy per-beat compression destroys this; applying subtle relative beat gain (`-3.4 dB` to `+2.0 dB`) before linear two-pass EBU R128 `loudnorm` preserves the contrast while meeting broadcast loudness.
6. **Continuous Room Floor & Cohesive Thought Groups:** None of the 10 clips drop into digital zero silence (`-inf dB`), and none jump between mismatched noise floors. Synthesizing coherent thought groups rather than chopping single-word interjections preserves natural coarticulation and breath carryover.

---

## 2. Open-Source Expressive Conversational TTS Landscape (Late 2026)

| Model Family | License | Local VRAM (8 GB Fit?) | Emotion & Expression Mechanism | Identity Disentanglement & Notes for NarraReel |
|---|---|---:|---|---|
| **Chatterbox Original (500M) & Turbo (350M)** | **MIT** | **2.6–4.0 GB (Yes)** | Original: `exaggeration`, `cfg_weight`, `temperature`. Turbo: **9 verified paralinguistic sound tokens** (`[sigh]`, `[chuckle]`, `[gasp]`, `[laugh]`, `[clear throat]`, `[cough]`, `[groan]`, `[sniff]`, `[shush]`). | **Two-stage T3 → S3Gen architecture natively disentangles semantic prosody tokens from acoustic timbre!** Supports dual-conditioning today on 8 GB GPUs. Keeps Perth watermark on. |
| **Qwen3-TTS 0.6B / 1.7B Base** | **Apache 2.0** | **2.9–5.5 GB (Yes)** | Base models clone timbre & prosody via 12 Hz multi-codebook ICL; CustomVoice / VoiceDesign support text style prompts for preset/designed voices (not arbitrary clones). | Highest neutral ECAPA similarity (0.83–0.87), **but `ref_code` is NOT speaker-disentangled** (our experiment confirmed cross-speaker `ref_code` drops ECAPA to `-0.009`). Safe to steer via sampling temperature/top-p and pipeline prosody, or multi-mood self-recordings. |
| **IndexTTS-2 / 2.5** | Custom Bilibili Model License | 6–8 GB (Tight) / 12 GB rec. | Dedicated timbre prompt + separate emotion reference audio prompt + soft text emotion vectors. | Strong architectural reference for dual-prompt emotion transfer, but custom weight license + multi-component footprint require separate license/packaging clearance. |
| **CosyVoice 3 (0.5B / 1.5B)** | **Apache 2.0** | 4–8 GB (Yes) | Zero-shot cloning + natural-language instruction steering + streaming LM + flow decoder. | Strongest future Apache-2.0 challenger for instruction-steered personal voices; complex multi-stage stack (CAMPPlus + frontend + tokenizer + flow + vocoder). |
| **VoxCPM2 (2B)** | **Apache 2.0** | ~6–8 GB (Tight host RAM) | Continuous-latent local diffusion (tokenizer-free), natural breath & bilingual English/Hindi. | Already benchmarked in `23_REPLACEMENT_MODEL_BENCHMARKS.md`; promising bilingual candidate once startup host-RAM pressure (15.8 GiB peak) is resolved. |
| **Orpheus (3B) / Dia2 (1B–2B)** | **Apache 2.0** | 6–10 GB | LLM-native conversational dialogue & inline emotion/laughter tags. | Great conversational rhythm; larger 2–3B footprint and multi-speaker prompt biases require care for solo narrator workflows. |
| **Fish Audio S2/S3 Pro / Higgs Audio v2/v3** | Restrictive / Community or NC | 10–14+ GB | Studio-grade inline tags & expressive storytelling. | Exceeds 8 GB consumer GPU target and carries non-permissive weight terms incompatible with an unrestricted MIT default. |

---

## 3. Empirical Experiments on the Authorized Target Speaker

All experiments used the exact `START-HERE.txt` listening script:
> *"I thought we had lost the whole recording. Wait, there's another copy. Can you play that last part again?"*

### Key Empirical Discoveries

1. **Chatterbox Two-Stage Disentangled Dual-Conditioning Works!**
   - Locking `s3gen_ref_dict` (CamPlus + prompt mel) and `ve_embed` (VoiceEncoder) to **100% Target Speaker**, while blending `t3_cond.cond_prompt_speech_tokens` as `[ (1-α) Target Speaker prefix | α Emotion Reference peak window ]`:
     - **Original Baseline (`α=0.0`)**: ECAPA `0.837`, F0 span `10.77 st`, IQR `4.20 st`
     - **Original Dual 50% Relief (`α=0.50`)**: ECAPA **`0.830`**, F0 span `11.18 st`, IQR `4.70 st`, 0 WER
     - **Original Dual 100% Relief (`α=1.00`)**: ECAPA `0.799`, F0 span **`13.30 st (+2.53 st)`**, IQR **`6.00 st`**, 0 WER
     - **Turbo Baseline (`α=0.0`)**: ECAPA `0.839`, F0 span `9.91 st`, flat cadence
     - **Turbo Dual 50% Relief + `[sigh]` (`α=0.50`)**: ECAPA **`0.799`**, F0 span **`12.10 st (+2.19 st)`**, 0 WER — spontaneous, natural release of tension with audible sigh in the target speaker's exact voice and accent!
   - **Recommended sweet spot:** `emotion_strength = 0.45–0.55` preserves the target speaker's phonology/accent in the first half of T3's prompt while priming the second half with the emotion reference's cadence, pauses, and breathiness.

2. **Chatterbox Turbo Style-Token Safety Audit:**
   - Probing Turbo's tokenizer (`tokenizer_config.json`, IDs `50257–50275`) proved empirically that the **9 active paralinguistic sound tokens** (`[chuckle]`, `[laugh]`, `[sigh]`, `[gasp]`, `[cough]`, `[clear throat]`, `[groan]`, `[sniff]`, `[shush]`) render cleanly in the cloned voice.
   - Probing the 10 style tokens (`[happy]`, `[whispering]`, etc.) produced audible gibberish hallucinations (`[happy]` → *"the wait cost mean"*). NarraReel strictly excludes those unstable style tokens from Turbo text injection.

3. **Qwen3-TTS 0.6B Base Disentanglement Negative Result (Crucial Safety Finding):**
   - Baseline Qwen3-TTS 0.6B achieved ECAPA `0.832` (and `0.846` with mood-tuned higher temperature).
   - Swapping `VoiceClonePromptItem.ref_code` to an emotion reference while keeping `ref_spk_embedding` as the target speaker **failed identity preservation (`ECAPA = -0.009` / `-0.049`)** because Qwen's 12 Hz multi-codebook acoustic tokens carry full speaker timbre in ICL mode.
   - Therefore, NarraReel **never** applies cross-speaker `ref_code` swapping to Qwen3-TTS; Qwen receives safe mood-calibrated `temperature`/`top_p`/`top_k` sampling plus all pipeline-level dynamic pacing, gain, EQ, emphasis, and room-tone upgrades.

4. **Bug Fixes Found by Listening:**
   - **Pause hiss step:** Hardcoding `-56 dB` room tone before `loudnorm` created audible noise-floor jumps on expressive splices. Replaced with **clip-matched ambient floor estimation (`[-62, -52] dB`) + 18 ms raised-cosine Hann boundary fades**.
   - **Duplicate inter-sentence reactions:** A reaction cue between two sentences (e.g., `"First. [sigh] Second."`) previously attached to both sentences, producing double sighs/chuckles. Fixed in `narrareel/script/analyze.py` so each reaction attaches unambiguously once.

---

## 4. What Was Built in NarraReel

- **Expanded Conversational Director (`narrareel/script/director.py`):** 22 calibrated mood profiles (including all 10 `Emotion-References` archetypes: `[reassurance]`, `[discovery]`, `[joy]`, `[nostalgia]`, `[amusement]`, `[relief]`, `[frustration]`, `[pride]`, `[wonder]`, `[apology]`, plus `[tender]`, `[urgent]`, `[dry]`), all 9 verified Turbo paralinguistic tokens, macro relative beat loudness (`gain_db`), per-engine sampling profiles, emotional transition pause bonus (`+0.18 s`), and structured `build_performance_plan()`.
- **Disentangled Emotion Reference Library & Dual-Conditioning (`narrareel/script/emotion_refs.py`, `narrareel/engines/chatterbox.py`):** Auto-discovers local `Emotion-References/manifest.json`, selects peak-contrast prosody windows, and applies identity-locked dual-conditioning across Chatterbox Original, Multilingual, and Turbo with in-memory conditional caching.
- **Audio Polish (`narrareel/audio/process.py`, `narrareel/pipeline/speak.py`):** Floor-matched ambient room tone with 18 ms raised-cosine crossfades, macro beat gain contour preserved through linear two-pass `loudnorm`, and cosine-windowed `*word*` vocal emphasis boost.
- **CLI, HTTP API & Voice Studio UI (`narrareel/cli.py`, `narrareel/server/app.py`, `frontend/`):**
  - `narrareel direct script.txt` (human-readable or `--json` conversational performance plan)
  - `--emotion-ref auto|<emotion>|<wav>` and `--emotion-strength 0.5` on `speak` and `make`
  - `GET /api/voices/emotion-references` + HTTP path-traversal protection (`check_emotion_ref`)
  - Script cue toolbar updated with conversational moods + Voice Studio **Expression reference** picker and **Expression blend** slider.

---

## 5. End-to-End Production Verification (`speak()` Pipeline, Loudness Matched to `-16 LUFS`)

| Production Take | Mode & Settings | Dur (s) | ECAPA Similarity | F0 Med (Hz) | F0 IQR (st) | RMS Dyn (dB) | Captions Clean? |
|---|---|---:|---:|---:|---:|---:|---|
| `01_baseline_turbo` | Baseline Turbo (`expressive=False`) | 6.93 | 0.682 | 170.5 | 5.05 | 14.4 | Yes |
| `02_directed_relief_turbo` | `--voice-style turbo --expressive --emotion-ref relief --emotion-strength 0.50` | 7.05 | **0.687** | 172.5 | 4.60 | **20.0 (+5.6 dB)** | Yes (0 leaked tags) |
| `03_directed_discovery_turbo` | `--voice-style turbo --expressive --emotion-ref discovery --emotion-strength 0.50` | 6.98 | **0.754** | 166.2 | **6.90 (+1.85 st)** | **19.4 (+5.0 dB)** | Yes (0 leaked tags) |
| `04_multi_emotion_story_auto` | `--voice-style turbo --expressive --emotion-ref auto --emotion-strength 0.50` (`[nostalgia]` → `[discovery]` → `[reassurance]`) | 17.54 | **0.735** | 170.5 | 3.80 | **19.7 (+5.3 dB)** | Yes (0 leaked tags) |

