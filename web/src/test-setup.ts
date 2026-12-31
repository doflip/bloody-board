import '@testing-library/jest-dom/vitest'

if (typeof globalThis.EventSource === 'undefined') {
  globalThis.EventSource = class {
    addEventListener() {}
    close() {}
  } as unknown as typeof EventSource
}
