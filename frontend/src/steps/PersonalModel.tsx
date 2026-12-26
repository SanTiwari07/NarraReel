import { useEffect, useState } from 'react'
import { api } from '../api/client'
import type { PersonalModels } from '../api/types'
import { Button } from '../components/ui'
import { modelName, type VoiceStyle } from '../lib/delivery'
import { useDraft } from '../state/project'
import { useSession } from '../state/session'

const gib = (mib: number) => (mib / 1024).toFixed(1)

export function PersonalModel({ busy, onSaved }: { busy: boolean; onSaved: () => void }) {
  const { voice, voiceStyle, patch } = useDraft()
  const [info, setInfo] = useState<PersonalModels>()
  const [error, setError] = useState('')
  const [refresh, setRefresh] = useState(0)
  const [text, setText] = useState('')
  const [saving, setSaving] = useState(false)
  const toast = useSession((s) => s.toast)
  useEffect(() => {
    const controller = new AbortController()
    setError('')
    api.personalModels(voice.voice_id, controller.signal).then((models) => {
      if (controller.signal.aborted) return
      setInfo(models)
      setText(models.transcript?.text ?? '')
    }).catch(() => {
      if (!controller.signal.aborted) setError('Could not check this voice and hardware.')
    })
    return () => controller.abort()
  }, [voice.voice_id, refresh])

  if (error) return <p role="alert">{error} <button className="link-btn" type="button" onClick={() => setRefresh(refresh + 1)}>Retry</button></p>
  if (!info) return <p className="field__hint">Checking local models…</p>
  const { hardware, transcript } = info
  const canSave = transcript && (transcript.draft || text.trim() !== transcript.text)
  const save = async () => {
    if (!transcript) return
    setSaving(true)
    try {
      await api.saveTranscript(voice.voice_id, transcript.digest, text.trim())
      setInfo({ ...info, transcript: { ...transcript, text: text.trim(), draft: false } })
      onSaved()
      toast('success', text.trim() ? 'Reference transcript saved locally.' : 'Qwen will use only the voice recording.')
    } catch (e) {
      toast('error', e instanceof Error ? e.message : 'Could not save the transcript.')
    } finally {
      setSaving(false)
    }
  }

  return <div className="field model-choice">
    <div className="studio__row">
      <span className="field__label">Voice model</span>
      <button type="button" className="link-btn" disabled={busy || saving || text !== (transcript?.text ?? '')}
        onClick={() => setRefresh(refresh + 1)}>Refresh hardware</button>
    </div>
    <div className="model-choice__options" role="group" aria-label="Voice model">
      {(
        [
          {
            key: 'qwen',
            engine: 'qwen',
            style: 'default' as VoiceStyle,
            enabled: info.qwen,
            recommended: info.recommended === 'qwen' && info.qwen,
            detail: !info.qwen ? 'Unavailable' : 'English · GPU',
          },
          {
            key: 'chatterbox',
            engine: 'chatterbox',
            style: 'default' as VoiceStyle,
            enabled: info.chatterbox,
            recommended: info.recommended === 'chatterbox' && info.chatterbox,
            detail: !info.chatterbox ? 'Unavailable' : 'Per-beat emotion · Multilingual',
          },
          {
            key: 'chatterbox-turbo',
            engine: 'chatterbox',
            style: 'turbo' as VoiceStyle,
            enabled: info.chatterbox_turbo ?? info.chatterbox,
            recommended: false,
            detail: !(info.chatterbox_turbo ?? info.chatterbox)
              ? 'Unavailable'
              : `Fast · [chuckle] [sigh] [laugh]${info.chatterbox_turbo_cached ? ' · Ready' : ''}`,
          },
        ] as const
      ).map((item) => {
        const active =
          item.engine === voice.engine &&
          (item.engine !== 'chatterbox' || item.style === voiceStyle)
        return (
          <button
            key={item.key}
            type="button"
            aria-pressed={active}
            disabled={!item.enabled || busy || saving}
            onClick={() => patch({ voice: { ...voice, engine: item.engine }, voiceStyle: item.style })}
          >
            <span className="studio__row">
              <strong>{modelName(item.engine, item.style)}</strong>
              {item.recommended && <span className="model-choice__pick">Recommended</span>}
              {item.key === 'chatterbox-turbo' && item.enabled && info.chatterbox_turbo_cached && (
                <span className="model-choice__pick">Tags</span>
              )}
            </span>
            <span className="model-choice__detail">{item.detail}</span>
          </button>
        )
      })}
    </div>
    <p className="field__hint">
      {hardware.gpu ? hardware.gpu + ' · ' + gib(hardware.free_vram_mib) + ' / ' + gib(hardware.vram_mib) + ' GiB VRAM free' : 'No compatible NVIDIA GPU detected'}
      {hardware.ram_mib > 0 && ' · ' + gib(hardware.available_ram_mib) + ' / ' + gib(hardware.ram_mib) + ' GiB RAM free'}
    </p>
    <p className="field__hint">{info.reason}</p>
    {info.setup && !info.qwen && <p className="field__hint">{info.setup}</p>}
    {!info[voice.engine === 'qwen' ? 'qwen' : 'chatterbox'] &&
      <p role="alert">The selected engine is unavailable. Select an installed model before generating.</p>}
    {voice.engine === 'qwen' && transcript && <details className="model-choice__transcript">
      <summary>Reference transcript · {transcript.draft ? 'Review draft' : transcript.text ? 'Saved locally' : 'Recording only'}</summary>
      <p className="field__hint">Enter the exact words in your original recording. A matching transcript helps preserve your delivery. Leave it empty to use the recording alone.</p>
      <textarea aria-label="Reference transcript" className="input" rows={4} maxLength={2000}
        value={text} disabled={busy || saving} onChange={(e) => setText(e.target.value)} />
      <Button onClick={save} busy={saving} disabled={!canSave || busy}>Save transcript</Button>
      {text.trim() !== transcript.text && <p className="field__hint">Save changes before previewing them.</p>}
    </details>}
  </div>
}
