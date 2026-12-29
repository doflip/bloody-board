// The running server over real sockets: who it answers, what it bears, and what survives a kill.
// server/guard_tests.blood tests the same rules inside the program.
// Usage: SCRATCH=/some/folder BOARD=/path/to/sample.db node --test server.test.mjs
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { readFile } from 'node:fs/promises'
import { connect } from 'node:net'
import { networkInterfaces } from 'node:os'
import { after, before, test } from 'node:test'
import { openClient, startServer } from './server.mjs'

const { SCRATCH: scratch, BOARD: from } = process.env
const sleep = ms => new Promise(resolve => setTimeout(resolve, ms))
let server, client, host

before(async () => {
  server = await startServer({ scratch, from })
  client = await openClient(server)
  host = `127.0.0.1:${server.port}`
})
after(() => server.stop())

/** Sends bytes as they are, which `fetch` would not, and returns the whole answer. */
const raw = (bytes, waitMs = 3000) => new Promise(resolve => {
  let answer = ''
  const socket = connect(server.port, '127.0.0.1', () => socket.write(bytes))
  const end = setTimeout(() => socket.destroy(), waitMs)
  socket.on('data', data => { answer += data.toString('latin1'); if (/^HTTP\/1.1 \d+/.test(answer) && answer.includes('\r\n\r\n')) setTimeout(() => socket.destroy(), 50) })
  socket.on('error', () => {})
  socket.on('close', () => { clearTimeout(end); resolve(answer) })
})
const status = answer => Number(answer.match(/^HTTP\/1.1 (\d+)/)?.[1] ?? 0)
const post = (path, body, headers = {}) => {
  const all = { Host: host, Origin: server.origin, Cookie: client.cookie, 'Content-Type': 'application/json', 'Content-Length': Buffer.byteLength(body), ...headers }
  return `POST ${path} HTTP/1.1\r\n${Object.entries(all).filter(([, v]) => v !== null).map(([k, v]) => `${k}: ${v}\r\n`).join('')}\r\n${body}`
}
const alive = async () => assert.ok(Array.isArray(await client.call('projects', { include_archived: false })))

test('listens on 127.0.0.1 only', async () => {
  const lines = execFileSync('ss', ['-Hltnp']).toString().split('\n').filter(line => line.includes(`pid=${server.pid},`))
  assert.equal(lines.length, 1)
  assert.match(lines[0], new RegExp(`\\s127\\.0\\.0\\.1:${server.port}\\s`))
  const outside = Object.values(networkInterfaces()).flat().filter(a => !a.internal && a.family === 'IPv4').map(a => a.address)
  for (const address of outside) {
    await assert.rejects(new Promise((resolve, reject) => connect({ port: server.port, host: address, timeout: 2000 }, resolve).on('error', reject).on('timeout', () => reject(Error('timeout')))))
  }
})

test('refuses a wrong key, host or origin on the wire', async () => {
  const body = '{"include_archived":false}'
  assert.equal(status(await raw(post('/api/projects', body))), 200)
  for (const [expected, headers] of [
    [401, { Cookie: null }], [401, { Cookie: client.cookie.replace(/.$/, c => c === '0' ? '1' : '0') }],
    [421, { Host: `rebind.example:${server.port}` }], [421, { Host: `localhost:${server.port}` }],
    [403, { Origin: 'http://rebind.example' }], [403, { Origin: null }], [403, { Origin: 'null' }],
  ]) assert.equal(status(await raw(post('/api/projects', body, headers))), expected, JSON.stringify(headers))
  assert.equal(status(await raw(`GET / HTTP/1.1\r\n\r\n`)), 400)
  assert.equal(status(await raw(`GET / HTTP/1.1\r\nHost: ${host}\r\nHost: rebind.example\r\n\r\n`)), 400)
})

test('refuses a WebSocket upgrade', async () => {
  const answer = await raw(`GET /events HTTP/1.1\r\nHost: ${host}\r\nOrigin: ${server.origin}\r\nCookie: ${client.cookie}\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n`)
  assert.equal(status(answer), 400)
})

test('refuses oversized requests and goes on', async () => {
  assert.equal(status(await raw(post('/api/projects', '', { 'Content-Length': 5e9 }))), 413)
  assert.equal(status(await raw(post('/api/projects', 'x'.repeat(1100000)))), 413)
  assert.equal(status(await raw(`GET / HTTP/1.1\r\nHost: ${host}\r\nX-Long: ${'a'.repeat(20000)}\r\n\r\n`)), 431)
  await alive()
})

test('refuses paths outside its list', async () => {
  for (const path of ['/../server', '/../../../../etc/passwd', '/%2e%2e/%2e%2e/etc/passwd', '/..%5c..%5cetc/passwd', '/page.css%00', '/open/', '/api/../api/import']) {
    const answer = await raw(`GET ${path} HTTP/1.1\r\nHost: ${host}\r\n\r\n`)
    assert.ok(status(answer) >= 400 && status(answer) < 500, `${path}: ${status(answer)}`)
    assert.ok(!answer.includes('root:'))
  }
})

test('bears malformed requests', async () => {
  for (const bytes of [
    'nonsense\r\n\r\n', '\x00\x01\x02\r\n\r\n', 'GET / HTTP/9.9\r\n\r\n', `POST /api/projects HTTP/1.1\r\nHost: ${host}\r\nContent-Length: -1\r\n\r\n`,
    `POST /api/projects HTTP/1.1\r\nHost: ${host}\r\nContent-Length: 5\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n`,
    post('/api/task', '{"id":'), post('/api/task', '['.repeat(100000)), post('/api/task', '{"id":"\\ud800"}'),
    post('/api/update_task_checked', '{"base":{},"task":{}}'), post('/api/move_task', '{"id":"x","lane_id":"y","index":-1}'),
    post('/api/move_task', '{"id":"x","lane_id":"y","index":99999999999999999999}'), post('/api/create_task', '{"lane_id":"\' OR 1=1 --","title":"x"}'),
  ]) {
    const answer = await raw(bytes)
    assert.ok(!answer.startsWith('HTTP/1.1 200') || /\{"error":\{|\{"ok":null\}/.test(answer), `${bytes.slice(-80)} -> ${answer.slice(-200)}`)
  }
  await alive()
})

test('a client that holds every connection is dropped, and others get in again', async () => {
  const held = await Promise.all(Array.from({ length: 200 }, () => new Promise(resolve => {
    const socket = connect(server.port, '127.0.0.1', () => { socket.write('GET / HTTP/1.1\r\n'); resolve(socket) })
    socket.on('error', () => resolve(socket))
  })))
  const from = Date.now()
  let waited
  while (waited === undefined && Date.now() - from < 45000) {
    // A new connection each time, because one that is already open would not notice.
    if (status(await raw(post('/api/projects', '{"include_archived":false}'), 1000)) === 200) waited = Date.now() - from
    else await sleep(100)
  }
  for (const socket of held) socket.destroy()
  console.log(`# answered after ${waited} ms with 200 unfinished connections`)
  assert.ok(waited < 15000, `waited ${waited}`)
  assert.equal(server.child.exitCode, null)
})

test('the ticket and the key stay out of the process list and the answers', async () => {
  const key = client.cookie.split('=')[1]
  const command = await readFile(`/proc/${server.pid}/cmdline`, 'utf8') + await readFile(`/proc/${server.pid}/environ`, 'utf8')
  assert.ok(!command.includes(key))
  assert.ok(!server.log.includes(key))
  const answer = await raw(`GET /open/${'0'.repeat(64)} HTTP/1.1\r\nHost: ${host}\r\n\r\n`)
  assert.equal(status(answer), 403)
  assert.ok(!answer.includes(key))
  const [first] = server.log.match(/http:\S+/g)
  assert.equal((await fetch(first, { redirect: 'manual' })).status, 403)
})

test('a new run has a new key', async () => {
  const second = await startServer({ scratch, from })
  const its = await openClient(second)
  assert.notEqual(its.cookie.split('=')[1], client.cookie.split('=')[1])
  await second.stop()
})

test('two writers at once: every edit is stored or reported as a conflict', async () => {
  const other = await openClient(server)
  const project = (await client.call('projects', { include_archived: false }))[0]
  const [task] = await client.call('tasks', { project_id: project.id })
  const stored = [], refused = []
  const write = async (writer, name) => {
    for (let i = 0; i < 100; i++) {
      const base = await writer.call('task', { id: task.id })
      await writer.call('update_task_checked', { base, task: { ...base, title: `${name} ${i}` } })
        .then(saved => stored.push(saved.title), e => { assert.equal(e.kind, 'conflict'); refused.push(e.current.title) })
    }
  }
  await Promise.all([write(client, 'one'), write(other, 'two')])
  assert.equal(stored.length + refused.length, 200)
  assert.ok(stored.length > 0)
  assert.equal((await client.call('task', { id: task.id })).title, stored.at(-1))
  console.log(`# ${stored.length} stored, ${refused.length} reported as conflicts`)
})

test('killed during saves, the file keeps every acknowledged save', async () => {
  let run = await startServer({ scratch, from })
  let missing = 0, written = 0
  for (let round = 0; round < 10; round++) {
    const writer = await openClient(run)
    const project = (await writer.call('projects', { include_archived: false }))[0]
    const [lane] = await writer.call('lanes', { project_id: project.id })
    const acknowledged = []
    const kill = sleep(20 + round * 13).then(() => run.stop('SIGKILL'))
    for (let i = 0; ; i++) {
      try { acknowledged.push((await writer.call('create_task', { lane_id: lane.id, title: `round ${round} task ${i}`, at_top: true })).id) } catch { break }
    }
    await kill
    run = await startServer({ scratch, file: run.file })
    const reader = await openClient(run)
    const ids = new Set((await reader.call('tasks', { project_id: project.id })).map(t => t.id))
    missing += acknowledged.filter(id => !ids.has(id)).length
    written += acknowledged.length
  }
  const check = execFileSync('python3', ['-c', 'import sqlite3,sys; print(sqlite3.connect("file:"+sys.argv[1]+"?mode=ro", uri=True).execute("pragma integrity_check").fetchone()[0])', run.file]).toString().trim()
  await run.stop()
  console.log(`# ${written} acknowledged saves over 10 kills, ${missing} missing, integrity ${check}`)
  assert.equal(missing, 0)
  assert.equal(check, 'ok')
  assert.ok(written > 20)
})
