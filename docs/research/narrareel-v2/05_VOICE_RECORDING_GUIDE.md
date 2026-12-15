# 05 · Record the way you explain things to a friend

## Start with two minutes

Use a quiet furnished room, fan and laptop exhaust away from the mic. Pick one clean, consistent cardioid USB or XLR mic and stand, or a phone with unprocessed lossless capture. Avoid Bluetooth, conferencing modes and automatic enhancement. Start 15–20 cm away, slightly off axis, with a pop screen. Mark position. Record 5 s of room tone separately, check a loud sentence and listen on headphones for reflections, buzz, pumping, pops and clipped peaks. Aim for ordinary peaks around −12 to −6 dBFS as a starting point. Keep gain fixed. See [Shure recording technique](https://www.shure.com/damfiles/default/global/documents/publications/en/performance-production/microphone_techniques_for_recording_english.pdf-bb0469316afdb6118691d2f3f5e3ff01.pdf).

Capture mono PCM WAV at 48 kHz 24-bit if available. Honest 44.1/48 kHz 16-bit is fine. Do not upsample a lossy original in hopes of recovering detail. Store the untouched master outside the checkout and sync folders. Make separate derived clips with short handles, no clipped consonants or gate on breathing. Listen before using noise reduction, normalize only a copy. Save exact spoken transcripts including repetitions, numbers as spoken, and natural changes between scripts. Keep one microphone across comparisons.

### Session R · reference bank only

Talk to one person. Use these as cues. Say contractions, names and acronyms as you normally would. Record what actually came out. Speak first and transcribe afterwards if reading changes delivery.

* **0–30 s, everyday.** “I was about to close the laptop, and then I noticed one small thing. The preview was fine. It was the exported file that sounded different.” Pause. Explain to a friend what you checked next.
* **30–55 s, technical.** “I usually keep the API running in a separate terminal. That way I can change the interface without waiting for the model to load again.” Add your own reason.
* **55–75 s, demo.** “Watch the last word here. I’ll move this marker back a little and play the same section again.” Describe the difference without selling it.
* **75–90 s, pleased.** “Oh, that worked. I honestly thought I’d have to record the whole thing again.” Smile only if natural.
* **90–105 s, calm or serious.** “The first result looked convincing. I still wanted to check it against the original before sharing it.”
* **105–120 s, natural switch.** “आज थोड़ा time मिला, तो मैंने पुराना वाला build फिर से चलाया। This one feels much closer.” Substitute your own phrasing. Keep this separate from the English anchor.

Record a few complete sentences per block. Cut 3–5 complete **8–12 s** clips spanning everyday A/B, technical, restrained excitement and optionally Hindi. Check the first six seconds in isolation. Legacy Original splits prompt roles at six and ten seconds ([audit](01_REPOSITORY_AUDIT.md)). Avoid a greeting, rehearsed energy or throat clearing at the start. Compare the current reference with new A and B before training.

## More time buys different evidence

|Clean material|Use|When to stop|
|---|---|---|
|30 s|One ordinary explanation, two independent crops. Basic zero-shot. [Qwen](https://github.com/QwenLM/Qwen3-TTS) demonstrates 3 s, but legacy rejects <8 s.|Sufficient to debug enrollment|
|2 min|Default bank above, select one matched take per request. Few-shot selection, no training.|Stop if listeners recognize it across styles|
|10 min|Separate adaptation pilot A1. Collect 5–15 s clips of spontaneous speech and carefully transcribed explanations. Cover dates, versions, consonant clusters, Indian places, questions and corrections.|Try a small subset only after a persistent identity gap|
|30 min|A2, balanced daily conversation, code explanations, demos and quieter narration, two sessions, matched mic.|Compare adapter using nested 10 vs 30 min on development only|
|60 min|A3, add missing sounds, subtle emotional range and another day. Consider broader SFT only if justified.|Stop when listener gain is below pilot repeatability or clarity, accent or flexibility falls|

These are experiment budgets, not validated universal thresholds. More data aids selection and adaptation. The current app truncates long prompts. [Vox training guidance](https://voxcpm.readthedocs.io/en/latest/finetuning/finetune.html) suggests 5–50 clips for speaker LoRA, 50–500 for style and 3–30 s per clip. A short LoRA pilot may be enough. Full fine-tuning needs its own learning curve. Do not start from scratch.

## Separation, adaptation and private retention

* R conditions generation. A trains only. D is disjoint development used to select settings and training stops. E is a later sealed session of real reads for [evaluation](04_BENCHMARKING_PLAN.md). Do not split adjacent fragments from a common recording across sets. Store session IDs, raw/normalized script hashes, recording hashes, time ranges, split, environment and consent scope privately. Review near-duplicate phrases manually.
* On D, test zero-shot with multiple takes and matched transcript before training. If identity misses survive but timing and words are good, compare the preferred base to one low-rank adapter with fixed data and held-out validation. Freeze codec and speaker path initially where recipe allows. Stop on drift, read-through, memorized training phrases or weaker code-switching. A different backend merely to obtain LoRA resets the comparison. No unauthorized off-device training.
* If only emotion fails, try a matched reference or the actual human delivery, then a conversion control. If only terms fail, fix the lexicon. If friends prefer the unprocessed read, keep it. Store profile, derived prompt states and adapters by model digest under a user-private root with explicit deletion and no automatic export. See [profile contract](07_SYSTEM_ARCHITECTURE.md).
