// A short smoke test in a real headless Firefox with a new profile, over WebDriver BiDi.
// Usage: SCRATCH=/some/folder BOARD=/path/to/sample.db node --test firefox.test.mjs
import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { mkdtemp, rm, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { after, before, test } from 'node:test'
import { until } from './browser.mjs'
import { openClient, startServer } from './server.mjs'

const { SCRATCH: scratch, BOARD: from, SHOTS: shots } = process.env
let child, profile, socket, server, other, context
let serial = 0
const waiting = new Map()
const send = (method, params = {}) => new Promise((resolve, reject) => {
  waiting.set(++serial, { resolve, reject })
  socket.send(JSON.stringify({ id: serial, method, params }))
})
const run = async expression => {
  const { result, exceptionDetails } = await send('script.evaluate', { expression, target: { context }, awaitPromise: true })
  if (exceptionDetails) throw Error(exceptionDetails.text)
  return result.value
}
const press = (...values) => send('input.performActions', { context, actions: [{ type: 'key', id: 'keys', actions: values.flatMap(value => [{ type: 'keyDown', value }, { type: 'keyUp', value }]) }] })
const point = (...actions) => send('input.performActions', { context, actions: [{ type: 'pointer', id: 'mouse', actions }] })
const rect = async part => JSON.parse(await until(`"${part}" is on the page`, () => run(`(() => {
  const b = [...document.querySelectorAll('#access button')].find(b => b.ariaLabel.includes(${JSON.stringify(part)}))
  if (!b) return ''
  const r = b.getBoundingClientRect()
  return JSON.stringify({ x: Math.round(r.x + r.width / 2), y: Math.round(r.y + 14) })
})()`)))
const shot = async name => { if (shots) await writeFile(`${shots}/${name}.png`, Buffer.from((await send('browsingContext.captureScreenshot', { context })).data, 'base64')) }

before(async () => {
  profile = await mkdtemp(join(scratch, 'firefox-'))
  child = spawn('/usr/bin/firefox', ['--headless', '--no-remote', '--profile', profile, '--remote-debugging-port', '0', '--width', '1280', '--height', '800'], { stdio: ['ignore', 'ignore', 'pipe'] })
  let log = ''
  child.stderr.on('data', data => { log += data })
  const url = await until('Firefox starts', () => log.match(/WebDriver BiDi listening on (ws:\S+)/)?.[1], 30000)
  socket = new WebSocket(`${url}/session`)
  await new Promise((resolve, reject) => { socket.onopen = resolve; socket.onerror = reject })
  socket.onmessage = ({ data }) => {
    const { id, type, result, message } = JSON.parse(data)
    if (!waiting.has(id)) return
    type === 'error' ? waiting.get(id).reject(Error(message)) : waiting.get(id).resolve(result)
    waiting.delete(id)
  }
  await send('session.new', { capabilities: {} })
  server = await startServer({ scratch, from })
  other = await openClient(server)
  // Not the first tab: Firefox opens its own privileged page there.
  context = (await send('browsingContext.create', { type: 'tab' })).context
  await send('browsingContext.setViewport', { context, viewport: { width: 1280, height: 800 } })
  await send('browsingContext.navigate', { context, url: server.link(), wait: 'complete' })
})
after(async () => {
  const ended = new Promise(resolve => child.once('exit', resolve))
  await send('browser.close').catch(() => child.kill())
  await ended
  await server?.stop()
  await rm(profile, { recursive: true, force: true, maxRetries: 5 })
})

test('Firefox shows, drags, edits and saves', { timeout: 60000 }, async () => {
  const project = (await other.call('projects', { include_archived: false }))[0]
  const lanes = await other.call('lanes', { project_id: project.id })
  const task = async number => (await other.call('tasks', { project_id: project.id })).find(t => t.number === number)
  const one = await rect('OB-1 '), seven = await rect('OB-7 ')
  assert.equal(await run('location.pathname'), '/')
  await point({ type: 'pointerMove', ...one }, { type: 'pointerDown', button: 0 }, { type: 'pointerMove', x: one.x + 40, y: one.y, duration: 50 }, { type: 'pointerMove', ...seven, duration: 100 })
  await shot('firefox-drag')
  await point({ type: 'pointerUp', button: 0 })
  await until('the core has the move', async () => (await task(1)).lane_id === lanes[1].id)
  const two = await rect('OB-2 ')
  await point({ type: 'pointerMove', ...two }, { type: 'pointerDown', button: 0 }, { type: 'pointerUp', button: 0 })
  await until('the title has the focus', async () => await run('document.activeElement.ariaLabel') === 'Title')
  await press('\uE010', ' ', 'f', 'o', 'x', 'é', '日')
  await new Promise(resolve => setTimeout(resolve, 300))
  await shot('firefox-panel')
  await press('\uE007')
  await until('the core has the title', async () => (await task(2)).title.endsWith(' foxé日'))
  await press('\uE00C')
  await until('the focus is back on the card', async () => (await run('document.activeElement.ariaLabel') ?? '').includes('OB-2 '))
  const three = await task(3)
  await other.call('update_task_checked', { base: three, task: { ...three, title: 'Changed elsewhere' } })
  await rect('Changed elsewhere')
})
