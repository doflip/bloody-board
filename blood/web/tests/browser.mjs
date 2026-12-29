// A small DevTools-protocol driver: one headless Chromium with a new profile in a temporary folder.
// It has no dependencies; Node 22 and later have WebSocket built in.
import { spawn } from 'node:child_process'
import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { join } from 'node:path'

export const sleep = ms => new Promise(resolve => setTimeout(resolve, ms))

/** Runs `probe` until it returns something true, and returns that. */
export async function until(what, probe, limitMs = 5000) {
  const end = Date.now() + limitMs
  for (;;) {
    const value = await probe()
    if (value) return value
    if (Date.now() > end) throw Error(`Timed out: ${what}`)
    await sleep(20)
  }
}

export async function openBrowser({ scratch, args = [], width = 1280, height = 800 }) {
  const profile = await mkdtemp(join(scratch, 'chromium-'))
  const child = spawn('/usr/bin/chromium', [
    '--headless=new', `--user-data-dir=${profile}`, '--remote-debugging-port=0', '--no-first-run',
    '--disable-background-networking', '--disable-component-update', '--disable-sync',
    '--hide-scrollbars', `--window-size=${width},${height}`, ...args, 'about:blank',
  ], { stdio: 'ignore' })
  const portFile = await until('Chromium starts', () => readFile(join(profile, 'DevToolsActivePort'), 'utf8').catch(() => ''), 15000)
  const [port, path] = portFile.split('\n')
  const socket = new WebSocket(`ws://127.0.0.1:${port}${path}`)
  await new Promise((resolve, reject) => { socket.onopen = resolve; socket.onerror = reject })
  let serial = 0
  const waiting = new Map()
  const listeners = []
  socket.onmessage = ({ data }) => {
    const message = JSON.parse(data)
    if (message.id) {
      const { resolve, reject } = waiting.get(message.id)
      waiting.delete(message.id)
      message.error ? reject(Error(message.error.message)) : resolve(message.result)
    } else for (const listener of listeners) listener(message)
  }
  const send = (method, params = {}, sessionId) => new Promise((resolve, reject) => {
    const late = setTimeout(() => reject(Error(`No answer to ${method}`)), 20000)
    const done = settle => value => { clearTimeout(late); settle(value) }
    waiting.set(++serial, { resolve: done(resolve), reject: done(reject) })
    socket.send(JSON.stringify({ id: serial, method, params, sessionId }))
  })
  return {
    pid: child.pid,
    profile,
    send,
    async newPage() {
      const { targetId } = await send('Target.createTarget', { url: 'about:blank' })
      const { sessionId } = await send('Target.attachToTarget', { targetId, flatten: true })
      return openPage((method, params) => send(method, params, sessionId), listeners, sessionId, { width, height })
    },
    async close() {
      const ended = new Promise(resolve => child.once('exit', resolve))
      await send('Browser.close').catch(() => child.kill())
      await ended
      await rm(profile, { recursive: true, force: true, maxRetries: 5 })
    },
  }
}

async function openPage(send, listeners, sessionId, { width, height }) {
  const events = []
  listeners.push(message => { if (message.sessionId === sessionId) events.push(message) })
  await Promise.all(['Page.enable', 'Runtime.enable', 'Network.enable', 'Log.enable', 'Accessibility.enable'].map(m => send(m)))
  await send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: false })
  const mouse = (type, x, y, more = {}) => send('Input.dispatchMouseEvent', { type, x, y, ...more })
  const page = {
    send, events, mouse,
    async run(expression) {
      const { result, exceptionDetails } = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true })
      if (exceptionDetails) throw Error(exceptionDetails.exception?.description ?? exceptionDetails.text)
      return result.value
    },
    goto: url => send('Page.navigate', { url }),
    /** What the page logged as an error, including refusals by the content security policy. */
    errors: () => events.flatMap(({ method, params }) => {
      if (method === 'Runtime.exceptionThrown') return [params.exceptionDetails.exception?.description ?? params.exceptionDetails.text]
      if (method === 'Log.entryAdded' && params.entry.level === 'error') return [`${params.entry.text} ${params.entry.url ?? ''}`]
      return []
    }),
    async shot(path, options = {}) {
      const { data } = await send('Page.captureScreenshot', { format: 'png', ...options })
      await writeFile(path, Buffer.from(data, 'base64'))
    },
    async click(x, y) {
      await mouse('mouseMoved', x, y)
      await mouse('mousePressed', x, y, { button: 'left', clickCount: 1 })
      await mouse('mouseReleased', x, y, { button: 'left', clickCount: 1 })
    },
    async key(key, { shift = false, ctrl = false } = {}) {
      const codes = { Enter: 13, Escape: 27, Tab: 9, Backspace: 8, ArrowLeft: 37, ArrowUp: 38, ArrowRight: 39, ArrowDown: 40, Home: 36, End: 35, Delete: 46 }
      const params = {
        key, code: key.length === 1 ? `Key${key.toUpperCase()}` : key,
        windowsVirtualKeyCode: codes[key] ?? key.toUpperCase().charCodeAt(0),
        modifiers: (shift ? 8 : 0) | (ctrl ? 2 : 0),
      }
      const text = ctrl ? undefined : key === 'Enter' ? '\r' : key.length === 1 ? key : undefined
      await send('Input.dispatchKeyEvent', { type: text ? 'keyDown' : 'rawKeyDown', text, ...params })
      await send('Input.dispatchKeyEvent', { type: 'keyUp', ...params })
    },
    type: text => send('Input.insertText', { text }),
  }
  return page
}
