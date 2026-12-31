#!/usr/bin/env node
import { execFileSync, spawn } from 'node:child_process'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'

const ROOT = path.resolve(import.meta.dirname, '..')
const OUT_PATH = path.join(ROOT, 'bench', 'results.json')
const HISTORY_PATH = path.join(ROOT, 'bench', 'history.jsonl')
const BB_SERVER = path.join(ROOT, 'blood', 'target', 'bb-server')
const RATTLEBOARD_BIN = process.env.RATTLEBOARD_BIN || 'rattleboard'
const OPENBOARD_BIN = path.join(ROOT, 'core', 'target', 'release', 'openboard')

const COUNT = Number(process.argv[2] || 5000)
const SAMPLES = Number(process.argv[3] || 10)

function percentile(sorted, p) {
  if (sorted.length === 0) return 0
  const idx = Math.min(sorted.length - 1, Math.floor((p / 100) * sorted.length))
  return Number(sorted[idx].toFixed(2))
}

function stats(samples) {
  const sorted = [...samples].sort((a, b) => a - b)
  return {
    p50_ms: percentile(sorted, 50),
    p95_ms: percentile(sorted, 95),
    avg_ms: Number((samples.reduce((a, b) => a + b, 0) / Math.max(1, samples.length)).toFixed(2)),
  }
}

function readVmHwmMb(pid) {
  try {
    const txt = fs.readFileSync(`/proc/${pid}/status`, 'utf8')
    const m = txt.match(/VmHWM:\s+(\d+)\s+kB/)
    return m ? Number((Number(m[1]) / 1024).toFixed(1)) : null
  } catch {
    return null
  }
}

function gitCommit() {
  try {
    return execFileSync('git', ['-C', ROOT, 'rev-parse', '--short', 'HEAD'], { encoding: 'utf8' }).trim()
  } catch {
    return 'unknown'
  }
}

// Persistent stdio MCP client for 1-to-1 comparison across Rattleboard & OpenBoard (and Bloody Board HTTP)
class McpClient {
  constructor(bin, args, env) {
    this.proc = spawn(bin, args, { env, stdio: ['pipe', 'pipe', 'ignore'] })
    this.nextId = 1
    this.pending = new Map()
    this.buf = ''
    this.proc.stdout.on('data', (chunk) => {
      this.buf += chunk.toString('utf8')
      let nl
      while ((nl = this.buf.indexOf('\n')) !== -1) {
        const line = this.buf.slice(0, nl).trim()
        this.buf = this.buf.slice(nl + 1)
        if (!line) continue
        try {
          const msg = JSON.parse(line)
          if (msg.id != null && this.pending.has(msg.id)) {
            const { resolve, reject } = this.pending.get(msg.id)
            this.pending.delete(msg.id)
            if (msg.error) reject(new Error(msg.error.message || JSON.stringify(msg.error)))
            else resolve(msg.result)
          }
        } catch {}
      }
    })
  }

  call(method, params = {}) {
    const id = this.nextId++
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject })
      this.proc.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', id, method, params })}\n`)
    })
  }

  async init() {
    await this.call('initialize', {
      protocolVersion: '2025-11-25',
      capabilities: {},
      clientInfo: { name: 'bb-bench', version: '0.1.0' },
    })
    this.proc.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', method: 'notifications/initialized', params: {} })}\n`)
  }

  tool(name, args = {}) {
    return this.call('tools/call', { name, arguments: args })
  }

  close() {
    this.proc.kill('SIGTERM')
  }
}

async function benchBloodyBoard(n) {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'bb-bench-'))
  const port = 18195
  const base = `http://127.0.0.1:${port}`
  const proc = spawn(BB_SERVER, ['serve'], {
    env: { ...process.env, BB_DATA: tmp, BB_PORT: String(port), BB_WEB: path.join(ROOT, 'web', 'dist') },
    stdio: 'ignore',
  })

  try {
    const t0 = performance.now()
    let health = { version: '0.1.0', blood_version: '0.0.25' }
    for (let i = 0; i < 60; i++) {
      try {
        const r = await fetch(`${base}/api/health`)
        if (r.ok) {
          health = await r.json()
          break
        }
      } catch {}
      await new Promise((r) => setTimeout(r, 25))
    }
    const coldStartMs = Number((performance.now() - t0).toFixed(1))

    await fetch(`${base}/api/projects`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ name: 'Bench', key: 'BN' }),
    })

    const createStart = performance.now()
    for (let i = 1; i <= n; i++) {
      await fetch(`${base}/api/tasks`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          project: 'BN',
          title: `Benchmark task ${i} alpha beta`,
          priority: i % 2 === 0 ? 'high' : 'medium',
        }),
      })
    }
    const createTotalMs = performance.now() - createStart
    const createPerSec = Number(((n / createTotalMs) * 1000).toFixed(1))

    const listSamples = []
    for (let i = 0; i < SAMPLES; i++) {
      const s = performance.now()
      await fetch(`${base}/api/projects/BN/tasks`)
      listSamples.push(performance.now() - s)
    }

    const searchSamples = []
    for (let i = 0; i < SAMPLES; i++) {
      const s = performance.now()
      await fetch(`${base}/api/search?q=alpha&project=BN`)
      searchSamples.push(performance.now() - s)
    }

    const detailSamples = []
    for (let i = 1; i <= Math.min(SAMPLES, n); i++) {
      const s = performance.now()
      await fetch(`${base}/api/tasks/BN-${i}`)
      detailSamples.push(performance.now() - s)
    }

    const updateSamples = []
    for (let i = 1; i <= Math.min(SAMPLES, n); i++) {
      const s = performance.now()
      await fetch(`${base}/api/tasks/BN-${i}`, {
        method: 'PATCH',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ lane: 'In Progress' }),
      })
      updateSamples.push(performance.now() - s)
    }

    const claimSamples = []
    for (let i = 1; i <= Math.min(SAMPLES, n); i++) {
      const s = performance.now()
      const cr = await fetch(`${base}/api/tasks/BN-${i}/claim`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ agent: 'bench' }),
      })
      const cdata = await cr.json()
      if (cdata.claim) {
        await fetch(`${base}/api/tasks/BN-${i}/release`, {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ agent: 'bench', claim: cdata.claim }),
        })
      }
      claimSamples.push(performance.now() - s)
    }

    const archiveSamples = []
    for (let i = 1; i <= Math.min(SAMPLES, n); i++) {
      const s = performance.now()
      await fetch(`${base}/api/tasks/BN-${i}/archive`, { method: 'POST' })
      await fetch(`${base}/api/tasks/BN-${i}/restore`, { method: 'POST' })
      archiveSamples.push(performance.now() - s)
    }

    const linkSamples = []
    for (let i = 1; i <= Math.min(SAMPLES, Math.max(1, n - 1)); i++) {
      const s = performance.now()
      const lr = await fetch(`${base}/api/tasks/BN-${i}/links`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ kind: 'blocks', target: `BN-${i + 1}` }),
      })
      const ldata = await lr.json()
      if (ldata.link?.id) {
        await fetch(`${base}/api/links/${ldata.link.id}`, { method: 'DELETE' })
      }
      linkSamples.push(performance.now() - s)
    }

    // S10: Live Event Push (SSE /api/events)
    const sseSamples = []
    let sseStatus = 'unimplemented'
    try {
      const ac = new AbortController()
      const sseRes = await fetch(`${base}/api/events`, { signal: ac.signal })
      if (sseRes.ok && sseRes.body) {
        sseStatus = 'ok'
        const reader = sseRes.body.getReader()
        const dec = new TextDecoder()
        let buf = ''
        const waitEvent = (matchText) =>
          new Promise(async (resolve) => {
            while (true) {
              if (buf.includes(matchText)) {
                buf = ''
                return resolve()
              }
              const { value, done } = await reader.read()
              if (done) return resolve()
              buf += dec.decode(value, { stream: true })
            }
          })
        await waitEvent('event: ready')
        for (let i = 0; i < Math.min(SAMPLES, 10); i++) {
          const s = performance.now()
          const p = waitEvent('event: task.updated')
          await fetch(`${base}/api/tasks`, {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ project: 'BN', title: `SSE probe ${i}` }),
          })
          await p
          sseSamples.push(performance.now() - s)
        }
        ac.abort()
      }
    } catch {}

    const rssMb = readVmHwmMb(proc.pid)
    return {
      health,
      metrics: {
        name: 'Bloody Board',
        impl: 'Blood + bsqlite (HTTP)',
        status: 'ok',
        tasks: n,
        cold_start_ms: coldStartMs,
        create_per_sec: createPerSec,
        list: stats(listSamples),
        search: stats(searchSamples),
        detail: stats(detailSamples),
        update: stats(updateSamples),
        claim_release: stats(claimSamples),
        archive_restore: stats(archiveSamples),
        links: stats(linkSamples),
        links_status: 'ok',
        sse: sseSamples.length > 0 ? stats(sseSamples) : null,
        sse_status: sseStatus,
        peak_rss_mb: rssMb,
      },
    }
  } finally {
    proc.kill('SIGTERM')
    fs.rmSync(tmp, { recursive: true, force: true })
  }
}

async function benchMcpApp({ name, impl, bin, storePath, initStore, envVar, n }) {
  initStore(storePath)
  const env = { ...process.env, [envVar]: storePath }
  const t0 = performance.now()
  const mcp = new McpClient(bin, ['mcp'], env)
  try {
    await mcp.init()
    const coldStartMs = Number((performance.now() - t0).toFixed(1))

    const createStart = performance.now()
    for (let i = 1; i <= n; i++) {
      await mcp.tool('create_task', {
        project: 'BN',
        title: `Benchmark task ${i} alpha beta`,
        priority: i % 2 === 0 ? 'high' : 'medium',
      })
    }
    const createTotalMs = performance.now() - createStart
    const createPerSec = Number(((n / createTotalMs) * 1000).toFixed(1))

    const listSamples = []
    for (let i = 0; i < SAMPLES; i++) {
      const s = performance.now()
      await mcp.tool('list_tasks', { project: 'BN' })
      listSamples.push(performance.now() - s)
    }

    const searchSamples = []
    for (let i = 0; i < SAMPLES; i++) {
      const s = performance.now()
      await mcp.tool('search_tasks', { query: 'alpha' })
      searchSamples.push(performance.now() - s)
    }

    const detailSamples = []
    for (let i = 1; i <= Math.min(SAMPLES, n); i++) {
      const s = performance.now()
      await mcp.tool('get_task', { id: `BN-${i}` })
      detailSamples.push(performance.now() - s)
    }

    const updateSamples = []
    for (let i = 1; i <= Math.min(SAMPLES, n); i++) {
      const s = performance.now()
      await mcp.tool('update_task', { id: `BN-${i}`, status: 'doing' })
      updateSamples.push(performance.now() - s)
    }

    const claimSamples = []
    for (let i = 1; i <= Math.min(SAMPLES, n); i++) {
      const s = performance.now()
      const res = await mcp.tool('claim_task', { id: `BN-${i}`, agent: 'bench' })
      const text = res?.content?.[0]?.text || '{}'
      let parsed = {}
      try {
        parsed = JSON.parse(text)
      } catch {}
      if (parsed.claim) {
        await mcp.tool('release_task', { id: `BN-${i}`, agent: 'bench', claim: parsed.claim })
      }
      claimSamples.push(performance.now() - s)
    }

    const archiveSamples = []
    for (let i = 1; i <= Math.min(SAMPLES, n); i++) {
      const s = performance.now()
      await mcp.tool('archive_task', { id: `BN-${i}` })
      await mcp.tool('restore_task', { id: `BN-${i}` })
      archiveSamples.push(performance.now() - s)
    }

    const linkSamples = []
    for (let i = 1; i <= Math.min(SAMPLES, Math.max(1, n - 1)); i++) {
      const s = performance.now()
      const lr = await mcp.tool('link_task', { id: `BN-${i}`, kind: 'blocks', target: `BN-${i + 1}` })
      let lid = null
      try {
        const parsed = JSON.parse(lr?.content?.[0]?.text || '{}')
        lid = parsed.id ?? parsed.link?.id ?? null
      } catch {}
      if (lid) {
        await mcp.tool('unlink_task', { link_id: lid })
      }
      linkSamples.push(performance.now() - s)
    }

    const rssMb = readVmHwmMb(mcp.proc.pid)
    return {
      name,
      impl,
      status: 'ok',
      tasks: n,
      cold_start_ms: coldStartMs,
      create_per_sec: createPerSec,
      list: stats(listSamples),
      search: stats(searchSamples),
      detail: stats(detailSamples),
      update: stats(updateSamples),
      claim_release: stats(claimSamples),
      archive_restore: stats(archiveSamples),
      links: stats(linkSamples),
      links_status: 'ok',
      sse_status: 'n/a',
      peak_rss_mb: rssMb,
    }
  } finally {
    mcp.close()
  }
}

async function main() {
  const cpus = os.cpus()
  const system = {
    cpu: cpus[0]?.model || 'unknown',
    cores: cpus.length,
    ram_gb: Number((os.totalmem() / 1024 ** 3).toFixed(1)),
    platform: `${os.platform()} ${os.release()}`,
    timestamp: new Date().toISOString(),
  }

  console.log(`Running 1-to-1 benchmarks (N=${COUNT}, samples=${SAMPLES})...`)
  const bbRun = await benchBloodyBoard(COUNT)
  console.log('Bloody Board:', bbRun.metrics.status)

  const rbTmp = fs.mkdtempSync(path.join(os.tmpdir(), 'rb-bench-'))
  let rb
  try {
    rb = await benchMcpApp({
      name: 'Rattleboard',
      impl: 'Rattle + JSONL (MCP)',
      bin: RATTLEBOARD_BIN,
      storePath: path.join(rbTmp, 'board.jsonl'),
      envVar: 'RATTLEBOARD_STORE',
      n: COUNT,
      initStore: (p) => {
        execFileSync(RATTLEBOARD_BIN, ['project-add', 'Bench', '--key', 'BN'], {
          env: { ...process.env, RATTLEBOARD_STORE: p },
          stdio: 'ignore',
        })
      },
    })
  } finally {
    fs.rmSync(rbTmp, { recursive: true, force: true })
  }
  console.log('Rattleboard:', rb.status)

  const obTmp = fs.mkdtempSync(path.join(os.tmpdir(), 'ob-bench-'))
  let ob
  try {
    ob = await benchMcpApp({
      name: 'OpenBoard',
      impl: 'Rust + SQLite (MCP)',
      bin: OPENBOARD_BIN,
      storePath: path.join(obTmp, 'openboard.sqlite'),
      envVar: 'OPENBOARD_STORE',
      n: COUNT,
      initStore: (p) => {
        fs.writeFileSync(p, '')
        execFileSync(OPENBOARD_BIN, ['--store', p, 'project-add', 'Bench', '--key', 'BN'], { stdio: 'ignore' })
      },
    })
  } finally {
    fs.rmSync(obTmp, { recursive: true, force: true })
  }
  console.log('OpenBoard:', ob.status)

  const runEntry = {
    timestamp: system.timestamp,
    app_version: bbRun.health?.version || '0.1.0',
    blood_version: bbRun.health?.blood_version || '0.0.25',
    git_commit: gitCommit(),
    count: COUNT,
    samples: SAMPLES,
    system,
    results: [bbRun.metrics, rb, ob],
  }

  fs.appendFileSync(HISTORY_PATH, `${JSON.stringify(runEntry)}\n`)
  const history = fs
    .readFileSync(HISTORY_PATH, 'utf8')
    .trim()
    .split('\n')
    .filter(Boolean)
    .map((line) => JSON.parse(line))

  const report = {
    available: true,
    ...runEntry,
    history: history.slice(-50).reverse(),
  }
  fs.writeFileSync(OUT_PATH, JSON.stringify(report, null, 2))
  console.log(`Wrote ${OUT_PATH} (${history.length} total runs in timeline)`)
}

main()
