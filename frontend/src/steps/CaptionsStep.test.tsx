import { act, fireEvent, render, screen, within } from '@testing-library/react'
import { MemoryRouter } from 'react-router-dom'
import { api } from '../api/client'
import type { FontInfo, FormatInfo, Project, StylePreset } from '../api/types'
import { PhoneFrame } from '../components/PhoneFrame'
import { useCatalog } from '../state/catalog'
import { DEFAULT_DRAFT, useDraft } from '../state/project'
import { CaptionsStep } from './CaptionsStep'

const REELS_FORMAT: FormatInfo = {
  id: 'reels',
  name: 'Reels / TikTok / Shorts',
  width: 1080,
  height: 1920,
  fps: 30,
  positions: { top: 0.14, middle: 0.45, lower_middle: 0.62, bottom: 0.78 },
  max_text_width: 0.84,
  safe_zone: { top: 0.12, bottom: 0.18, right: 0.12 },
  default_style: 'bold-pop',
  note: '',
}

const BOLD_POP: StylePreset = {
  id: 'bold-pop',
  name: 'Bold Pop',
  font: { id: 'inter-bold', size: 112, uppercase: true, letter_spacing: 0 },
  colors: { text: '#FFFFFF', highlight: '#FAFF69', outline: '#000000', shadow: '#000000', box: null },
  outline_width: 6,
  shadow_offset: 0,
  blur: 0,
  border_style: 'outline',
  layout: {
    words_per_chunk: 3,
    max_lines: 2,
    position: 'lower_middle',
    offset_y: 0,
    align_x: 'center',
    offset_x: 0,
  },
  highlight: { mode: 'word', scale: 1.1, box: false, box_color: '#FAFF69', box_padding: 8 },
  animation: { in: 'pop', duration_ms: 140 },
  emphasis: { enabled: true, auto: false, color: '#FAFF69', scale: 1.15 },
}

const INTER_FONT: FontInfo = {
  id: 'inter-bold',
  family: 'Inter',
  style: 'Bold',
  weight: 700,
  license: 'OFL-1.1',
  tags: ['bold', 'clean'],
  scripts: ['latin'],
  user: false,
  name: 'Inter Bold',
}

const TEST_SCRIPT = 'Placement pad keyboard test.'

function renderCaptions(withPreview = false) {
  const result = render(
    <MemoryRouter>
      <CaptionsStep />
      {withPreview && <PhoneFrame />}
    </MemoryRouter>,
  )
  const summary = screen.getByText('Position on screen').closest('summary') as HTMLElement
  const details = summary.closest('details') as HTMLDetailsElement
  details.open = true
  const pad = screen.getByRole('radiogroup', { name: 'Caption placement' })
  return { ...result, summary, details, pad }
}

function getPlacementRadios(pad: HTMLElement) {
  return within(pad).getAllByRole('radio') as HTMLButtonElement[]
}

function expectSingleCheckedAndTabStop(pad: HTMLElement, expectedLabel: string) {
  const radios = getPlacementRadios(pad)
  expect(radios).toHaveLength(12)
  const checked = radios.filter((r) => r.getAttribute('aria-checked') === 'true')
  const tabbable = radios.filter((r) => r.tabIndex === 0)
  const nonTabbable = radios.filter((r) => r.tabIndex === -1)
  expect(checked).toHaveLength(1)
  expect(tabbable).toHaveLength(1)
  expect(nonTabbable).toHaveLength(11)
  expect(checked[0]).toHaveAccessibleName(expectedLabel)
  expect(tabbable[0]).toBe(checked[0])
  return checked[0]
}

function pressKey(target: HTMLElement, key: string, init: KeyboardEventInit = {}) {
  const event = new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...init })
  fireEvent(target, event)
  return event
}

beforeEach(() => {
  // Keep background PresetThumb preview requests pending unless a test specifically exercises previews.
  vi.spyOn(api, 'framePreview').mockReturnValue(new Promise(() => {}))
  vi.stubGlobal(
    'URL',
    class extends URL {
      static createObjectURL = vi.fn(() => 'blob:frame-preview')
      static revokeObjectURL = vi.fn()
    },
  )
  useCatalog.setState({
    loaded: true,
    error: null,
    health: { version: '2.2.1', ffmpeg: true, libass: true, align_available: false, auth_required: false, demo: false },
    formats: [REELS_FORMAT],
    styles: [BOLD_POP],
    fonts: [INTER_FONT],
    voices: [],
    voicesError: null,
    voicesLoading: false,
    engines: [],
  })
  useDraft.setState({
    ...DEFAULT_DRAFT,
    script: TEST_SCRIPT,
    format: 'reels',
    captions: { preset: 'bold-pop', overrides: {}, font: null },
  })
})

afterEach(() => {
  vi.useRealTimers()
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

describe('PlacementPad accessibility and interaction', () => {
  it('renders a 4x3 radiogroup with one tab stop and one checked option', () => {
    const { pad, summary } = renderCaptions()
    const radios = getPlacementRadios(pad)
    expect(radios.map((r) => r.getAttribute('aria-label'))).toEqual([
      'top, left',
      'top, centre',
      'top, right',
      'middle, left',
      'middle, centre',
      'middle, right',
      'lower middle, left',
      'lower middle, centre',
      'lower middle, right',
      'bottom, left',
      'bottom, centre',
      'bottom, right',
    ])
    expectSingleCheckedAndTabStop(pad, 'lower middle, centre')
    expect(summary).toHaveTextContent('Lower middle, centre')
  })

  it('moves focus and selection spatially with arrow keys without scrolling and clamps at grid edges', () => {
    const { pad, summary } = renderCaptions()
    const initial = expectSingleCheckedAndTabStop(pad, 'lower middle, centre')
    initial.focus()
    expect(document.activeElement).toBe(initial)

    // Move up two rows to top, centre
    expect(pressKey(document.activeElement as HTMLElement, 'ArrowUp').defaultPrevented).toBe(true)
    const middleCentre = expectSingleCheckedAndTabStop(pad, 'middle, centre')
    expect(document.activeElement).toBe(middleCentre)

    expect(pressKey(document.activeElement as HTMLElement, 'ArrowUp').defaultPrevented).toBe(true)
    const topCentre = expectSingleCheckedAndTabStop(pad, 'top, centre')
    expect(document.activeElement).toBe(topCentre)

    // Clamping at top edge still prevents scrolling
    expect(pressKey(document.activeElement as HTMLElement, 'ArrowUp').defaultPrevented).toBe(true)
    expect(expectSingleCheckedAndTabStop(pad, 'top, centre')).toBe(topCentre)
    expect(document.activeElement).toBe(topCentre)

    // Move left to top, left and clamp at left edge
    expect(pressKey(document.activeElement as HTMLElement, 'ArrowLeft').defaultPrevented).toBe(true)
    const topLeft = expectSingleCheckedAndTabStop(pad, 'top, left')
    expect(document.activeElement).toBe(topLeft)

    expect(pressKey(document.activeElement as HTMLElement, 'ArrowLeft').defaultPrevented).toBe(true)
    expect(expectSingleCheckedAndTabStop(pad, 'top, left')).toBe(topLeft)
    expect(document.activeElement).toBe(topLeft)

    // Move right across the row to top, right and clamp at right edge
    expect(pressKey(document.activeElement as HTMLElement, 'ArrowRight').defaultPrevented).toBe(true)
    expect(document.activeElement).toBe(expectSingleCheckedAndTabStop(pad, 'top, centre'))
    expect(pressKey(document.activeElement as HTMLElement, 'ArrowRight').defaultPrevented).toBe(true)
    const topRight = expectSingleCheckedAndTabStop(pad, 'top, right')
    expect(document.activeElement).toBe(topRight)

    expect(pressKey(document.activeElement as HTMLElement, 'ArrowRight').defaultPrevented).toBe(true)
    expect(document.activeElement).toBe(expectSingleCheckedAndTabStop(pad, 'top, right'))

    // Move down to bottom, right and clamp at bottom edge
    expect(pressKey(document.activeElement as HTMLElement, 'ArrowDown').defaultPrevented).toBe(true)
    expect(document.activeElement).toBe(expectSingleCheckedAndTabStop(pad, 'middle, right'))
    expect(pressKey(document.activeElement as HTMLElement, 'ArrowDown').defaultPrevented).toBe(true)
    expect(document.activeElement).toBe(expectSingleCheckedAndTabStop(pad, 'lower middle, right'))
    expect(pressKey(document.activeElement as HTMLElement, 'ArrowDown').defaultPrevented).toBe(true)
    const bottomRight = expectSingleCheckedAndTabStop(pad, 'bottom, right')
    expect(document.activeElement).toBe(bottomRight)

    expect(pressKey(document.activeElement as HTMLElement, 'ArrowDown').defaultPrevented).toBe(true)
    expect(document.activeElement).toBe(expectSingleCheckedAndTabStop(pad, 'bottom, right'))
    expect(summary).toHaveTextContent('Bottom, right')

    // Modified arrow keys are not hijacked (e.g. browser Alt+ArrowLeft back shortcut)
    expect(pressKey(bottomRight, 'ArrowLeft', { altKey: true }).defaultPrevented).toBe(false)
    expect(pressKey(bottomRight, 'ArrowUp', { ctrlKey: true }).defaultPrevented).toBe(false)
    expect(pressKey(bottomRight, 'ArrowLeft', { metaKey: true }).defaultPrevented).toBe(false)
    expect(document.activeElement).toBe(expectSingleCheckedAndTabStop(pad, 'bottom, right'))
  })

  it('does not dirty overrides when clamped at a boundary', () => {
    useCatalog.setState({
      styles: [{ ...BOLD_POP, layout: { ...BOLD_POP.layout, position: 'top', align_x: 'left' } }],
    })
    const { pad } = renderCaptions()
    const topLeft = expectSingleCheckedAndTabStop(pad, 'top, left')
    topLeft.focus()

    expect(pressKey(topLeft, 'ArrowUp').defaultPrevented).toBe(true)
    expect(pressKey(topLeft, 'ArrowLeft').defaultPrevented).toBe(true)
    expect(useDraft.getState().captions.overrides).toEqual({})
    expect(document.activeElement).toBe(topLeft)
  })

  it('updates the live preview when arrow keys change placement', async () => {
    vi.useFakeTimers()
    const previewSpy = vi.spyOn(api, 'framePreview').mockResolvedValue(new Blob(['png'], { type: 'image/png' }))
    const { pad } = renderCaptions(true)

    await act(async () => {
      await vi.advanceTimersByTimeAsync(400)
    })
    previewSpy.mockClear()

    const initial = expectSingleCheckedAndTabStop(pad, 'lower middle, centre')
    initial.focus()
    pressKey(initial, 'ArrowUp')
    pressKey(document.activeElement as HTMLElement, 'ArrowRight')

    expect(useDraft.getState().captions.overrides).toMatchObject({
      layout: { position: 'middle', align_x: 'right' },
    })

    await act(async () => {
      await vi.advanceTimersByTimeAsync(400)
    })

    const phoneCalls = previewSpy.mock.calls.filter(([project]: [Project, AbortSignal?]) => project.script === TEST_SCRIPT)
    expect(phoneCalls).toHaveLength(1)
    expect(phoneCalls[0][0].captions?.overrides).toMatchObject({
      layout: { position: 'middle', align_x: 'right' },
    })
  })

  it('lets Tab and Shift+Tab leave the pad and returns keyboard focus to the selected position', () => {
    const { pad, details, summary } = renderCaptions()
    const initial = expectSingleCheckedAndTabStop(pad, 'lower middle, centre')
    initial.focus()

    pressKey(initial, 'ArrowUp')
    pressKey(document.activeElement as HTMLElement, 'ArrowLeft')
    const middleLeft = expectSingleCheckedAndTabStop(pad, 'middle, left')
    expect(document.activeElement).toBe(middleLeft)

    // Tab and Shift+Tab are not intercepted so browser focus leaves the radiogroup
    expect(pressKey(middleLeft, 'Tab').defaultPrevented).toBe(false)
    expect(pressKey(middleLeft, 'Tab', { shiftKey: true }).defaultPrevented).toBe(false)
    expectSingleCheckedAndTabStop(pad, 'middle, left')

    // Within the Position on screen disclosure, PlacementPad occupies exactly one tab stop
    // between the summary and the nudge sliders
    const tabbableInDisclosure = Array.from(
      details.querySelectorAll<HTMLElement>('summary, button, input, select, textarea, a[href], [tabindex]'),
    ).filter((el) => el.tabIndex >= 0)
    expect(tabbableInDisclosure).toEqual([
      summary,
      middleLeft,
      screen.getByLabelText('Move left or right'),
      screen.getByLabelText('Move up or down'),
    ])

    // Leave to the next control and return to the pad's sole tab stop
    const nextControl = screen.getByLabelText('Move left or right')
    nextControl.focus()
    expect(document.activeElement).toBe(nextControl)

    const padTabStop = pad.querySelector<HTMLButtonElement>('[tabindex="0"]')
    expect(padTabStop).toBe(middleLeft)
    padTabStop?.focus()
    expect(document.activeElement).toBe(middleLeft)
  })

  it('keeps pointer selection working, updates preview, and returns keyboard focus to the clicked position', async () => {
    vi.useFakeTimers()
    const previewSpy = vi.spyOn(api, 'framePreview').mockResolvedValue(new Blob(['png'], { type: 'image/png' }))
    const { pad, summary } = renderCaptions(true)

    await act(async () => {
      await vi.advanceTimersByTimeAsync(400)
    })
    previewSpy.mockClear()

    const topRight = within(pad).getByRole('radio', { name: 'top, right' })
    expect(topRight).toHaveAttribute('aria-checked', 'false')
    expect(topRight.tabIndex).toBe(-1)

    fireEvent.click(topRight)

    expectSingleCheckedAndTabStop(pad, 'top, right')
    expect(within(pad).getByRole('radio', { name: 'lower middle, centre' })).toHaveAttribute('aria-checked', 'false')
    expect(summary).toHaveTextContent('Top, right')
    expect(useDraft.getState().captions.overrides).toMatchObject({
      layout: { position: 'top', align_x: 'right' },
    })

    await act(async () => {
      await vi.advanceTimersByTimeAsync(400)
    })
    const phoneCalls = previewSpy.mock.calls.filter(([project]: [Project, AbortSignal?]) => project.script === TEST_SCRIPT)
    expect(phoneCalls).toHaveLength(1)
    expect(phoneCalls[0][0].captions?.overrides).toMatchObject({
      layout: { position: 'top', align_x: 'right' },
    })

    // Focus elsewhere, then return by keyboard to the single tab stop in the pad
    const slider = screen.getByLabelText('Move up or down')
    slider.focus()
    expect(document.activeElement).toBe(slider)

    const padTabStop = pad.querySelector<HTMLButtonElement>('[tabindex="0"]')
    expect(padTabStop).toBe(topRight)
    padTabStop?.focus()
    expect(document.activeElement).toBe(topRight)

    // Arrow keys continue spatially from the pointer-selected position
    pressKey(topRight, 'ArrowDown')
    const middleRight = expectSingleCheckedAndTabStop(pad, 'middle, right')
    expect(document.activeElement).toBe(middleRight)

    // Undoing changes keeps the roving tab stop aligned with the reset checked option
    fireEvent.click(screen.getByRole('button', { name: 'Undo my changes' }))
    expectSingleCheckedAndTabStop(pad, 'lower middle, centre')
  })

  it('keeps the pad keyboard-reachable when the stored layout position is unrecognized', () => {
    useDraft.getState().setOverride('layout.position', 'unexpected')
    const { pad } = renderCaptions()
    const fallback = expectSingleCheckedAndTabStop(pad, 'top, centre')
    fallback.focus()
    pressKey(fallback, 'ArrowDown')
    expect(document.activeElement).toBe(expectSingleCheckedAndTabStop(pad, 'middle, centre'))
  })
})
