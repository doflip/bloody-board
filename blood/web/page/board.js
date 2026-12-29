// What pkg/ui/web's host has no way to do: carry the model's calls to the server and the answers back,
// tell it when the file changed, and lend it a <textarea> for the notes, because the web host has no
// input for a multi-line field. No rule about tasks lives here.
import { hooks, started } from './host.js'

const NOTES_SLOT = 1
const FEED = { changed: 0, online: 1, locked: 2, offline: 3 }
const TIMEOUT_MS = 10000
const encoder = new TextEncoder()
const decoder = new TextDecoder()

const { exports: wasm, handle, send } = await started
const redraw = () => send()

function withBytes(text, use) {
  const bytes = encoder.encode(text)
  const at = wasm.blood_alloc(Math.max(bytes.length, 1), 16) >>> 0
  new Uint8Array(wasm.memory.buffer, at, bytes.length).set(bytes)
  try { return use(at, bytes.length) } finally { wasm.blood_free(at, Math.max(bytes.length, 1)) }
}

function readText(read, length) {
  const at = wasm.blood_alloc(Math.max(length, 1), 16) >>> 0
  try {
    read(handle, at, length)
    return decoder.decode(new Uint8Array(wasm.memory.buffer, at, length))
  } finally { wasm.blood_free(at, Math.max(length, 1)) }
}

const post = (method, body) => fetch(`/api/${method}`, {
  method: 'POST', headers: { 'content-type': 'application/json' }, body,
  redirect: 'error', signal: AbortSignal.timeout(TIMEOUT_MS),
})

// Calls go out one at a time, in the order the model made them.
let calling = false
async function sendCalls() {
  if (calling) return
  calling = true
  for (let size; (size = wasm.board_call_size(handle)) > 0;) {
    const call = readText(wasm.board_take_call, size)
    const [serial, method] = call.split('\n', 2)
    const args = call.slice(serial.length + method.length + 2)
    let status = 0, answer = ''
    try {
      const response = await post(method, args)
      answer = await response.text()
      status = response.status
    } catch { /* Status 0 tells the model that no answer came. */ }
    withBytes(answer, (at, length) => wasm.board_answer(handle, Number(serial), status, at, length))
    redraw()
  }
  calling = false
}

const feed = what => {
  // Not toISOString, which gives the date in UTC.
  withBytes(new Date().toLocaleDateString('sv'), (at, length) => wasm.board_today(handle, at, length))
  wasm.board_feed(handle, FEED[what])
  redraw()
}
function listen() {
  const events = new EventSource('/events')
  events.onopen = () => feed('online')
  events.addEventListener('changed', () => feed('changed'))
  events.onerror = async () => {
    events.close()
    // The event stream doesn't say why it failed. A restarted server refuses the old key with 401.
    const { status } = await post('data_version', '{}').catch(() => ({ status: 0 }))
    feed(status === 401 ? 'locked' : 'offline')
    setTimeout(listen, 1000)
  }
}

const notes = document.createElement('textarea')
notes.id = 'notes'
notes.ariaLabel = 'Notes'
notes.spellcheck = false
notes.hidden = true
document.getElementById('surface').append(notes)
let notesRevision = -1
notes.oninput = () => { withBytes(notes.value, (at, length) => wasm.board_edit_notes(handle, at, length)); redraw() }
notes.onkeydown = event => {
  event.stopPropagation()
  if (event.isComposing) return
  if (event.key === 'Escape' || (event.key === 'Enter' && event.ctrlKey)) {
    event.preventDefault()
    wasm.board_notes_key(handle, event.key === 'Enter')
    redraw()
  }
}
for (const type of ['pointerdown', 'pointermove', 'wheel']) notes.addEventListener(type, event => event.stopPropagation())

function placeNotes(frame) {
  const place = frame.surfaces.find(({ slotId, visible }) => slotId === NOTES_SLOT && visible)
  notes.hidden = !place
  if (!place) { notesRevision = -1; return }
  const [x, y, w, h] = place.rect
  notes.style.transform = `translate(${x}px, ${y}px)`
  notes.style.width = `${w}px`
  notes.style.height = `${h}px`
  const revision = wasm.board_notes_revision(handle)
  if (revision !== notesRevision) {
    notesRevision = revision
    notes.value = readText(wasm.board_read_notes, wasm.board_notes_size(handle))
  }
}

hooks.frame = frame => { placeNotes(frame); sendCalls() }
addEventListener('beforeunload', event => { if (wasm.board_has_unsaved(handle)) event.preventDefault() })
// The fonts are part of the painted text, so paint again once they are here.
await Promise.all(['400 14px Inter', '600 14px Inter', '700 14px Inter', '14px "Plex Mono"'].map(font => document.fonts.load(font)))
// Without this no key works before the first click.
document.getElementById('surface').focus({ preventScroll: true })
redraw()
listen()
