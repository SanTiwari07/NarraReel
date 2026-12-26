import { fireEvent, render, screen } from '@testing-library/react'
import { MemoryRouter } from 'react-router-dom'
import { api } from '../api/client'
import { useCatalog } from '../state/catalog'
import { DEFAULT_DRAFT, toProject, useDraft } from '../state/project'
import { SoundStep } from './SoundStep'

function studio() {
  return render(<MemoryRouter><SoundStep /></MemoryRouter>)
}

beforeEach(() => {
  vi.spyOn(api, 'personalModels').mockResolvedValue({
    hardware: { gpu: 'Test GPU', vram_mib: 8151, free_vram_mib: 7100, ram_mib: 16107, available_ram_mib: 5000 },
    recommended: 'qwen', reason: 'Enough memory', chatterbox: true, qwen: true, setup: null,
    transcript: { digest: 'fixture', text: 'Test reference', draft: true },
  })
  useDraft.setState({ ...DEFAULT_DRAFT, script: 'How was your morning?', voice: { engine: 'chatterbox', voice_id: 'sample' } })
  useCatalog.setState({ health: { ffmpeg: true } as NonNullable<ReturnType<typeof useCatalog.getState>['health']> })
  vi.stubGlobal('URL', class extends URL {
    static createObjectURL = vi.fn(() => 'blob:test')
    static revokeObjectURL = vi.fn()
  })
})

afterEach(() => {
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

it('compares the same opening, restores a previous take and frees the audio', async () => {
  const preview = vi.spyOn(api, 'voicePreview').mockResolvedValue(new Blob(['test']))
  const { unmount } = studio()
  expect(screen.getByLabelText('Your original recording')).toHaveAttribute('preload', 'none')
  fireEvent.click(screen.getByRole('button', { name: /Low/ }))
  fireEvent.click(screen.getByText('Generate preview'))
  await screen.findByText('Preview ready')
  expect(preview).toHaveBeenCalledWith('How was your morning?', expect.objectContaining({ energy: 0, speed: 1 }), expect.any(AbortSignal))
  fireEvent.click(screen.getByRole('button', { name: /Neutral/ }))
  fireEvent.change(screen.getByLabelText('Speed'), { target: { value: '1.25' } })
  fireEvent.click(screen.getByText('Generate preview'))
  fireEvent.click(await screen.findByText('Use settings'))
  expect(toProject(useDraft.getState()).voice).toMatchObject({ energy: 0, speed: 1 })
  expect(preview).toHaveBeenCalledTimes(2)
  fireEvent.click(screen.getByText('Clear previews'))
  expect(URL.revokeObjectURL).toHaveBeenCalledTimes(2)
  unmount()
})

it('retains saved custom delivery and hides the personal reference for catalog voices', () => {
  useDraft.setState({ ...DEFAULT_DRAFT, energy: 0.72 })
  studio()
  expect(screen.queryByLabelText('Your original recording')).toBeNull()
  expect(screen.getByLabelText('Energy')).toHaveValue('0.72')
  expect(toProject(useDraft.getState()).voice?.energy).toBe(0.72)
})

it('abandons a pending preview on exit and respects fixed timing', () => {
  useDraft.setState({ targetSeconds: 45 })
  const preview = vi.spyOn(api, 'voicePreview').mockReturnValue(new Promise(() => {}))
  const { unmount } = studio()
  expect(screen.queryByLabelText('Speed')).toBeNull()
  fireEvent.click(screen.getByText('Generate preview'))
  unmount()
  expect(preview.mock.calls[0][2]?.aborted).toBe(true)
})


it('compares both engines without overwriting the saved selection or reusing the wrong take', async () => {
  const preview = vi.spyOn(api, 'voicePreview').mockResolvedValue(new Blob(['test']))
  studio()
  const qwen = await screen.findByRole('button', { name: /Qwen3-TTS/ })
  expect(qwen).toHaveTextContent('Recommended')
  expect(qwen).toHaveAttribute('aria-pressed', 'false')
  fireEvent.click(screen.getByText('Generate preview'))
  await screen.findByText('Preview ready')
  fireEvent.click(qwen)
  expect(screen.getByText('Generate preview')).toBeEnabled()
  fireEvent.click(screen.getByText('Generate preview'))
  await screen.findByText('Use settings')
  expect(preview.mock.calls.map((call) => call[1].engine)).toEqual(['chatterbox', 'qwen'])
  expect(toProject(useDraft.getState()).voice).toMatchObject({ engine: 'qwen', voice_id: 'sample' })
  expect(JSON.stringify(toProject(useDraft.getState()))).not.toContain('Test reference')
  fireEvent.click(screen.getByText('Use settings'))
  expect(useDraft.getState().voice.engine).toBe('chatterbox')
  expect(preview).toHaveBeenCalledTimes(2)
})

it('discards stale Qwen audio when the speaker corrects a transcript', async () => {
  vi.spyOn(api, 'voicePreview').mockResolvedValue(new Blob(['test']))
  const save = vi.spyOn(api, 'saveTranscript').mockResolvedValue(undefined)
  studio()
  fireEvent.click(await screen.findByRole('button', { name: /Qwen3-TTS/ }))
  fireEvent.click(screen.getByText('Generate preview'))
  await screen.findByText('Preview ready')
  fireEvent.click(screen.getByText(/Review draft/))
  fireEvent.change(screen.getByLabelText('Reference transcript'), { target: { value: 'Corrected' } })
  fireEvent.click(screen.getByText('Save transcript'))
  await screen.findByText('Generate preview')
  expect(save).toHaveBeenCalledWith('sample', 'fixture', 'Corrected')
  expect(screen.queryByText('Compare takes')).toBeNull()
})

it('selects Chatterbox Turbo and toggles expressive delivery in previews and exports', async () => {
  vi.spyOn(api, 'personalModels').mockResolvedValue({
    hardware: { gpu: 'Test GPU', vram_mib: 8151, free_vram_mib: 7100, ram_mib: 16107, available_ram_mib: 5000 },
    recommended: 'qwen', reason: 'Enough memory', chatterbox: true, chatterbox_turbo: true, chatterbox_turbo_cached: true,
    qwen: true, setup: null, transcript: { digest: 'fixture', text: 'Test reference', draft: false },
  })
  const preview = vi.spyOn(api, 'voicePreview').mockResolvedValue(new Blob(['test']))
  studio()
  const turbo = await screen.findByRole('button', { name: /Chatterbox Turbo/ })
  fireEvent.click(turbo)
  expect(turbo).toHaveAttribute('aria-pressed', 'true')
  expect(toProject(useDraft.getState()).voice).toMatchObject({ engine: 'chatterbox', style: 'turbo', expressive: true })
  fireEvent.click(screen.getByText('Generate preview'))
  await screen.findByText('Preview ready')
  const toggle = screen.getByRole('switch', { name: /Expressive pacing/ })
  fireEvent.click(toggle)
  expect(useDraft.getState().expressive).toBe(false)
  fireEvent.click(screen.getByText('Generate preview'))
  await screen.findByText('Use settings')
  expect(preview.mock.calls.map((c) => [c[1].style, c[1].expressive])).toEqual([
    ['turbo', true],
    ['turbo', false],
  ])
})

it('selects an expression reference and passes emotion_ref and emotion_strength to preview and project', async () => {
  vi.spyOn(api, 'emotionReferences').mockResolvedValue([
    { emotion: 'relief', speaker: 'S06', seconds: 12.6, direction: 'Ease into relief.' },
    { emotion: 'discovery', speaker: 'S02', seconds: 14.0, direction: 'Jump into discovery.' },
  ])
  const preview = vi.spyOn(api, 'voicePreview').mockResolvedValue(new Blob(['test']))
  studio()
  const select = await screen.findByLabelText(/Expression reference/i)
  fireEvent.change(select, { target: { value: 'relief' } })
  expect(useDraft.getState().emotionRef).toBe('relief')
  expect(toProject(useDraft.getState()).voice).toMatchObject({ emotion_ref: 'relief', emotion_strength: 0.5 })
  fireEvent.click(screen.getByText('Generate preview'))
  await screen.findByText('Preview ready')
  expect(preview).toHaveBeenCalledWith(
    'How was your morning?',
    expect.objectContaining({ emotion_ref: 'relief', emotion_strength: 0.5 }),
    expect.any(AbortSignal),
  )
})
