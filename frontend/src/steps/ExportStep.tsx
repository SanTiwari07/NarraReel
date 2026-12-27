import { useEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { Link, useNavigate } from 'react-router-dom'
import { api, jobFileUrl, watchJob } from '../api/client'
import { Banner, Button, CodeWindow, ProgressBar, Segmented } from '../components/ui'
import { downloadProject } from '../lib/projectFile'
import { formatDuration, slugFirstWords } from '../lib/time'
import { useCatalog } from '../state/catalog'
import { personalEngine, modelName, deliveryName } from '../lib/delivery'
import { effectiveSpeed, toProject, useDraft, voiceKey } from '../state/project'
import type { Draft } from '../state/project'
import { useScriptInfo } from '../state/scriptInfo'
import { useSession } from '../state/session'

const STAGES: { id: string; label: string }[] = [
  { id: 'prepare', label: 'Getting ready' },
  { id: 'voice', label: 'Recording the voice' },
  { id: 'timing', label: 'Timing every word' },
  { id: 'captions', label: 'Adding captions' },
  { id: 'render', label: 'Putting the video together' },
]

const OTHER_FILES: { key: string; label: string; note: string }[] = [
  { key: 'audio_mp3', label: 'Voiceover (MP3)', note: 'The narration on its own' },
  { key: 'audio_wav', label: 'Voiceover (WAV)', note: 'Best quality, for video editors' },
  { key: 'captions_srt', label: 'Subtitles (SRT)', note: 'For YouTube and most editors' },
  { key: 'captions_vtt', label: 'Subtitles (WebVTT)', note: 'For video players on a website' },
  { key: 'captions_ass', label: 'Styled subtitles (ASS)', note: 'Keeps your caption style' },
  { key: 'words_json', label: 'Word timings (JSON)', note: 'When every word starts and ends' },
]

// Voice names can contain spaces and punctuation supplied by the speech server.
function shellArg(value: string): string {
  return /^[\p{L}\p{M}\p{N}._:/-]+$/u.test(value) ? value : "'" + value.replaceAll("'", "'\"'\"'") + "'"
}

function cliCommand(d: Draft): string {
  const parts = ['narrareel make script.txt', `--voice ${shellArg(d.voice.engine + ':' + d.voice.voice_id)}`]
  if (d.targetSeconds) parts.push(`--target ${Math.round(d.targetSeconds)}s`)
  else if (effectiveSpeed(d) !== 1) parts.push(`--speed ${effectiveSpeed(d)}`)
  if (d.energy !== 0.5) parts.push(`--energy ${d.energy}`)
  if (d.voice.engine === 'chatterbox' && d.voiceStyle === 'turbo') parts.push('--voice-style turbo')
  if (d.expressive) parts.push('--expressive')
  parts.push(`--format ${shellArg(d.format)}`, `--style ${shellArg(d.captions.preset)}`)
  if (d.captions.font) parts.push(`--font ${shellArg(d.captions.font)}`)
  if (d.background.type === 'transparent') parts.push('--background transparent')
  else if (d.background.type === 'solid' && d.background.color.toLowerCase() !== '#101010') parts.push(`--background ${shellArg(d.background.color)}`)
  parts.push(`-o ${shellArg(slugFirstWords(d.script) + '.' + d.export.video)}`)
  return parts.join(' ')
}

export function ExportStep() {
  const draft = useDraft()
  const { setExport } = draft
  const formats = useCatalog((s) => s.formats)
  const voices = useCatalog((s) => s.voices)
  const styles = useCatalog((s) => s.styles)
  const fonts = useCatalog((s) => s.fonts)
  const health = useCatalog((s) => s.health)
  const { job, jobVoiceKey, jobProjectKey, progress, setJob, setProgress, toast } = useSession()
  const { analysis } = useScriptInfo()
  const navigate = useNavigate()
  const [running, setRunning] = useState<string | null>(null)
  const stop = useRef<(() => void) | null>(null)
  const fmt = formats.find((f) => f.id === draft.format)
  const isAudio = fmt ? !fmt.width : false
  const transparent = draft.background.type === 'transparent'
  const key = voiceKey(draft)
  const project = toProject(draft)
  const projectKey = JSON.stringify(project)
  const canReuse = !!job && job.status === 'done' && jobVoiceKey === key && !!job.result?.files.words_json
  useEffect(() => () => stop.current?.(), [])

  const run = async () => {
    setProgress({ stage: 'prepare', fraction: 0, message: 'Starting' })
    try {
      const created = canReuse && job ? await api.rerender(job.id, project) : await api.createJob(project)
      const id = created.job_id
      setRunning(id)
      stop.current = watchJob(
        id,
        (e) => setProgress({ stage: e.stage, fraction: e.fraction, message: e.message }),
        async () => {
          const status = await api.job(id)
          setRunning(null)
          setProgress(null)
          if (status.status === 'done') {
            setJob(status, key, projectKey)
            toast('success', 'Your video is ready.')
          } else if (status.status === 'cancelled') {
            toast('info', 'Stopped. Nothing was saved.')
          } else {
            setJob(null, null)
            toast('error', status.error ?? 'The video could not be made.')
          }
        },
        () => {
          setRunning(null)
          setProgress(null)
          toast('error', 'Lost connection to NarraReel. Check that it is still running, then try again.')
        },
      )
    } catch (e) {
      setRunning(null)
      setProgress(null)
      toast('error', e instanceof Error ? e.message : 'Could not start the video.')
    }
  }

  const cancel = async () => {
    if (running) await api.cancelJob(running).catch(() => {})
  }

  const missingScript = !draft.script.trim()
  const busy = running !== null
  const stageIndex = progress ? Math.max(0, STAGES.findIndex((s) => s.id === progress.stage)) : 0
  // A restyle can keep the old narration, but its old video no longer matches the draft.
  const result = job?.status === 'done' && jobProjectKey === projectKey ? job.result : null
  const files = result?.files ?? {}
  const others = OTHER_FILES.filter((d) => files[d.key])

  const hint = missingScript
    ? 'Add a script first.'
    : canReuse
      ? 'NarraReel can reuse this narration if the voice and model are unchanged.'
      : isAudio
        ? 'You get the voiceover and subtitle files.'
        : 'Making a short video usually takes under a minute.'
  const actionLabel = result ? 'Make again' : isAudio ? 'Make my audio' : 'Make my video'
  // once something is made, getting it out is the main job
  const mainFile = files.video ?? files.audio_mp3
  const downloadUrl = job && mainFile ? jobFileUrl(job.id, mainFile, true) : null

  const voiceName = voices.find((v) => v.engine === draft.voice.engine && v.id === draft.voice.voice_id)?.name ?? draft.voice.voice_id
  const styleName = styles.find((s) => s.id === draft.captions.preset)?.name ?? draft.captions.preset
  const fontName = draft.captions.font ? (fonts.find((f) => f.id === draft.captions.font)?.name ?? draft.captions.font) : null
  const words = analysis.data?.word_count ?? (draft.script.trim() ? draft.script.trim().split(/\s+/).length : 0)
  const cues = analysis.data?.director_tags ?? 0
  const backgroundName = {
    solid: 'Plain colour',
    transparent: 'See-through',
    image: draft.background.fileName ?? 'Picture',
    video: draft.background.fileName ?? 'Video',
  }[draft.background.type]

  const checklist = [
    { label: 'Script', value: words ? `${words} words${cues ? ` · ${cues} voice ${cues === 1 ? 'cue' : 'cues'}` : ''}` : 'Not written yet', to: '/script', missing: !words },
    { label: 'Length', value: draft.targetSeconds ? `Exactly ${formatDuration(draft.targetSeconds)}` : 'Natural length', to: '/length' },
    { label: 'Voice', value: draft.voice.engine === 'ollama' ? voiceName + ' · Ollama' : personalEngine(draft.voice.engine) ? voiceName + ' · ' + modelName(draft.voice.engine, draft.voiceStyle) : voiceName, to: '/voice' },
    { label: 'Delivery', value: deliveryName(draft.energy) + (draft.expressive ? ' · Expressive' : '') + (draft.targetSeconds ? ' · Auto timing' : ' · ' + effectiveSpeed(draft).toFixed(2) + '×'), to: '/voice/sound' },
    { label: 'Captions', value: fontName ? `${styleName}, in ${fontName}` : styleName, to: '/captions' },
    { label: 'Shape', value: fmt?.name ?? draft.format, to: '/captions' },
    ...(isAudio ? [] : [{ label: 'Background', value: backgroundName, to: '/captions' }]),
  ]

  // the bottom bar carries the forward action on every step; here that action is making the video
  const bar = createPortal(
    <div className="step-nav">
      <div className="step-nav__inner">
        <Button variant="text" onClick={() => navigate('/captions')}>
          Back
        </Button>
        <div className="step-nav__next">
          {busy ? (
            <Button variant="secondary" className="btn--lg" onClick={cancel}>
              Stop
            </Button>
          ) : (
            <Button
              variant={downloadUrl ? 'secondary' : 'primary'}
              className="btn--lg"
              disabled={missingScript || (health ? !health.ffmpeg || (!isAudio && !health.libass) : false)}
              onClick={() => {
                window.scrollTo({ top: 0 })
                void run()
              }}
            >
              {actionLabel}
            </Button>
          )}
          {downloadUrl && !busy && (
            <a className="btn btn--primary btn--lg" href={downloadUrl} download>
              Download<span className="hide-phone">{isAudio ? ' audio' : ' video'}</span>
            </a>
          )}
        </div>
      </div>
    </div>,
    document.body,
  )

  return (
    <div className="step">
      {bar}
      <header className="step-head">
        <h1 className="display">
          {busy ? 'Making your video' : result ? 'Your video is ready' : 'Ready to make your video?'}
        </h1>
        <p className="lede">
          {busy
            ? 'You can watch the progress here. Stop at any time from the bar below.'
            : result
              ? 'Watch it here, then download it. Change anything and make it again whenever you like.'
              : 'Check your choices below. Click any of them to change it.'}
        </p>
      </header>

      {busy && progress && (
        <section className="make" aria-label="Making your video" aria-live="polite">
          <h2 className="make__title">{STAGES[stageIndex]?.label ?? 'Working'}…</h2>
          <ProgressBar fraction={progress.fraction} label="Video progress" />
          <ol className="stages" aria-label="Progress">
            {STAGES.map((s, i) => (
              <li key={s.id} className={i < stageIndex ? 'stage stage--done' : i === stageIndex ? 'stage stage--now' : 'stage'}>
                {s.label}
              </li>
            ))}
          </ol>
          <p className="make__line">{progress.message}. Keep this tab open.</p>
        </section>
      )}

      {health && (!health.ffmpeg || (!health.libass && !isAudio)) && (
        <Banner tone="error" title={health.ffmpeg ? 'Your ffmpeg can’t draw captions' : 'ffmpeg is missing'}>
          NarraReel needs ffmpeg to make videos. Install it with <code>winget install Gyan.FFmpeg</code> on Windows,{' '}
          <code>brew install ffmpeg</code> on macOS or <code>sudo apt install ffmpeg</code> on Linux, then restart
          NarraReel.
        </Banner>
      )}

      {result && job && (
        <section className="result" aria-label="Your video">
          {result.target_seconds && (
            <p className="result__fit">
              {result.target_met
                ? `It lasts exactly ${formatDuration(result.duration)}, as you asked.`
                : `It lasts ${formatDuration(result.duration)}. Your target was ${formatDuration(result.target_seconds)}.`}
            </p>
          )}
          {result.note && <Banner tone="warn">{result.note}</Banner>}
          {result.warnings.map((w) => (
            <Banner key={w} tone="warn">{w}</Banner>
          ))}
          {files.video ? (
            <video className="player" controls preload="metadata" src={jobFileUrl(job.id, files.video)} />
          ) : (
            <audio className="player-audio" controls src={jobFileUrl(job.id, 'voice.mp3')} />
          )}

          <div className="save-project">
            <span className="save-project__text">
              <strong>Save this project</strong>
              <span className="field__hint">Open it later from the start screen to change anything and make it again.</span>
            </span>
            <Button
              variant="secondary"
              onClick={() => {
                downloadProject()
                toast('success', 'Project saved. Open it from the start screen any time.')
              }}
            >
              Save project
            </Button>
          </div>

          {others.length > 0 && (
            <details className="disclosure">
              <summary className="disclosure__summary">
                <span>{files.video ? 'Other files' : 'Your files'}</span>
                <span className="disclosure__value">Voiceover, subtitles and more</span>
              </summary>
              <ul className="downloads">
                {others.map((d) => (
                  <li key={d.key} className="download">
                    <span className="download__text">
                      <strong>{d.label}</strong>
                      <span className="field__hint">{d.note}</span>
                    </span>
                    <a className="btn btn--secondary" href={jobFileUrl(job.id, files[d.key], true)} download>
                      Download
                    </a>
                  </li>
                ))}
              </ul>
            </details>
          )}
        </section>
      )}

      <section className="section" aria-labelledby="choices-title">
        <h2 className="section__title" id="choices-title">
          Your choices
        </h2>
        <ul className="checklist">
          {checklist.map((c) => (
            <li key={c.label}>
              <Link to={c.to} className={`checklist__row ${c.missing ? 'checklist__row--missing' : ''}`}>
                <span className="checklist__label">{c.label}</span>
                <span className="checklist__value">{c.value}</span>
                <span className="checklist__edit">Change</span>
              </Link>
            </li>
          ))}
        </ul>
      </section>

      <p className="make-hint">{hint}</p>

      {!isAudio && (
        <details className="disclosure">
          <summary className="disclosure__summary">
            <span>More options</span>
            <span className="disclosure__value">
              {{ fast: 'Quick', balanced: 'Standard', high: 'Best quality' }[draft.export.quality]}
              {transparent ? `, ${draft.export.video === 'mov' ? 'MOV' : 'WebM'}` : ''}
            </span>
          </summary>
          <div className="disclosure__body stack stack--lg">
            <div className="field">
              <span className="field__label">Picture quality</span>
              <Segmented
                label="Render quality"
                value={draft.export.quality}
                onChange={(v) => setExport({ quality: v })}
                items={[
                  { id: 'fast', label: 'Quick' },
                  { id: 'balanced', label: 'Standard' },
                  { id: 'high', label: 'Best quality' },
                ]}
              />
              <p className="field__hint">Best quality looks sharper but takes longer to make.</p>
            </div>
            {transparent && (
              <div className="field">
                <span className="field__label">File type for the see-through video</span>
                <Segmented
                  label="Overlay file type"
                  value={draft.export.video === 'mov' ? 'mov' : 'webm'}
                  onChange={(v) => setExport({ video: v })}
                  items={[
                    { id: 'webm', label: 'WebM (small file)' },
                    { id: 'mov', label: 'MOV (works in every editor)' },
                  ]}
                />
                {draft.export.video === 'mov' && <p className="field__hint">MOV files are big: roughly 20 MB for every 10 seconds.</p>}
              </div>
            )}
          </div>
        </details>
      )}

      <details className="disclosure">
        <summary className="disclosure__summary">
          <span>Use the terminal instead</span>
          <span className="disclosure__value">For developers</span>
        </summary>
        <div className="disclosure__body">
          <CodeWindow title="Terminal">{cliCommand(draft)}</CodeWindow>
        </div>
      </details>
    </div>
  )
}
