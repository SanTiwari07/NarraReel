import { useEffect, useRef, useState } from 'react'
import { Link } from 'react-router-dom'
import { api, customVoiceUrl } from '../api/client'
import { Button, QualityBadge, Slider, Switch } from '../components/ui'
import { personalEngine, modelName, deliveryName, deliveryPresets, type VoiceStyle } from '../lib/delivery'
import { formatDuration, speedQuality } from '../lib/time'
import { useCatalog } from '../state/catalog'
import { useDraft } from '../state/project'
import { useSession } from '../state/session'
import { PersonalModel } from './PersonalModel'

type Take = { engine: string; style: VoiceStyle; expressive: boolean; speed: number; energy: number; audio: Blob }

function TakePlayer({ take, label }: { take: Take; label: string }) {
  const player = useRef<HTMLAudioElement>(null)
  useEffect(() => {
    const url = URL.createObjectURL(take.audio)
    const element = player.current!
    element.src = url
    return () => {
      element.removeAttribute('src')
      URL.revokeObjectURL(url)
    }
  }, [take.audio])
  return <audio ref={player} controls aria-label={label} />
}

export function SoundStep() {
  const { script, voice } = useDraft()
  // Only compare takes of the same text and speaker. Keep audio out of draft storage.
  return <VoiceStudio key={JSON.stringify([script, voice.voice_id, personalEngine(voice.engine) ? 'personal' : voice.engine])} />
}

function VoiceStudio() {
  const { voice, voiceStyle, expressive, speed, energy, script, targetSeconds, patch } = useDraft()
  const voices = useCatalog((s) => s.voices)
  const health = useCatalog((s) => s.health)
  const toast = useSession((s) => s.toast)
  const [takes, setTakes] = useState<Take[]>([])
  const [busy, setBusy] = useState(false)
  const comparison = useRef<HTMLElement>(null)
  useEffect(() => {
    if (takes.length) comparison.current?.scrollIntoView?.({ block: 'nearest' })
  }, [takes])
  const request = useRef<AbortController | null>(null)
  useEffect(() => () => request.current?.abort(), [])
  const own = personalEngine(voice.engine)
  const activeStyle: VoiceStyle = voice.engine === 'chatterbox' ? voiceStyle : 'default'
  const current = voices.find((v) => v.engine === voice.engine && v.id === voice.voice_id)
  const selected = (take: Take) =>
    take.engine === voice.engine &&
    take.style === activeStyle &&
    take.expressive === expressive &&
    take.energy === energy &&
    take.speed === speed
  const ready = takes.some(selected)
  const preview = async () => {
    const controller = new AbortController()
    request.current = controller
    setBusy(true)
    try {
      const audio = await api.voicePreview(
        script.trim(),
        { ...voice, speed, energy, style: activeStyle, expressive },
        controller.signal,
      )
      if (!controller.signal.aborted) {
        setTakes((previous) => [
          { audio, speed, energy, engine: voice.engine, style: activeStyle, expressive },
          ...previous.slice(0, 1),
        ])
      }
    } catch (e) {
      if (!controller.signal.aborted) toast('error', e instanceof Error ? e.message : 'Preview failed. Please try again.')
    } finally {
      if (!controller.signal.aborted) setBusy(false)
    }
  }

  return (
    <div className="step studio" onPlayCapture={(event) => {
      event.currentTarget.querySelectorAll('audio').forEach((a) => {
        if (a !== event.target && !a.paused) a.pause()
      })
    }}>
      <header className="step-head">
        <h1 className="display">Voice studio</h1>
        <p className="lede">Try two deliveries of your opening lines. Choose the settings you want to keep.</p>
      </header>
      <section className="card stack stack--lg" aria-label="Voice settings">
        <div className="studio__row">
          <div>
            <div className="studio__caption">{voice.engine === 'ollama' ? 'Ollama speech' : own ? 'Personal voice · Local' : current?.offline ? 'Offline voice' : 'Online voice'}</div>
            <strong>{current?.name ?? voice.voice_id}</strong>
          </div>
          <Link className="link-btn" to="/voice">Change voice</Link>
        </div>
        {own && <PersonalModel busy={busy} onSaved={() => {
          setTakes((items) => items.filter((take) => take.engine !== 'qwen'))
          const session = useSession.getState()
          session.setJob(session.job, null)
        }} />}
        {own && <div className="studio__reference">
          <span className="field__label">Your recording</span>
          <audio controls preload="none" aria-label="Your original recording" src={customVoiceUrl(voice.voice_id, 'reference.mp3')} />
        </div>}
        <div className="field">
          <span className="field__label">Delivery</span>
          <div className="studio__presets" role="group" aria-label="Delivery">
            {deliveryPresets.map(({ label, value, hint }) => (
              <button type="button" key={label} aria-pressed={deliveryName(energy) === label}
                onClick={() => patch({ energy: value })}>
                <strong>{label}</strong><span>{hint}</span>
              </button>
            ))}
          </div>
          <p className="field__hint">{voice.engine === 'ollama'
            ? 'Text goes to your configured speech server. NarraReel adjusts speed and energy after generation.'
            : voice.engine === 'qwen'
            ? 'Qwen follows your reference. Energy adjusts the audio filters after speech generation.'
            : voice.engine === 'chatterbox' && activeStyle === 'turbo'
            ? 'Chatterbox Turbo speaks [chuckle], [sigh], [gasp] and [laugh] tags natively in your voice at ~2× real-time speed.'
            : own
            ? 'For everyday speech, try Low and Neutral at 1×. With Expressive on, [mood] tags steer each beat dynamically.'
            : 'The effect of energy varies by voice. Online voices send the preview text to the speech provider.'}</p>
        </div>
        <div className="studio__expressive">
          <Switch
            label="Expressive pacing & emotion cues"
            checked={expressive}
            onChange={(v) => patch({ expressive: v })}
            hint="Applies [mood] / [pause] tags, natural beat pauses, and subtle room tone instead of flat digital silence."
          />
        </div>
        <div className="sound-controls">
          <Slider label="Energy" value={energy} min={0} max={1} step={0.01}
            onChange={(v) => patch({ energy: v })} format={(v) => Math.round(v * 100) + '%'} />
          {targetSeconds ? (
            <div className="field">
              <span className="field__label">Fit to {formatDuration(targetSeconds)}</span>
              <p className="field__hint">Timing is fitted at export. The preview uses {speed.toFixed(2)}×.</p>
              <Link className="link-btn" to="/length">Change length</Link>
            </div>
          ) : (
            <div className="speed">
              <Slider label="Speed" value={speed} min={0.5} max={2} step={0.05}
                onChange={(v) => patch({ speed: v })} format={(v) => v.toFixed(2) + '×'} />
              <div className="speed__quality">
                <QualityBadge quality={speedQuality(speed)} />
                {speed !== 1 && <button type="button" className="link-btn" onClick={() => patch({ speed: 1 })}>Reset to 1×</button>}
              </div>
            </div>
          )}
        </div>
        <div className="studio__script"><span className="studio__caption">Script opening</span>
          <p>{script.trim().slice(0, 200)}{script.trim().length > 200 && '…'}</p>
        </div>
        <div className="listen">
          <Button variant="primary" busy={busy} onClick={preview} disabled={!health?.ffmpeg || !script.trim() || ready}>
            {busy ? 'Generating…' : ready ? 'Preview ready' : 'Generate preview'}
          </Button>
          <span className="field__hint" role="status">{!health?.ffmpeg ? 'Preview requires FFmpeg.'
            : !script.trim() ? 'Add a script first.' : busy ? 'Preparing your opening lines…'
            : ready ? 'Change delivery or speed to compare another take.' : 'Preview up to two sentences.'}</span>
        </div>
      </section>
      {takes.length > 0 && <section ref={comparison} className="stack studio__comparison" aria-label="Compare takes">
        <div className="studio__row">
          <strong>Compare takes</strong>
          <button type="button" className="link-btn" disabled={busy} onClick={() => setTakes([])}>Clear previews</button>
        </div>
        <div className="studio__takes">
          {takes.map((take) => {
            const label =
              (own ? modelName(take.engine, take.style) + ' · ' : '') +
              deliveryName(take.energy) +
              (take.expressive ? ' · Expressive' : ' · Flat') +
              ' · ' +
              take.speed.toFixed(2) + '×'
            return <div className="studio__take" key={[take.engine, take.style, take.expressive, take.energy, take.speed].join('/')}>
              <div className="studio__row">
                <strong>{label}</strong>
                {selected(take) ? <span className="studio__active">In use</span>
                  : <button type="button" className="link-btn" onClick={() => patch({
                      voice: { ...voice, engine: take.engine },
                      voiceStyle: take.style,
                      expressive: take.expressive,
                      energy: take.energy,
                      speed: take.speed,
                    })}>Use settings</button>}
              </div>
              <TakePlayer take={take} label={label} />
            </div>
          })}
        </div>
        <p className="field__hint">Only the last two previews stay here. Leaving this step clears the audio and keeps your selected settings.</p>
      </section>}
    </div>
  )
}
