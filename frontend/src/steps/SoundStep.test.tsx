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
