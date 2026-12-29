// Starts the built server on a copy of a data file, and talks to it as a second program would.
import { spawn } from 'node:child_process'
import { copyFile, mkdtemp } from 'node:fs/promises'
import { join } from 'node:path'

const out = new URL('../target/out/', import.meta.url).pathname

export async function startServer({ scratch, from, file, port = 0 }) {
  file ??= join(await mkdtemp(join(scratch, 'board-')), 'board.db')
  if (from) await copyFile(from, file)
  const child = spawn(`${out}bloody-board-web`, ['serve', file, `${out}page`, String(port)], { stdio: ['ignore', 'ignore', 'pipe'] })
  const server = { child, pid: child.pid, file, log: '' }
  await new Promise((resolve, reject) => {
    child.stderr.on('data', data => { server.log += data; if (server.log.includes('/open/')) resolve() })
    child.once('exit', code => reject(Error(`The server ended with ${code}: ${server.log}`)))
  })
  server.link = () => server.log.match(/http:\S+/g).at(-1)
  server.origin = new URL(server.link()).origin
  server.port = Number(new URL(server.link()).port)
  server.stop = (signal = 'SIGTERM') => new Promise(resolve => {
    if (child.exitCode !== null || child.signalCode) return resolve()
    child.once('exit', resolve)
    child.kill(signal)
  })
  return server
}

/** A client with its own cookie: the other writer in the tests. */
export async function openClient(server) {
  const response = await fetch(server.link(), { redirect: 'manual' })
  const cookie = response.headers.get('set-cookie')?.split(';')[0]
  if (!cookie) throw Error(`No cookie: ${response.status} ${await response.text()}`)
  const call = async (method, args = {}) => {
    const answer = await fetch(`${server.origin}/api/${method}`, {
      method: 'POST', body: JSON.stringify(args),
      headers: { 'content-type': 'application/json', origin: server.origin, cookie },
    })
    const body = await answer.json()
    if (body.error) throw Object.assign(Error(body.error.message), body.error)
    return body.ok
  }
  return { cookie, call }
}
