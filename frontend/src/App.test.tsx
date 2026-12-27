import { fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { MemoryRouter } from 'react-router-dom'
import App from './App'
import { screenFor } from './flow'
import { DEFAULT_DRAFT, toProject, useDraft, voiceKey } from './state/project'
import { useCatalog } from './state/catalog'
import { useSession } from './state/session'

const analysis = {
  word_count: 5,
  char_count: 20,
  sentence_count: 1,
  paragraph_count: 1,
  language_hint: 'en',
  warnings: [],
  sentences: [{ idx: 0, text: 'One two three four five.', words: 5, seconds: 1.4, paragraph_idx: 0 }],
  estimate: { speech_seconds: 1.4, pause_seconds: 0.65, total_seconds: 2.05, words_per_minute: 146, basis: 'default' },
  cps: 14,
}

function mockApi(overrides: Record<string, unknown> = {}) {
  const routes: Record<string, unknown> = {
    '/api/health': { version: '0', ffmpeg: true, libass: true, align_available: false, auth_required: false },
    '/api/presets/formats': [
      { id: 'reels', name: 'Reels / TikTok / Shorts', width: 1080, height: 1920, fps: 30, positions: {}, max_text_width: 0.84, safe_zone: {}, default_style: 'bold-pop', note: '' },
    ],
    '/api/presets/styles': [],
    '/api/fonts': [],
    '/api/engines': [],
    '/api/voices': [],
    '/api/analyze': analysis,
    '/api/plan': { cps: 14, plan: { estimate_1x: analysis.estimate, target_seconds: null, options: [], recommended: 0 } },
    ...overrides,
  }
  globalThis.fetch = vi.fn(async (input: RequestInfo | URL) => {
    const path = String(input).split('?')[0]
    if (!(path in routes)) return new Response(JSON.stringify({ error: 'nope' }), { status: 404 })
    return new Response(JSON.stringify(routes[path]), { status: 200, headers: { 'Content-Type': 'application/json' } })
  }) as typeof fetch
  return routes
}

beforeEach(() => {
  mockApi()
  useDraft.setState({ ...DEFAULT_DRAFT })
  useCatalog.setState({ loaded: false, error: null, voices: [], voicesError: null, voicesLoading: false })
  useSession.setState({ started: true, toasts: [], job: null, jobProjectKey: null, jobVoiceKey: null })
})

describe('App', () => {
  it('asks new, continue or open before anything else', async () => {
    useSession.setState({ started: false })
    useDraft.setState({ script: 'An old draft from before.' })
    render(
      <MemoryRouter initialEntries={['/voice']}>
        <App />
      </MemoryRouter>,
    )
    expect(await screen.findByRole('button', { name: /start a new video/i })).toBeInTheDocument()
    expect(screen.getByRole('button', { name: /continue where you left off/i })).toBeInTheDocument()
    expect(screen.getByRole('button', { name: /open a saved project/i })).toBeInTheDocument()
    // saving only appears once a video is made
    expect(screen.queryByRole('button', { name: /save project/i })).not.toBeInTheDocument()

    fireEvent.click(screen.getByRole('button', { name: /start a new video/i }))
    const box = await screen.findByLabelText('Script')
    expect(box).toHaveValue('')
  })

  it('blocks Next until there is a script', async () => {
    render(
      <MemoryRouter initialEntries={['/script']}>
        <App />
      </MemoryRouter>,
    )
    expect(await screen.findByRole('heading', { name: /what should your video say/i })).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Set the length' })).toBeDisabled()
    expect(screen.getByText(/add a script first/i)).toBeInTheDocument()
  })

  it('updates the live counts as the user types', async () => {
    render(
      <MemoryRouter initialEntries={['/script']}>
        <App />
      </MemoryRouter>,
    )
    const box = await screen.findByLabelText('Script')
    fireEvent.change(box, { target: { value: 'One two three four five.' } })
    await waitFor(() => expect(screen.getByText(/in 1 sentence\./)).toBeInTheDocument(), { timeout: 3000 })
    expect(screen.getByRole('button', { name: 'Set the length' })).toBeEnabled()
  })

  it('asks for the length on its own screen', async () => {
    render(
      <MemoryRouter initialEntries={['/length']}>
        <App />
      </MemoryRouter>,
    )
    expect(await screen.findByRole('heading', { name: /how long should it be/i })).toBeInTheDocument()
    expect(screen.getByRole('radio', { name: /natural length/i })).toHaveAttribute('aria-checked', 'true')
  })

  it('asks which kind of voice first, and marks the step', async () => {
    render(
      <MemoryRouter initialEntries={['/voice']}>
        <App />
      </MemoryRouter>,
    )
    expect(await screen.findByRole('heading', { name: /whose voice should read it/i })).toBeInTheDocument()
    expect(screen.getByRole('button', { name: /an ai voice/i })).toBeInTheDocument()
    expect(screen.getByRole('button', { name: /my own voice/i })).toBeInTheDocument()
    expect(screen.getByRole('link', { name: 'Voice' })).toHaveAttribute('aria-current', 'page')
  })
})

describe('voice and caption choices', () => {
  const ava = { engine: 'edge', id: 'en-US-AvaNeural', name: 'Ava', ref: 'edge:en-US-AvaNeural', language: 'en-US', gender: 'female' }
  const zoey = { engine: 'ollama', id: 'Zoey', name: 'Zoey', ref: 'ollama:Zoey', language: 'en', gender: 'unknown', offline: true }

  it('finds voices beyond the first page by engine and keeps the selected voice in the studio', async () => {
    const voices = Array.from({ length: 30 }, (_, i) => ({ ...ava, id: `a${i}`, ref: `edge:a${i}` }))
    mockApi({ '/api/voices': [...voices, zoey] })
    useDraft.setState({ script: 'Hello.' })
    render(<MemoryRouter initialEntries={['/voice/ai']}><App /></MemoryRouter>)
    const filter = await screen.findByLabelText('Voice engine')
    expect(screen.queryByRole('radio', { name: /Zoey/ })).not.toBeInTheDocument()
    fireEvent.change(filter, { target: { value: 'ollama' } })
    expect(screen.getByText(/still uses Microsoft Edge/)).toBeInTheDocument()
    fireEvent.click(screen.getByRole('radio', { name: /Zoey.*Ollama/ }))
    expect(useDraft.getState().voice).toEqual({ engine: 'ollama', voice_id: 'Zoey' })
    expect(screen.queryByText(/still uses/)).not.toBeInTheDocument()
    fireEvent.click(screen.getByRole('button', { name: 'Open voice studio' }))
    expect(await screen.findByText('Ollama speech')).toBeInTheDocument()
    expect(screen.getByText(/configured speech server/)).toBeInTheDocument()
  })

  describe('voice search', () => {
    // 30 Edge voices named Ava, then voices that only appear after "Show more voices".
    const catalog = () => [
      ...Array.from({ length: 30 }, (_, i) => ({ ...ava, id: 'a' + i, ref: 'edge:a' + i })),
      { ...ava, id: 'en-GB-LibbyNeural', name: 'Libby', ref: 'edge:en-GB-LibbyNeural', language: 'en-GB' },
      { ...ava, id: 'hi-IN-MadhurNeural', name: 'Madhur', ref: 'edge:hi-IN-MadhurNeural', language: 'hi-IN', gender: 'male' },
      zoey,
    ]
    const openPicker = async () => {
      mockApi({ '/api/voices': catalog() })
      useDraft.setState({ script: 'Hello.' })
      render(<MemoryRouter initialEntries={['/voice/ai']}><App /></MemoryRouter>)
      return await screen.findByLabelText('Search voices')
    }

    it('finds a voice by part of its display name, ignoring case and spaces, beyond the first page', async () => {
      const search = await openPicker()
      expect(screen.queryByRole('radio', { name: /Libby/ })).not.toBeInTheDocument()
      fireEvent.change(search, { target: { value: '  LIB ' } })
      expect(screen.getByRole('radio', { name: /Libby/ })).toBeInTheDocument()
      expect(screen.queryByRole('radio', { name: /Ava/ })).not.toBeInTheDocument()
      expect(screen.queryByRole('button', { name: /Show more voices/ })).not.toBeInTheDocument()
    })

    it('stops a sample when search hides its controls and does not replay on clear', async () => {
      const search = await openPicker()
      const play = vi.spyOn(HTMLMediaElement.prototype, 'play').mockResolvedValue(undefined)
      const pause = vi.spyOn(HTMLMediaElement.prototype, 'pause').mockImplementation(() => {})
      try {
        fireEvent.click(screen.getAllByRole('button', { name: 'Play a sample of Ava' })[0])
        fireEvent.change(search, { target: { value: 'Libby' } })
        expect(pause).toHaveBeenCalledTimes(1)
        fireEvent.change(search, { target: { value: '' } })
        expect(play).toHaveBeenCalledTimes(1)
      } finally {
        play.mockRestore()
        pause.mockRestore()
      }
    })

    it('finds a voice by part of its voice ID', async () => {
      const search = await openPicker()
      fireEvent.change(screen.getByLabelText('Language'), { target: { value: 'all' } })
      fireEvent.change(search, { target: { value: 'madhurneural' } })
      expect(screen.getByRole('radio', { name: /Madhur/ })).toBeInTheDocument()
      expect(within(screen.getByRole('radiogroup', { name: 'Voices' })).getAllByRole('radio')).toHaveLength(1)
    })

    it('combines the search with the language and engine filters', async () => {
      const search = await openPicker()
      fireEvent.change(search, { target: { value: 'a' } })
      // "a" matches Ava, Madhur and Libby by name or ID, but the Hindi filter keeps only Madhur.
      fireEvent.change(screen.getByLabelText('Language'), { target: { value: 'hi' } })
      expect(screen.getByRole('radio', { name: /Madhur/ })).toBeInTheDocument()
      expect(screen.queryByRole('radio', { name: /Libby/ })).not.toBeInTheDocument()
      fireEvent.change(screen.getByLabelText('Voice engine'), { target: { value: 'ollama' } })
      expect(screen.queryByRole('radio', { name: /Madhur/ })).not.toBeInTheDocument()
      expect(screen.getByText(/No voices match your search/)).toBeInTheDocument()
    })

    it('shows an empty state when nothing matches', async () => {
      const search = await openPicker()
      fireEvent.change(search, { target: { value: 'nobody-here' } })
      expect(screen.getByText(/No voices match your search/)).toBeInTheDocument()
      expect(screen.queryByRole('radiogroup', { name: 'Voices' })).not.toBeInTheDocument()
    })

    it('restores the filtered list when cleared, without changing the selected voice', async () => {
      const search = await openPicker()
      const before = useDraft.getState().voice
      const tilesBefore = within(screen.getByRole('radiogroup', { name: 'Voices' })).getAllByRole('radio').length
      fireEvent.click(within(screen.getByRole('radiogroup', { name: 'Voices' })).getAllByRole('radio', { name: /Ava/ })[1])
      const selected = useDraft.getState().voice
      expect(selected).not.toEqual(before)
      fireEvent.change(search, { target: { value: 'libby' } })
      expect(within(screen.getByRole('radiogroup', { name: 'Voices' })).getAllByRole('radio')).toHaveLength(1)
      fireEvent.change(search, { target: { value: '' } })
      expect(within(screen.getByRole('radiogroup', { name: 'Voices' })).getAllByRole('radio')).toHaveLength(tilesBefore)
      expect(screen.getByRole('button', { name: /Show more voices/ })).toBeInTheDocument()
      expect(useDraft.getState().voice).toEqual(selected)
    })
  })

  it('does not report a failed voice when navigation interrupts a pending sample', async () => {
    mockApi({ '/api/voices': [zoey] })
    useDraft.setState({ script: 'Hello.', voice: { engine: 'ollama', voice_id: 'Zoey' } })
    let interrupt: () => void = () => {}
    const play = vi.spyOn(HTMLMediaElement.prototype, 'play').mockImplementation(() =>
      new Promise<void>((_, reject) => { interrupt = () => reject(new DOMException('Paused', 'AbortError')) }),
    )
    const pause = vi.spyOn(HTMLMediaElement.prototype, 'pause').mockImplementation(() => interrupt())
    try {
      render(<MemoryRouter initialEntries={['/voice/ai']}><App /></MemoryRouter>)
      fireEvent.click(await screen.findByRole('button', { name: 'Play a sample of Zoey' }))
      fireEvent.click(screen.getByRole('button', { name: 'Open voice studio' }))
      expect(await screen.findByText('Ollama speech')).toBeInTheDocument()
      expect(pause).toHaveBeenCalled()
      expect(useSession.getState().toasts).toEqual([])
    } finally {
      play.mockRestore()
      pause.mockRestore()
    }
  })

  it('ignores an error fired synchronously when stopping a voice sample', async () => {
    mockApi({ '/api/voices': [zoey] })
    const play = vi.spyOn(HTMLMediaElement.prototype, 'play').mockResolvedValue()
    const pause = vi.spyOn(HTMLMediaElement.prototype, 'pause')
      .mockImplementation(() => {})
      .mockImplementationOnce(function (this: HTMLMediaElement) {
        this.dispatchEvent(new Event('error'))
      })
    try {
      render(<MemoryRouter initialEntries={['/voice/ai']}><App /></MemoryRouter>)
      fireEvent.click(await screen.findByRole('button', { name: 'Play a sample of Zoey' }))
      fireEvent.click(screen.getByRole('button', { name: 'Stop a sample of Zoey' }))
      expect(pause).toHaveBeenCalledTimes(1)
      expect(useSession.getState().toasts).toEqual([])
    } finally {
      play.mockRestore()
      pause.mockRestore()
    }
  })

  it('can retry the voice catalog when it fails to load', async () => {
    const routes = mockApi()
    delete routes['/api/voices']
    render(<MemoryRouter initialEntries={['/voice/ai']}><App /></MemoryRouter>)
    const retry = await screen.findByRole('button', { name: 'Retry' })
    routes['/api/voices'] = [zoey]
    fireEvent.click(retry)
    expect(await screen.findByRole('radio', { name: /Zoey/ })).toBeInTheDocument()
    expect(screen.queryByText('Could not load voices')).not.toBeInTheDocument()
  })

  it('keeps configured voice names with spaces together in the export command', async () => {
    useDraft.setState({ script: 'Hello.', voice: { engine: 'ollama', voice_id: 'Quiet Voice' } })
    render(<MemoryRouter initialEntries={['/export']}><App /></MemoryRouter>)
    expect(await screen.findByText(/narrareel make script.txt/)).toHaveTextContent("--voice 'ollama:Quiet Voice'")
  })

  it('allows narration reuse without offering an old download for a new caption style', async () => {
    const previous = { ...DEFAULT_DRAFT, script: 'Hello.' }
    useSession.getState().setJob({
      id: 'old-video', kind: 'video', status: 'done', error: null, fraction: 1, message: 'Done', stage: 'done',
      result: { files: { video: 'output.mp4', words_json: 'words.json' }, duration: 3, target_seconds: null, target_met: null, note: null, warnings: [] },
    }, voiceKey(previous), JSON.stringify(toProject(previous)))
    useDraft.setState({ ...previous, captions: { ...previous.captions, preset: 'comic' } })
    render(<MemoryRouter initialEntries={['/export']}><App /></MemoryRouter>)
    expect(await screen.findByText(/can reuse this narration/)).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Make my video' })).toBeEnabled()
    expect(screen.queryByRole('link', { name: /Download/ })).not.toBeInTheDocument()
    expect(screen.queryByRole('heading', { name: 'Your video is ready' })).not.toBeInTheDocument()
  })

  it('can discover a newly started server without restarting the app', async () => {
    const routes = mockApi({
      '/api/voices': [ava],
      '/api/engines': [{ id: 'ollama', status: { available: false, reason: 'Run ollama pull phonon.' } }],
    })
    render(<MemoryRouter initialEntries={['/voice/ai']}><App /></MemoryRouter>)
    fireEvent.click(await screen.findByText('Connect an Ollama speech server'))
    expect(screen.getByText('Run ollama pull phonon.')).toBeVisible()
    routes['/api/voices'] = [ava, zoey]
    routes['/api/engines'] = [{ id: 'ollama', status: { available: true } }]
    fireEvent.click(screen.getByRole('button', { name: 'Check again' }))
    expect(await screen.findByRole('radio', { name: /Zoey/ })).toBeInTheDocument()
  })

  it('uses detected Russian for the initial voice filter', async () => {
    useDraft.setState({ script: 'Доброе утро!' })
    mockApi({
      '/api/analyze': { ...analysis, language_hint: 'ru' },
      '/api/voices': [ava, { ...ava, name: 'Svetlana', id: 'ru-RU-SvetlanaNeural', ref: 'edge:ru-RU-SvetlanaNeural', language: 'ru-RU' }],
    })
    render(<MemoryRouter initialEntries={['/voice/ai']}><App /></MemoryRouter>)
    expect(await screen.findByRole('radio', { name: /Svetlana/ })).toBeInTheDocument()
    expect(screen.getByLabelText('Language')).toHaveValue('ru')
    expect(screen.queryByRole('radio', { name: /Ava/ })).not.toBeInTheDocument()
  })

  it.each([
    ['Hello வணக்கம்', 'Noto Sans Tamil', 'tamil'],
    ['Hello Привет', 'Montserrat', 'cyrillic'],
    ['Hello नमस्ते', 'Noto Sans Devanagari', 'devanagari'],
  ])('offers a compatible font for %s', async (script, family, writingSystem) => {
    const original = { id: 'bangers-regular', family: 'Bangers', name: 'Bangers', tags: [], scripts: ['latin'] }
    useDraft.setState({ script, captions: { preset: 'comic', overrides: {}, font: original.id } })
    mockApi({ '/api/fonts': [original, { ...original, family, name: family, id: 'suggestion', scripts: ['latin', writingSystem] }] })
    render(<MemoryRouter initialEntries={['/captions']}><App /></MemoryRouter>)
    fireEvent.click(await screen.findByRole('button', { name: `Use ${family}` }))
    expect(useDraft.getState().captions).toMatchObject({ font: 'suggestion', preset: 'comic' })
    expect(screen.queryByText(/This font may miss/)).not.toBeInTheDocument()
  })

  it('inserts emotion tags from the Script toolbar and shows live cue count', async () => {
    mockApi({ '/api/analyze': { ...analysis, director_tags: 2 } })
    render(<MemoryRouter initialEntries={['/script']}><App /></MemoryRouter>)
    fireEvent.click(await screen.findByRole('button', { name: '[excited]' }))
    const box = screen.getByLabelText('Script') as HTMLTextAreaElement
    expect(box.value).toContain('[excited]')
    await waitFor(() => expect(screen.getByText(/2 voice cues \(hidden from captions\)/)).toBeInTheDocument(), { timeout: 3000 })
  })

  it('loads the expressive demo script and tags Multilingual voices as Expressive', async () => {
    const multi = { engine: 'edge', id: 'en-US-AvaMultilingualNeural', name: 'AvaMultilingual', ref: 'edge:en-US-AvaMultilingualNeural', language: 'en-US', gender: 'female' }
    mockApi({ '/api/voices': [multi] })
    render(<MemoryRouter initialEntries={['/script']}><App /></MemoryRouter>)
    fireEvent.click(await screen.findByRole('button', { name: 'Try expressive demo' }))
    expect((screen.getByLabelText('Script') as HTMLTextAreaElement).value).toContain('[curious]')
    fireEvent.click(screen.getByRole('link', { name: 'Voice' }))
    fireEvent.click(await screen.findByRole('button', { name: /An AI voice/i }))
    expect(await screen.findByText('Expressive')).toBeInTheDocument()
  })
})

describe('screenFor', () => {
  it('sends Back from the sound screen to the voice list that was used', () => {
    expect(screenFor('/voice/sound', DEFAULT_DRAFT)?.back).toBe('/voice/ai')
    const own = { ...DEFAULT_DRAFT, voice: { engine: 'chatterbox', voice_id: 'abc' } }
    expect(screenFor('/voice/sound', own)?.back).toBe('/voice/mine')
  })
  it('holds My voice until a saved voice is chosen', () => {
    expect(screenFor('/voice/mine', DEFAULT_DRAFT)?.next?.blocked).toBeTruthy()
    const own = { ...DEFAULT_DRAFT, voice: { engine: 'chatterbox', voice_id: 'abc' } }
    expect(screenFor('/voice/mine', own)?.next?.blocked).toBeFalsy()
  })
})

describe('caption placement keyboard navigation', () => {
  const boldPop = {"id": "bold-pop", "name": "Bold Pop", "version": 1, "font": {"id": "montserrat-black", "size": 100, "uppercase": true, "letter_spacing": 0}, "colors": {"text": "#FFFFFF", "highlight": "#FFE600", "outline": "#000000", "shadow": "#000000AA", "box": null}, "outline_width": 6, "shadow_offset": 3, "layout": {"words_per_chunk": 3, "max_lines": 2, "position": "lower_middle", "offset_y": 0}, "highlight": {"mode": "word", "scale": 1.15, "box": false, "box_color": "#FF3B6B", "box_padding": 14}, "animation": {"in": "pop", "duration_ms": 120}, "emphasis": {"enabled": false}}

  const openMap = async () => {
    mockApi({ '/api/presets/styles': [boldPop] })
    useDraft.setState({ script: 'Hello.' })
    render(<MemoryRouter initialEntries={['/captions']}><App /></MemoryRouter>)
    const group = await screen.findByRole('radiogroup', { name: 'Caption placement' })
    return within(group)
  }
  const cell = (map: ReturnType<typeof within>, name: string) => map.getByRole('radio', { name })
  const checked = (map: ReturnType<typeof within>) =>
    map.getAllByRole('radio').filter((el: HTMLElement) => el.getAttribute('aria-checked') === 'true')
  const tabbable = (map: ReturnType<typeof within>) =>
    map.getAllByRole('radio').filter((el: HTMLElement) => el.getAttribute('tabindex') === '0')

  it('makes the map one tab stop, on the selected position', async () => {
    const map = await openMap()
    expect(map.getAllByRole('radio')).toHaveLength(12)
    // bold-pop starts at lower middle, centre
    expect(cell(map, 'lower middle, centre')).toHaveAttribute('aria-checked', 'true')
    expect(tabbable(map)).toEqual([cell(map, 'lower middle, centre')])
    expect(map.getAllByRole('radio').filter((el: HTMLElement) => el.getAttribute('tabindex') === '-1')).toHaveLength(11)
  })

  it('moves focus and selection together with the arrow keys', async () => {
    const map = await openMap()
    const start = cell(map, 'lower middle, centre')
    start.focus()
    fireEvent.keyDown(start, { key: 'ArrowUp' })
    expect(cell(map, 'middle, centre')).toHaveFocus()
    expect(cell(map, 'middle, centre')).toHaveAttribute('aria-checked', 'true')

    fireEvent.keyDown(cell(map, 'middle, centre'), { key: 'ArrowLeft' })
    expect(cell(map, 'middle, left')).toHaveFocus()

    fireEvent.keyDown(cell(map, 'middle, left'), { key: 'ArrowDown' })
    fireEvent.keyDown(cell(map, 'lower middle, left'), { key: 'ArrowDown' })
    expect(cell(map, 'bottom, left')).toHaveFocus()

    fireEvent.keyDown(cell(map, 'bottom, left'), { key: 'ArrowRight' })
    fireEvent.keyDown(cell(map, 'bottom, centre'), { key: 'ArrowRight' })
    expect(cell(map, 'bottom, right')).toHaveFocus()
    expect(checked(map)).toEqual([cell(map, 'bottom, right')])
    expect(tabbable(map)).toEqual([cell(map, 'bottom, right')])
    expect(useDraft.getState().captions.overrides).toMatchObject({ layout: { position: 'bottom', align_x: 'right' } })
  })

  it('stops at the edges and keeps arrow keys from scrolling the page', async () => {
    const map = await openMap()
    const start = cell(map, 'lower middle, centre')
    start.focus()
    fireEvent.keyDown(start, { key: 'ArrowDown' })
    fireEvent.keyDown(cell(map, 'bottom, centre'), { key: 'ArrowDown' })
    expect(cell(map, 'bottom, centre')).toHaveFocus()
    expect(checked(map)).toEqual([cell(map, 'bottom, centre')])

    fireEvent.keyDown(cell(map, 'bottom, centre'), { key: 'ArrowLeft' })
    const prevented = fireEvent.keyDown(cell(map, 'bottom, left'), { key: 'ArrowLeft' })
    expect(prevented).toBe(false) // false means preventDefault() was called
    expect(cell(map, 'bottom, left')).toHaveFocus()
    expect(checked(map)).toEqual([cell(map, 'bottom, left')])
  })

  it('keeps pointer selection working, and the keyboard returns to that selection', async () => {
    const map = await openMap()
    fireEvent.click(cell(map, 'top, right'))
    expect(checked(map)).toEqual([cell(map, 'top, right')])
    expect(tabbable(map)).toEqual([cell(map, 'top, right')])
    cell(map, 'top, right').focus()
    fireEvent.keyDown(cell(map, 'top, right'), { key: 'ArrowDown' })
    expect(cell(map, 'middle, right')).toHaveFocus()
    expect(checked(map)).toEqual([cell(map, 'middle, right')])
  })
})
