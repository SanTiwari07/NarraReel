export type VoiceStyle = 'default' | 'turbo'

export const personalEngine = (id: string) => id === 'chatterbox' || id === 'qwen'

export const modelName = (id: string, style: VoiceStyle = 'default') =>
  id === 'qwen' ? 'Qwen3-TTS 0.6B' : id === 'chatterbox' && style === 'turbo' ? 'Chatterbox Turbo' : 'Chatterbox'

export const deliveryPresets = [
  { label: 'Low', value: 0, hint: 'Restrained' },
  { label: 'Calm', value: 0.2, hint: 'Unhurried' },
  { label: 'Neutral', value: 1 / 3, hint: 'Conversational' },
  { label: 'Normal', value: 0.5, hint: 'Balanced' },
  { label: 'Hype', value: 0.85, hint: 'High energy' },
]

export function deliveryName(energy: number) {
  return deliveryPresets.find((p) => Math.abs(p.value - energy) < 0.0001)?.label
    ?? `Custom · ${Math.round(energy * 100)}%`
}

export const MOOD_CUES = [
  { tag: '[curious]', label: 'Curious', hint: 'Engaging opening or question tone' },
  { tag: '[discovery]', label: 'Discovery', hint: 'Puzzled build into an aha reveal' },
  { tag: '[relief]', label: 'Relief', hint: 'Tension releasing into warmth and calm' },
  { tag: '[joy]', label: 'Joy', hint: 'Bright excited burst that can soften intimately' },
  { tag: '[reassurance]', label: 'Reassurance', hint: 'Gentle, steady, empathetic comfort' },
  { tag: '[nostalgia]', label: 'Nostalgia', hint: 'Fond memory with tender quiet reflection' },
  { tag: '[amusement]', label: 'Amusement', hint: 'Playful setup into dry comedic timing' },
  { tag: '[frustration]', label: 'Frustration', hint: 'Controlled, clipped emphasis and clear beats' },
  { tag: '[pride]', label: 'Pride', hint: 'Grounded build with warm final emphasis' },
  { tag: '[wonder]', label: 'Wonder', hint: 'Hushed awe brightening with curiosity' },
  { tag: '[apology]', label: 'Apology', hint: 'Sincere, grounded falling tone' },
  { tag: '[suspense]', label: 'Suspense', hint: 'Slower, quieter tension before a twist' },
  { tag: '[excited]', label: 'Excited', hint: 'High energy punchline or reveal' },
  { tag: '[warm]', label: 'Warm', hint: 'Relaxed, conversational closing tone' },
  { tag: '[whisper]', label: 'Whisper', hint: 'Soft, intimate secret delivery' },
] as const

export const REACTION_CUES = [
  { tag: '[chuckle]', label: 'Chuckle', hint: 'Natural light laugh (Chatterbox Turbo)' },
  { tag: '[sigh]', label: 'Sigh', hint: 'Human exhale / relief pivot (Chatterbox Turbo)' },
  { tag: '[gasp]', label: 'Gasp', hint: 'Quick surprised breath (Chatterbox Turbo)' },
  { tag: '[laugh]', label: 'Laugh', hint: 'Short laugh reaction (Chatterbox Turbo)' },
  { tag: '[clear throat]', label: 'Clear throat', hint: 'Conversational opening hesitation (Chatterbox Turbo)' },
  { tag: '[pause 0.5s]', label: 'Pause', hint: 'Insert an exact 0.5s dramatic beat' },
] as const

export const EXPRESSIVE_DEMO_SCRIPT =
  `[curious] Wait... [chuckle] have you ever noticed why almost every AI video sounds completely robotic? [pause 0.5s]\n\n` +
  `[suspense] [sigh] Listen closely. The problem isn't the words. It's that there's *zero* feeling, zero breathing room, and zero surprise.\n\n` +
  `[excited] Now imagine your own voice actually *lighting up*! Raising energy on the hook, slowing down before the twist, and hitting every punchline like you're really there!\n\n` +
  `[warm] That's what makes people stop scrolling, and actually watch till the very end.`
