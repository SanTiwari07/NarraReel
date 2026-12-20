import '@testing-library/jest-dom/vitest'

// jsdom does not implement browser scrolling during route changes.
window.scrollTo = vi.fn()
