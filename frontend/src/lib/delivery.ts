export const personalEngine = (id: string) => id === 'chatterbox' || id === 'qwen'
export const modelName = (id: string) => id === 'qwen' ? 'Qwen3-TTS 0.6B' : 'Chatterbox'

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
