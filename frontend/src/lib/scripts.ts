/** Match each script separately so mixed-language text gets the right font guidance. */
export const SCRIPT_GUIDES = [
  { code: 'hi', language: 'Hindi', script: 'devanagari', letters: /\p{Script=Devanagari}/u, font: 'Noto Sans Devanagari' },
  { code: 'ta', language: 'Tamil', script: 'tamil', letters: /\p{Script=Tamil}/u, font: 'Noto Sans Tamil' },
  { code: 'ru', language: 'Russian', script: 'cyrillic', letters: /\p{Script=Cyrillic}/u, font: 'Montserrat' },
]
