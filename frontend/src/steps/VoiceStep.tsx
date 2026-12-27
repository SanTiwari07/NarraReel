import { personalEngine } from '../lib/delivery'
import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { useNavigate } from 'react-router-dom'
import { api, voiceSampleUrl, watchJob } from '../api/client'
import type { Voice } from '../api/types'
import { Banner, Button, CodeWindow, ProgressBar, Segmented } from '../components/ui'
import { useCatalog } from '../state/catalog'
import { useDraft } from '../state/project'
import { useScriptInfo } from '../state/scriptInfo'
import { useSession } from '../state/session'

type Gender = 'all' | 'female' | 'male'

const LANGUAGE_NAMES: Record<string, string> = {
  en: 'English',
  hi: 'Hindi',
  es: 'Spanish',
  fr: 'French',
  de: 'German',
  it: 'Italian',
  pt: 'Portuguese',
  ja: 'Japanese',
  zh: 'Chinese',
  ar: 'Arabic',
  ru: 'Russian',
  ko: 'Korean',
  bn: 'Bengali',
  ta: 'Tamil',
  te: 'Telugu',
  mr: 'Marathi',
  ur: 'Urdu',
  gu: 'Gujarati',
  multi: 'Multilingual',
}

const ENGINE_NAMES: Record<string, string> = { edge: 'Microsoft Edge', kokoro: 'Kokoro', ollama: 'Ollama' }
const PAGE = 24

const shortName = (name: string) => name.replace(/Multilingual$/, '')

/** "US, female" — some names already read "Heart (US, female)", so nothing is said twice. */
function voiceMeta(voice: Voice, showLanguage: boolean): string {
  const named = voice.accent != null && voice.name.includes(`(${voice.accent}`)
  const lang = LANGUAGE_NAMES[voice.language.split('-')[0]] ?? voice.language
  return [showLanguage ? lang : null, named ? null : voice.accent, named || voice.gender === 'unknown' ? null : voice.gender]
    .filter(Boolean)
    .join(', ')
}

export function PlayIcon({ playing }: { playing: boolean }) {
  return playing ? (
    <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
      <rect x="3.5" y="3.5" width="9" height="9" rx="1.5" fill="currentColor" />
    </svg>
  ) : (
    <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
      <path d="M5 3.2v9.6a.6.6 0 0 0 .9.5l7.6-4.8a.6.6 0 0 0 0-1L5.9 2.7a.6.6 0 0 0-.9.5z" fill="currentColor" />
    </svg>
  )
}

function MicIcon() {
  return (
    <svg viewBox="0 0 24 24" width="28" height="28" aria-hidden="true">
      <rect x="9" y="3" width="6" height="11" rx="3" fill="none" stroke="currentColor" strokeWidth="2" />
      <path d="M5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />
    </svg>
  )
}

function WaveIcon() {
  return (
    <svg viewBox="0 0 24 24" width="28" height="28" aria-hidden="true">
      <path d="M3 12h1M7 8v8M11 4v16M15 8v8M19 11v2" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />
    </svg>
  )
}

function VoiceTile({
  voice,
  selected,
  playing,
  showLanguage,
  onUse,
  onPlay,
}: {
  voice: Voice
  selected: boolean
  playing: boolean
  showLanguage: boolean
  onUse: () => void
  onPlay: () => void
}) {
  return (
    <li className={`vtile ${selected ? 'vtile--on' : ''}`}>
      <button
        type="button"
        className={`vtile__play ${playing ? 'vtile__play--on' : ''}`}
        onClick={onPlay}
        aria-label={`${playing ? 'Stop' : 'Play'} a sample of ${voice.name}`}
      >
        <PlayIcon playing={playing} />
      </button>
      <button type="button" role="radio" aria-checked={selected} className="vtile__pick" onClick={onUse}>
        <span className="vtile__name">{shortName(voice.name)}</span>
        <span className="vtile__meta">
          {voiceMeta(voice, showLanguage)}
          {voice.engine === 'ollama' && <span className="vtile__tag">Ollama</span>}
          {voice.offline && <span className="vtile__tag">Works offline</span>}
          {/Multilingual$/.test(voice.name) && <span className="vtile__tag vtile__tag--expressive">Expressive</span>}
          {/Multilingual$/.test(voice.name) && <span className="vtile__tag">Speaks many languages</span>}
        </span>
      </button>
      {selected && (
        <span className="vtile__check" aria-hidden="true">
          <svg viewBox="0 0 16 16" width="12" height="12">
            <path d="M3 8.5l3 3 7-7" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round" />
          </svg>
        </span>
      )}
    </li>
  )
}

/** Offline voices: a quiet, optional extra. Most people never need it. */
function OfflineVoices() {
  const engines = useCatalog((s) => s.engines)
  const refreshEngines = useCatalog((s) => s.refreshEngines)
  const refreshVoices = useCatalog((s) => s.refreshVoices)
  const toast = useSession((s) => s.toast)
  const [progress, setProgress] = useState<{ fraction: number; message: string } | null>(null)
  const kokoro = engines.find((e) => e.id === 'kokoro')
  const stop = useRef<(() => void) | null>(null)
  useEffect(() => () => stop.current?.(), [])

  if (!kokoro || (kokoro.status.available && !kokoro.status.needs_download)) return null

  const download = async () => {
    try {
      const { task_id } = await api.prepareEngine('kokoro')
      setProgress({ fraction: 0, message: 'Starting download' })
      stop.current = watchJob(
        task_id,
        (e) => setProgress({ fraction: e.fraction, message: e.message }),
        async (status) => {
          setProgress(null)
          if (status.status === 'done') {
            toast('success', 'Offline voices are ready.')
            await Promise.all([refreshEngines(), refreshVoices()])
          } else toast('error', status.error ?? 'The download did not finish.')
        },
        () => {
          setProgress(null)
          toast('error', 'Lost connection while downloading. Try again.')
        },
        'tasks',
      )
    } catch (e) {
      toast('error', e instanceof Error ? e.message : 'Could not start the download.')
    }
  }

  return (
    <details className="disclosure" open={!!progress}>
      <summary className="disclosure__summary">
        <span>Set up offline voices with Kokoro</span>
      </summary>
      <div className="disclosure__body stack">
        {kokoro.status.available ? (
          <>
            <p>
              Download them once (about {kokoro.status.download_size_mb} MB) and they run on your computer with no
              internet needed.
            </p>
            {progress ? (
              <>
                <ProgressBar fraction={progress.fraction} label="Download progress" />
                <p className="field__hint">{progress.message}</p>
              </>
            ) : (
              <div>
                <Button variant="secondary" onClick={download}>
                  Download offline voices
                </Button>
              </div>
            )}
          </>
        ) : (
          <>
            <p>Offline voices need one extra install. Run this in a terminal, then restart NarraReel.</p>
            <CodeWindow title="Terminal">{'pip install "narrareel[offline]"'}</CodeWindow>
          </>
        )}
      </div>
    </details>
  )
}

function OllamaSetup() {
  const { engines, refreshEngines, refreshVoices } = useCatalog()
  const toast = useSession((s) => s.toast)
  const [checking, setChecking] = useState(false)
  const ollama = engines.find((e) => e.id === 'ollama')
  if (!ollama || ollama.status.available) return null

  const check = async () => {
    setChecking(true)
    try {
      await refreshEngines()
      await refreshVoices()
    } catch (e) {
      toast('error', e instanceof Error ? e.message : 'Could not check the speech server.')
    } finally {
      setChecking(false)
    }
  }
  return (
    <details className="disclosure">
      <summary className="disclosure__summary">Connect an Ollama speech server</summary>
      <div className="disclosure__body stack">
        <p>{ollama.status.reason}</p>
        <div><Button variant="secondary" onClick={check} disabled={checking}>{checking ? 'Checking…' : 'Check again'}</Button></div>
      </div>
    </details>
  )
}

/** First question of the voice step: a ready-made voice, or your own? Picking one moves on. */
export function VoiceSourceStep() {
  const navigate = useNavigate()
  const voice = useDraft((s) => s.voice)
  const voices = useCatalog((s) => s.voices)
  const health = useCatalog((s) => s.health)
  const own = personalEngine(voice.engine)
  const current = voices.find((v) => v.engine === voice.engine && v.id === voice.voice_id)

  return (
    <div className="step">
      <header className="step-head">
        <h1 className="display">Whose voice should read it?</h1>
        <p className="lede">Pick one. You can come back and change it at any time.</p>
      </header>

      <div className="source-grid">
        <button type="button" className={`source-card ${own ? '' : 'source-card--on'}`} onClick={() => navigate('/voice/ai')}>
          <span className="source-card__icon">
            <WaveIcon />
          </span>
          <span className="source-card__title">An AI voice</span>
          <span className="source-card__text">Browse online voices or use an installed offline voice.</span>
          {!own && current && <span className="source-card__now">Chosen: {shortName(current.name)}</span>}
        </button>
        <button
          type="button"
          className={`source-card ${own ? 'source-card--on' : ''}`}
          disabled={!!health?.demo}
          onClick={() => navigate('/voice/mine')}
        >
          <span className="source-card__icon">
            <MicIcon />
          </span>
          <span className="source-card__title">My own voice</span>
          <span className="source-card__text">
            {health?.demo
              ? 'Not available in the public demo. Install NarraReel to use it.'
              : 'Use a saved profile or record a short sample. Compare the preview with your recording.'}
          </span>
          {own && current && <span className="source-card__now">Chosen: {current.name}</span>}
        </button>
      </div>
    </div>
  )
}

/** The ready-made voices: press play to hear one, click it to use it. */
export function AiVoiceStep() {
  const { voice, patch } = useDraft()
  const { voices, voicesLoading, voicesError, refreshVoices } = useCatalog()
  const { analysis } = useScriptInfo()
  const toast = useSession((s) => s.toast)
  const [chosenEngine, setEngine] = useState(['ollama', 'kokoro'].includes(voice.engine) ? voice.engine : 'all')
  const [chosenLanguage, setLanguage] = useState<string | null>(null)
  const [gender, setGender] = useState<Gender>('all')
  const [limit, setLimit] = useState(PAGE)
  const [query, setQuery] = useState('')
  const [playing, setPlaying] = useState<string | null>(null)
  const audio = useRef<HTMLAudioElement | null>(null)

  const engines = useMemo(() => [...new Set(voices.filter((v) => !v.custom).map((v) => v.engine))], [voices])
  const engine = engines.includes(chosenEngine) ? chosenEngine : 'all'
  const available = useMemo(
    () => voices.filter((v) => !v.custom && (engine === 'all' || v.engine === engine)),
    [voices, engine],
  )
  const languages = useMemo(() => {
    const seen = new Set(available.map((v) => v.language.split('-')[0]))
    return [...seen].sort((a, b) => (a === 'en' ? -1 : b === 'en' ? 1 : (LANGUAGE_NAMES[a] ?? a).localeCompare(LANGUAGE_NAMES[b] ?? b)))
  }, [available])
  const preferred = chosenLanguage ?? analysis.data?.language_hint ?? 'en'
  const lang = languages.includes(preferred) ? preferred : 'all'

  useEffect(() => () => {
    // Navigating away can reject a pending play() request even after a successful download.
    const sample = audio.current
    audio.current = null
    sample?.pause()
  }, [])
  useEffect(() => {
    setLimit(PAGE)
  }, [lang, gender, engine, query])

  const search = query.trim().toLowerCase()
  const filtered = useMemo(
    () =>
      available.filter(
        (v) =>
          (lang === 'all' || v.language.split('-')[0] === lang) &&
          (gender === 'all' || v.gender === gender) &&
          (search === '' || v.name.toLowerCase().includes(search) || v.id.toLowerCase().includes(search)),
      ),
    [available, lang, gender, search],
  )

  const stopAudio = useCallback(() => {
    const sample = audio.current
    audio.current = null
    sample?.pause()
    setPlaying(null)
  }, [])

  const play = (v: Voice) => {
    if (playing === v.ref) return stopAudio()
    stopAudio()
    const el = new Audio(voiceSampleUrl(v.engine, v.id))
    audio.current = el
    setPlaying(v.ref)
    el.onended = () => { if (audio.current === el) stopAudio() }
    const failed = () => {
      if (audio.current !== el) return
      stopAudio()
      const hint = v.engine === 'ollama' ? 'Check the Ollama server and speech model.'
        : v.offline ? 'Check that the offline model is installed.' : 'Check your internet connection.'
      toast('error', `Could not play ${v.name}. ${hint}`)
    }
    el.onerror = failed
    void el.play().catch(failed)
  }

  const shown = filtered.slice(0, limit)
  const playingVisible = playing === null || shown.some((v) => v.ref === playing)
  useEffect(() => {
    if (!playingVisible) stopAudio()
  }, [playingVisible, stopAudio])

  return (
    <div className="step">
      <header className="step-head">
        <h1 className="display">Pick an AI voice</h1>
        <p className="lede">Press the yellow button to hear a voice. Click the one you like to use it.</p>
      </header>

      <div className="filter-bar">
        {engines.length > 1 && (
          <div className="field filter-bar__lang">
            <label className="field__label" htmlFor="engine-filter">Voice engine</label>
            <select id="engine-filter" className="select" value={engine} onChange={(e) => {
              setEngine(e.target.value)
              setGender('all')
              stopAudio()
            }}>
              <option value="all">All engines</option>
              {engines.map((id) => <option key={id} value={id}>{ENGINE_NAMES[id] ?? id}</option>)}
            </select>
          </div>
        )}
        <div className="field filter-bar__lang">
          <label className="field__label" htmlFor="lang-filter">
            Language
          </label>
          <select id="lang-filter" className="select" value={lang} onChange={(e) => setLanguage(e.target.value)}>
            <option value="all">All languages</option>
            {languages.map((l) => (
              <option key={l} value={l}>
                {LANGUAGE_NAMES[l] ?? l}
              </option>
            ))}
          </select>
        </div>
        <div className="field">
          <span className="field__label">Sounds</span>
          <Segmented
            label="Voice type"
            value={gender}
            onChange={setGender}
            items={[
              { id: 'all', label: 'Any' },
              { id: 'female', label: 'Female' },
              { id: 'male', label: 'Male' },
            ]}
          />
        </div>
        <div className="field filter-bar__lang">
          <label className="field__label" htmlFor="voice-search">
            Search voices
          </label>
          <input
            id="voice-search"
            className="input"
            type="search"
            value={query}
            placeholder="Name or ID, e.g. Ava"
            autoComplete="off"
            spellCheck={false}
            onChange={(e) => setQuery(e.target.value)}
          />
        </div>
      </div>

      {voicesError && (
        <Banner tone="error" title="Could not load voices" action={<Button variant="secondary" onClick={() => void refreshVoices()}>Retry</Button>}>
          {voicesError}
        </Banner>
      )}
      {voice.voice_id && engine !== 'all' && engine !== voice.engine && (
        <p className="field__hint" role="status">
          Pick a voice below to switch engines. Your current voice still uses {ENGINE_NAMES[voice.engine] ?? voice.engine}.
        </p>
      )}
      {voices.length === 0 && voicesLoading ? (
        <p className="empty">Loading voices…</p>
      ) : engines.length === 0 ? (
        <p className="empty">No ready-made voices are available. Check your voice setup below.</p>
      ) : filtered.length === 0 ? (
        <p className="empty">
          {search === ''
            ? 'No voices match. Try another language, or choose Any.'
            : 'No voices match your search. Try part of a name or voice ID, or clear the search.'}
        </p>
      ) : (
        <ul className="vtile-grid" role="radiogroup" aria-label="Voices">
          {shown.map((v) => (
            <VoiceTile
              key={v.ref}
              voice={v}
              showLanguage={lang === 'all'}
              selected={voice.engine === v.engine && voice.voice_id === v.id}
              playing={playing === v.ref}
              onUse={() => patch({ voice: { engine: v.engine, voice_id: v.id } })}
              onPlay={() => play(v)}
            />
          ))}
        </ul>
      )}
      {filtered.length > limit && (
        <div className="center">
          <Button variant="secondary" onClick={() => setLimit((l) => l + PAGE)}>
            Show more voices ({filtered.length - limit} left)
          </Button>
        </div>
      )}
      <OllamaSetup />
      <OfflineVoices />
    </div>
  )
}
