import { useLayoutEffect, useRef, useState } from 'react'
import { EXPRESSIVE_DEMO_SCRIPT, MOOD_CUES, REACTION_CUES } from '../lib/delivery'
import { formatDuration } from '../lib/time'
import { SCRIPT_GUIDES } from '../lib/scripts'
import { useDraft } from '../state/project'
import { useScriptInfo } from '../state/scriptInfo'
import { useSession } from '../state/session'
import { Banner, Button } from '../components/ui'

const LONG_SENTENCE = 35

const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? '' : 's'}`

export function ScriptStep() {
  const { script, patch } = useDraft()
  const { analysis } = useScriptInfo()
  const toast = useSession((s) => s.toast)
  const fileRef = useRef<HTMLInputElement>(null)
  const boxRef = useRef<HTMLTextAreaElement>(null)
  const [dragging, setDragging] = useState(false)
  const a = analysis.data
  const guide = SCRIPT_GUIDES.find((g) => g.code === a?.language_hint)

  // the box grows with the script, so the page is the only thing that scrolls
  useLayoutEffect(() => {
    const fit = () => {
      const el = boxRef.current
      if (!el) return
      el.style.height = 'auto'
      el.style.height = `${el.scrollHeight}px`
    }
    fit()
    window.addEventListener('resize', fit)
    return () => window.removeEventListener('resize', fit)
  }, [script])

  const readFile = async (file: File) => {
    if (!/\.(txt|md|markdown)$/i.test(file.name) && !file.type.startsWith('text/')) {
      toast('error', 'Drop a .txt or .md file.')
      return
    }
    patch({ script: (await file.text()).replace(/^﻿/, '') })
  }

  const insertCue = (tag: string) => {
    const el = boxRef.current
    const start = el ? el.selectionStart : script.length
    const end = el ? el.selectionEnd : script.length
    const before = script.slice(0, start)
    const after = script.slice(end)
    const lead = before.length > 0 && !/[\s\n]$/.test(before) ? ' ' : ''
    const trail = after.length === 0 || !/^[\s\n]/.test(after) ? ' ' : ''
    const next = `${before}${lead}${tag}${trail}${after}`
    patch({ script: next })
    const cursor = start + lead.length + tag.length + trail.length
    requestAnimationFrame(() => {
      if (!boxRef.current) return
      boxRef.current.focus()
      boxRef.current.setSelectionRange(cursor, cursor)
    })
  }

  const longest = a ? Math.max(...a.sentences.map((s) => s.seconds), 1) : 1
  const cueCount = a?.director_tags ?? 0

  return (
    <div className="step">
      <header className="step-head">
        <h1 className="display">What should your video say?</h1>
        <p className="lede">
          Type or paste the words to be spoken. Insert voice tags like <code>[excited]</code> or <code>[chuckle]</code>{' '}
          to shape delivery without showing them in captions, or put <code>*stars*</code> around words to highlight.
        </p>
      </header>

      <div className={`script-box ${dragging ? 'script-box--drag' : ''}`}>
        <div className="script-bar" role="toolbar" aria-label="Voice emotion and reaction cues">
          <div className="script-bar__group">
            <span className="script-bar__label">Mood</span>
            {MOOD_CUES.map((c) => (
              <button
                key={c.tag}
                type="button"
                className="script-tag"
                title={c.hint}
                onClick={() => insertCue(c.tag)}
              >
                {c.tag}
              </button>
            ))}
          </div>
          <div className="script-bar__group">
            <span className="script-bar__label">Reactions</span>
            {REACTION_CUES.map((c) => (
              <button
                key={c.tag}
                type="button"
                className="script-tag"
                title={c.hint}
                onClick={() => insertCue(c.tag)}
              >
                {c.tag}
              </button>
            ))}
          </div>
        </div>
        <label htmlFor="script" className="sr-only">
          Script
        </label>
        <textarea
          ref={boxRef}
          id="script"
          className="script-input"
          value={script}
          spellCheck
          placeholder={'[curious] Wait... have you noticed why most AI videos sound flat?\n[excited] Add real emotion and pacing right here!'}
          onChange={(e) => patch({ script: e.target.value })}
          onDragOver={(e) => {
            e.preventDefault()
            setDragging(true)
          }}
          onDragLeave={() => setDragging(false)}
          onDrop={(e) => {
            e.preventDefault()
            setDragging(false)
            const f = e.dataTransfer.files[0]
            if (f) void readFile(f)
          }}
        />
        <div className="script-box__foot">
          <p className="script-count" aria-live="polite">
            {a && a.word_count > 0 ? (
              <>
                <strong>{plural(a.word_count, 'word')}</strong> in {plural(a.sentence_count, 'sentence')}. About{' '}
                <strong>{formatDuration(a.estimate.total_seconds)}</strong> to read aloud.
                {cueCount > 0 && (
                  <span className="script-cues">
                    {' · '}
                    {plural(cueCount, 'voice cue')} (hidden from captions)
                  </span>
                )}
              </>
            ) : (
              <>Nothing here yet. Type, paste, or drop in a text file.</>
            )}
          </p>
          <input
            ref={fileRef}
            type="file"
            accept=".txt,.md,.markdown,text/plain"
            hidden
            onChange={(e) => {
              const f = e.target.files?.[0]
              if (f) void readFile(f)
              e.target.value = ''
            }}
          />
          <div className="script-box__actions">
            {!script.trim() && (
              <Button variant="text" onClick={() => patch({ script: EXPRESSIVE_DEMO_SCRIPT })}>
                Try expressive demo
              </Button>
            )}
            <Button variant="secondary" onClick={() => fileRef.current?.click()}>
              Open a text file
            </Button>
          </div>
        </div>
      </div>

      {analysis.error && <Banner tone="error" title="Could not read the script">{analysis.error}</Banner>}

      {guide && (
        <Banner tone="info" title={`Suggested language · ${guide.language}`}>
          Choose a voice that speaks your language. For {guide.language} captions, try {guide.font}.
        </Banner>
      )}

      {a && a.warnings.length > 0 && (
        <div className="stack" aria-label="Things to check in your script">
          {a.warnings.map((w) => (
            <Banner key={`${w.code}-${w.sentence_idx ?? ''}`} tone="warn">
              {w.message}
            </Banner>
          ))}
        </div>
      )}

      {a && a.sentences.length > 1 && (
        <details className="disclosure">
          <summary className="disclosure__summary">
            <span>See how long each sentence takes</span>
          </summary>
          <ol className="sentence-list">
            {a.sentences.map((s) => (
              <li key={s.idx} className="sentence">
                <span className="sentence__text">{s.text}</span>
                <span className="sentence__bar" aria-hidden="true">
                  <span
                    className={`sentence__fill ${s.words > LONG_SENTENCE ? 'sentence__fill--long' : ''}`}
                    style={{ width: `${Math.max(4, (s.seconds / longest) * 100)}%` }}
                  />
                </span>
                <span className="sentence__time">
                  {s.seconds.toFixed(1)} s{s.words > LONG_SENTENCE ? ', long' : ''}
                </span>
              </li>
            ))}
          </ol>
        </details>
      )}
    </div>
  )
}
