# 21 · Performance experiments and migration criteria

**Measured locally, 15 December 2026.** Python 3.12.16, NumPy 1.26.4, FFmpeg 9.0.2 full and [Safetensors 0.5.3](https://github.com/huggingface/safetensors/tree/v0.5.3). No cargo or rustc on PATH or default rustup toolchain. An installed Rust-backed library enabled a real comparison. No speech model or Rust service benchmark was run.

## CPU diagnostics

Wall time in ms, one warm-up then seven trials. Synthetic 10 s, 48 kHz mono sine with 200 ms gaps. Includes process creation for FFmpeg and CLI. Shared Windows laptop, uncontrolled power state. Rows overlap.

|Operation|Median (range)|Decision|
|---|---:|---|
|Reference checks|6.03 (5.45–23.67)|Keep vectorized NumPy|
|Silence collapse|4.40 (4.32–4.70)|Prioritize breaths|
|120 s plus gaps assembled|6.96 (6.30–7.15)|Keep concatenate|
|48 → 24 kHz FFmpeg|66.88 (58.32–75.52)|Try fused graph|
|Hype chain|91.21 (83.26–95.61)|Audition bypass|
|Two-pass loudnorm|485.71 (472.31–569.12)|Already native DSP|
|Entire reference preprocessing|599.31 (542.72–614.84)|Once per import|
|New Python process through CLI version|312.32 (286.68–412.61)|Measure doctor, MCP and first job separately|

Reproduce with checkout Python.

~~~python
import numpy as np,time,statistics as st,subprocess,sys
from narrareel import voices as v
from narrareel.audio import process as a
s=48000
x=(0.12*np.sin(np.arange(10*s)*2*np.pi*223/s)).astype('f')
x.reshape(10,s)[:,:9600]=0
for name,fn in [('check',lambda:v.check_reference(x)),('collapse',lambda:v._collapse_silences(x,s)),('join',lambda:a.assemble([x]*12,[.35]*11,.25,.4)),('resample',lambda:a.resample(x,s,24000)),('energy',lambda:a.apply_energy(x,.85)),('loudnorm',lambda:a.loudnorm_two_pass(x,s)),('preprocess',lambda:v.preprocess_reference(x)),('cli',lambda:subprocess.run([sys.executable,'-B','-m','narrareel','--version'],capture_output=True,check=True))]:
 fn()
 times=[]
 for i in range(7):
  t=time.perf_counter();fn();times.append(round(1000*(time.perf_counter()-t),2))
 print(name,st.median(times),min(times),max(times))
~~~

## Rust-backed serialization against two controls

The [sentence cache](../../../narrareel/pipeline/cache.py) stores PCM16 and JSON. Compare equivalent payloads **after** quantization in memory. Same waveform with seeded noise outside gaps. Times are ms, median / nearest-rank p95 of 31 trials. All three round-tripped exactly.

|Format|Bytes|Write|Read|
|---|---:|---:|---:|
|Compressed NPZ|703250|23.937 / 24.765|4.134 / 4.444|
|Stored NPZ|960640|0.947 / 1.028|0.915 / 1.079|
|Safetensors via Python/Rust|960179|0.734 / 0.896|0.208 / 0.293|

Dropping DEFLATE explains most of the difference. Against stored NPZ the Rust-backed format saves about 0.21 ms writing and 0.71 ms reading here. Formats and wrappers differ. No attribution to language alone, disk measurement, real speech compression or end-to-end speedup. Keep the cache until real I/O matters.

~~~python
from safetensors.numpy import save,load
import safetensors,numpy as np,time,statistics,io,json
print(safetensors.__version__)
r=np.random.default_rng(20261215)
t=np.arange(480000)/48000
x=(.12*np.sin(2*np.pi*223*t)+.015*r.normal(size=len(t))).astype('f')
x.reshape(10,-1)[:,:9600]=0
pcm=(np.clip(x,-1,1)*32767).astype('<i2')
meta=json.dumps({'words':None,'trim_offset':.1})
def pack(fn):
 b=io.BytesIO();fn(b,pcm=pcm,meta=np.array(meta));return b.getvalue()
def unpack(b):
 with np.load(io.BytesIO(b),allow_pickle=False) as d:return d['pcm'],json.loads(str(d['meta']))
def st_read(b):
 d=load(b);return d['pcm'],json.loads(d['meta'].tobytes())
for label,write,read in [('npz-deflate',lambda:pack(np.savez_compressed),unpack),('npz-store',lambda:pack(np.savez),unpack),('rust-safetensors',lambda:save({'pcm':pcm,'meta':np.frombuffer(meta.encode(),np.uint8)}),st_read)]:
 b=write();p,m=read(b);assert np.array_equal(p,pcm) and m==json.loads(meta)
 def test(fn):
  ts=[]
  for i in range(31):
   t0=time.perf_counter();fn();ts.append(1000*(time.perf_counter()-t0))
  return round(statistics.median(ts),3),round(sorted(ts)[29],3)
 print(label,len(b),test(write),test(lambda:read(b)))
~~~

## Controlled trials still needed

|Workload|Control → challenger|Correctness|
|---|---|---|
|Decode, metadata, invalid files|FFmpeg and ffprobe → bounded Symphonia plus fallback|PCM fixtures, channel phase, corrupt headers, format limits and timeout|
|Resampling and streaming|Single swresample graph → Rubato fixed blocks plus flush|Sweep, impulse delay, alias energy, tail, sample count|
|Loudness, encoding|[FFmpeg](https://ffmpeg.org/ffmpeg-filters.html) and libmp3lame → ebur128 with safe constant gain|R128 fixtures, LUFS, true peak, dynamics, blind listening. Meter alone cannot limit peaks|
|VAD, trims, segmentation, merging|NumPy, same optional ONNX VAD → PyO3 blocks|Breaths, boundaries, clipped syllables, sample alignment|
|Capture, waveform|Browser → CPAL if device constraints fail|Underruns, device loss, latency, matched take|
|CLI, batches, jobs|Typer/FastAPI and Python MCP → release Clap/RMCP, identical worker|Identical replay, cancel time, fairness, orphan count|
|Inference|PyTorch → native same precision, then quantized arms|[Parity protocol](17_RUST_NATIVE_INFERENCE.md)|

Use 1/10/45/180 s fixtures, seeded alternating order, plugged-in laptop and equal thread budgets. Run ≥30 paired trials for cheap operations, pilot heavy jobs with three seeds then size confirmation from variance. Log wall p50/p95, parent and child CPU seconds, private bytes, working set, disk bytes, GPU peak, time to first sample and complete file, timeout/OOM count and cache state. Bootstrap paired medians by block. Set a user-visible minimum benefit after profiling and before confirmation. Require interval above it, unchanged quality and a clean Windows install. Even eliminating fraction f of time caps speedup at 1/(1−f). Prioritize warm models, prompt reuse and redundant process launches.
