# 11 · Narration to finished video

Use PCM audio as the clock. Preserve [existing audio reuse](../../../narrareel/pipeline/make.py) but require a matching authorized content digest before rerender. No Node, video renderer or heavy alignment dependency in the inference worker.

## Handoff v1

Keep current voice.wav, voice.mp3, captions.srt and words.json. Add optional lossless FLAC, captions.vtt, segments.json, spoken-to-display mapping and a final manifest. Example only.

~~~json
{
  "schema":1,"job_id":"demo","sample_rate_hz":48000,"samples":2163840,
  "duration_s":45.08,"requested_s":45,"target_met":true,
  "audio":"voice.wav","words":"words.json","captions":["captions.srt","captions.vtt"],
  "segments":[{"id":"hook","start_sample":0,"end_sample":192000,"cue":"open"}],
  "settings":{"voice_id":"owner","model_revision":"demo","style":"conversation"},
  "timing":"mixed","warnings":["Review estimated words"]
}
~~~

Illustration shows only the first cue. Actual manifests include every segment, digests, format and size of each file, resolved DSP and seed policy without references or grant details. Use relative paths inside approved export bundles and resolve to local paths in client replies. Publish manifest last.

1. For 45 seconds estimate a word budget from measured everyday rate after reserving breaths. Write a short hook, a problem, two demo actions and a result. Give each a stable ID. Check acronyms and dates. Preview text length with [duration planner](../../../narrareel/script/duration.py).
2. Generate once and inspect actual samples. 2,163,840 / 48,000 = 45.08 s. At 30 fps use ceil(duration × fps) = 1,353 frames. A legacy pass at ±2% can still exceed an exact 1,350-frame slot. In strict mode request a shorter phrase or trim approved trailing room tone only. Never cut speech to satisfy a flag.
3. Use native timestamps when available. Otherwise map local ASR back to the known spoken text. [faster-whisper](https://github.com/SYSTRAN/faster-whisper) can supply word times. For difficult cases test optional [WhisperX](https://github.com/m-bain/whisperX) phoneme alignment with licensed language-specific models. Numbers, unsupported characters and language switches need review. Explicitly mark interpolation as estimated. Preserve display tokens for “₹” and product names by taking the span of their spoken expansions.
4. Apply all tempo and trim offsets before finalizing timestamps. Use absolute sample boundaries, start inclusive and end exclusive. Round once to milliseconds and once from source to frames. Share one rounded boundary between adjacent visual cuts. Check monotonicity, overlaps, final bounds, Hindi fonts, grapheme clusters, reading speed and safe areas. SRT uses comma milliseconds, WebVTT requires its header and dot milliseconds. Keep [ASS](../../../narrareel/captions/ass.py) for styled burn-in.
5. Render against the WAV. Verify start, middle and end against muxed audio after codec delay. No aligning against background music or MP3 when a WAV exists. Change caption colors or B-roll without synthesis.

## Consumer examples

TypeScript mapping for [Remotion Caption](https://www.remotion.dev/docs/captions/caption). Preserve leading spaces for [caption grouping](https://www.remotion.dev/docs/captions/create-tiktok-style-captions). Serve allowlisted assets under the composition's local public root. Use [Audio from @remotion/media](https://www.remotion.dev/docs/media/audio) and [calculateMetadata](https://www.remotion.dev/docs/dynamic-metadata). Check Remotion terms before bundling. Never perform generation from a frame component.

~~~ts
const durationInFrames = Math.ceil(manifest.samples * fps / manifest.sample_rate_hz)
const captions = words.map((w, i) => ({
  text: (i ? " " : "") + w.text,
  startMs: Math.round(w.start * 1000),
  endMs: Math.round(w.end * 1000),
  timestampMs: null, confidence: null
}))
~~~

Python can load the same JSON and use [FFmpeg](https://ffmpeg.org/ffmpeg.html) with fixed arguments. Run in a fresh export directory with a visual track already rendered to the manifest length. Example replaces the visual track's audio, keeps a separate SRT sidecar and fails on existing output.

~~~python
import subprocess
subprocess.run(["ffmpeg","-nostdin","-n","-i","visual.mp4","-i","voice.wav",
                "-map","0:v:0","-map","1:a:0","-c:v","copy","-c:a","aac",
                "-movflags","+faststart","final.mp4"],check=True)
subprocess.run(["ffprobe","-v","error","-show_entries","stream=index,start_time,duration",
                "-of","json","final.mp4"],check=True)
~~~

Check stream start and end against the manifest with frame and codec tolerance. Reject missing streams, stale digests, clipped final words or duplicated program audio. [Acceptance tests](14_ACCEPTANCE_CRITERIA.md) include a manually aligned holdout.
