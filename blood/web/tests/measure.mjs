// Measures the built trial and prints JSON. Run it with nothing else busy.
// Usage: SCRATCH=/some/folder BOARD=sample.db BIG=big.db node measure.mjs [size load key scroll rest]
import { readFile, readdir } from 'node:fs/promises'
import { brotliCompressSync, gzipSync } from 'node:zlib'
import { openBrowser, sleep, until } from './browser.mjs'
import { startServer } from './server.mjs'

const { SCRATCH: scratch, BOARD: sample, BIG: big } = process.env
const out = new URL('../target/out/', import.meta.url).pathname
const wanted = process.argv.slice(2)
const want = part => !wanted.length || wanted.includes(part)
const spread = numbers => {
  const sorted = [...numbers].sort((a, b) => a - b)
  const at = share => Number(sorted[Math.min(sorted.length - 1, Math.floor(share * sorted.length))].toFixed(1))
  return { count: sorted.length, median: at(0.5), p95: at(0.95), max: at(1) }
}
const report = (name, value) => console.log(JSON.stringify({ [name]: value }))

if (want('size')) {
  const sizes = {}
  for (const name of await readdir(`${out}page`)) {
    const bytes = await readFile(`${out}page/${name}`)
    sizes[name] = [bytes.length, gzipSync(bytes, { level: 9 }).length, brotliCompressSync(bytes).length]
  }
  sizes.total = Object.values(sizes).reduce((sum, row) => sum.map((n, i) => n + row[i]), [0, 0, 0])
  sizes['bloody-board-web (not sent)'] = [(await readFile(`${out}bloody-board-web`)).length]
  report('bytes: raw, gzip -9, brotli 11', sizes)
}

// Runs in the page before its own scripts. `paints` gets one entry per frame Blood painted.
const PROBE = `
  window.usable = new Promise(done => {
    const seen = new MutationObserver(() => {
      if (!document.querySelector('#access button[aria-label*="-1 "]')) return
      seen.disconnect()
      requestAnimationFrame(() => requestAnimationFrame(() => done(performance.now())))
    })
    seen.observe(document, { childList: true, subtree: true, attributes: true, attributeFilter: ['aria-label'] })
  })
  window.keys = []
  // A frame callback runs before the paint, and a message posted from it arrives after.
  addEventListener('keydown', e => requestAnimationFrame(() => {
    const { port1, port2 } = new MessageChannel()
    port1.onmessage = () => window.keys.push(performance.now() - e.timeStamp)
    port2.postMessage(0)
  }), true)
  window.watchFrames = () => {
    const frames = window.frames_ = []
    let last = performance.now()
    const tick = now => { frames.push(now - last); last = now; if (window.frames_ === frames) requestAnimationFrame(tick) }
    requestAnimationFrame(tick)
  }
  window.endFrames = () => { const frames = window.frames_; window.frames_ = null; return frames.slice(2) }`

const rect = (page, part) => page.run(`(() => { const b = [...document.querySelectorAll('#access button')].find(b => b.ariaLabel.includes(${JSON.stringify(part)}))
  if (!b) return null; const r = b.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 } })()`)

const cpuTicks = async pid => { const f = (await readFile(`/proc/${pid}/stat`, 'utf8')).split(') ')[1].split(' '); return Number(f[11]) + Number(f[12]) }
const pss = async pid => Number((await readFile(`/proc/${pid}/smaps_rollup`, 'utf8')).match(/^Pss:\s+(\d+)/m)[1]) / 1024

for (const [name, from] of want('load') || want('key') || want('scroll') || want('rest') ? [['56 tasks', sample], ['2000 tasks', big]] : []) {
  const server = await startServer({ scratch, from })
  const browser = await openBrowser({ scratch })
  try {
    const open = async url => {
      const page = await browser.newPage()
      await page.send('Page.addScriptToEvaluateOnNewDocument', { source: PROBE })
      await page.goto(url)
      await until('the board is usable', () => page.run('window.usable?.then(() => true)').catch(() => false), 15000)
      return page
    }
    const page = await open(server.link())
    await sleep(1000)

    if (want('load')) {
      const times = []
      for (let i = 0; i < 15; i++) {
        const next = await open(`${server.origin}/`)
        times.push(await next.run('window.usable'))
        await next.send('Page.close')
      }
      report(`${name}: ms from navigation to a usable board`, spread(times))
    }

    if (want('key')) {
      await page.send('Page.bringToFront')
      await page.run('window.keys = []')
      for (let i = 0; i < 100; i++) { await page.key(i % 2 ? 'ArrowUp' : 'ArrowDown'); await sleep(30) }
      report(`${name}: ms from arrow key to painted focus (Blood paints)`, spread(await page.run('window.keys')))
      await page.key('Enter')
      await until('the panel is open', () => page.run(`document.activeElement.ariaLabel === 'Title'`))
      await page.run('window.keys = []')
      for (let i = 0; i < 100; i++) { await page.key('abcdefghij'[i % 10]); await sleep(30) }
      report(`${name}: ms from letter key to painted title`, spread(await page.run('window.keys')))
      await page.click(1000, 600)
      await page.run(`document.getElementById('notes').focus(); window.keys = []`)
      for (let i = 0; i < 100; i++) { await page.key('abcdefghij'[i % 10]); await sleep(30) }
      report(`${name}: ms from letter key to painted notes`, spread(await page.run('window.keys')))
      await page.send('Page.close')
    }

    if (want('scroll')) {
      const roll = await open(`${server.origin}/`)
      await roll.send('Page.bringToFront')
      await sleep(500)
      await roll.send('Performance.enable')
      const busy = async () => (await roll.send('Performance.getMetrics')).metrics.find(m => m.name === 'TaskDuration').value * 1000
      const frames = async work => {
        await roll.run('watchFrames()')
        const worked = await busy(), end = Date.now() + 5000
        for (let i = 0; Date.now() < end; i++) { await work(i); await sleep(6) }
        const total = await busy() - worked, numbers = await roll.run('endFrames()')
        return Object.assign(numbers, { work: Number((total / numbers.length).toFixed(1)) })
      }
      for (let round = 1; round <= 3; round++) {
        const idle = await frames(async () => {})
        const wheel = await frames(i => roll.mouse('mouseWheel', 400, 400, { deltaX: 0, deltaY: i % 300 < 150 ? 60 : -60 }))
        const card = await roll.run(`(() => { const r = [...document.querySelectorAll('#access button')].filter(b => / \\w+-\\d+ /.test(b.ariaLabel))[1].getBoundingClientRect(); return { x: r.x + 60, y: r.y + 20 } })()`)
        await roll.mouse('mouseMoved', card.x, card.y)
        await roll.mouse('mousePressed', card.x, card.y, { button: 'left', clickCount: 1 })
        const drag = await frames(i => roll.mouse('mouseMoved', 640 + 250 * Math.sin(i / 25), 420 + 200 * Math.cos(i / 17), { button: 'left', buttons: 1 }))
        await roll.key('Escape')
        await roll.mouse('mouseReleased', 640, 420, { button: 'left', clickCount: 1 })
        for (const [what, numbers] of [['idle', idle], ['scrolling a lane', wheel], ['dragging', drag]]) {
          report(`${name}: ms between frames, ${what}, round ${round}`, { ...spread(numbers), over20ms: numbers.filter(n => n > 20).length, 'main thread ms per frame': numbers.work })
        }
      }
      await roll.send('Page.close')
    }

    if (want('rest')) {
      // One tab only, so that the largest renderer is the board's.
      const still = await open(`${server.origin}/`)
      await page.send('Page.close').catch(() => {})
      await still.send('Page.bringToFront')
      await sleep(5000)
      const { processInfo } = await browser.send('SystemInfo.getProcessInfo')
      const mine = { server: server.pid }
      for (const { id, type } of processInfo) if (type === 'renderer' || type === 'GPU') mine[type === 'GPU' ? 'GPU process' : `renderer ${id}`] = id
      const memory = {}, before = {}
      for (const [who, pid] of Object.entries(mine)) { memory[who] = Number((await pss(pid)).toFixed(1)); before[who] = await cpuTicks(pid) }
      memory['JavaScript heap'] = Number(((await still.run('performance.memory.usedJSHeapSize')) / 1048576).toFixed(1))
      memory.WebAssembly = await still.run(`import('./host.js').then(m => m.started).then(s => s.exports.memory.buffer.byteLength / 1048576)`)
      report(`${name}: MiB (PSS)`, memory)
      await sleep(30000)
      const cpu = {}
      for (const [who, pid] of Object.entries(mine)) {
        // The browser ends its spare renderers when it likes.
        const now = await cpuTicks(pid).catch(() => null)
        if (now !== null) cpu[who] = Number(((now - before[who]) / 100 / 30 * 100).toFixed(2))
      }
      report(`${name}: % of one CPU over 30 idle seconds`, cpu)
    }
  } finally {
    await browser.close()
    await server.stop()
  }
}
