// The board in a real headless Chromium against the real server, with a second writer.
// Usage: SCRATCH=/some/folder BOARD=/path/to/sample.db node --test page.test.mjs
import assert from 'node:assert/strict'
import { after, before, beforeEach, test } from 'node:test'
import { openBrowser, sleep, until } from './browser.mjs'
import { openClient, startServer } from './server.mjs'

const { SCRATCH: scratch, BOARD: from, SHOTS: shots } = process.env
let browser, server, other, page, project, lanes

before(async () => { browser = await openBrowser({ scratch }) })
after(async () => {
  await server?.stop()
  await browser.close()
})

beforeEach(async () => {
  await server?.stop()
  server = await startServer({ scratch, from })
  other = await openClient(server)
  project = (await other.call('projects', { include_archived: false }))[0]
  lanes = await other.call('lanes', { project_id: project.id })
  page = await browser.newPage()
  await page.goto(server.link())
  await card('OB-1 ')
})

const names = () => page.run(`[...document.querySelectorAll('#access button, #access-overlay button')].map(b => b.ariaLabel)`)
const rectOf = part => page.run(`(() => {
  const b = [...document.querySelectorAll('#access button, #access-overlay button, #access input, #notes:not([hidden])')].find(b => b.ariaLabel?.includes(${JSON.stringify(part)}))
  if (!b) return null
  const r = b.getBoundingClientRect()
  return { x: r.x, y: r.y, w: r.width, h: r.height, cx: r.x + r.width / 2, cy: r.y + r.height / 2 }
})()`)
const card = part => until(`"${part}" is on the page`, () => rectOf(part))
const press = async part => { const r = await card(part); await page.click(r.cx, r.cy) }
const focused = () => page.run('document.activeElement.ariaLabel ?? document.activeElement.id')
const value = name => page.run(`[...document.querySelectorAll('input, textarea')].find(i => i.ariaLabel === ${JSON.stringify(name)})?.value`)
const tasks = () => other.call('tasks', { project_id: project.id })
const inLane = async at => (await tasks()).filter(t => t.lane_id === lanes[at].id).map(t => t.number)
const taskNo = async number => (await tasks()).find(t => t.number === number)
const shot = name => shots && page.shot(`${shots}/${name}.png`)

async function drag(from, to, { release = true, steps = 12 } = {}) {
  await page.mouse('mouseMoved', from.x, from.y)
  await page.mouse('mousePressed', from.x, from.y, { button: 'left', clickCount: 1 })
  for (let i = 1; i <= steps; i++) {
    await page.mouse('mouseMoved', from.x + (to.x - from.x) * i / steps, from.y + (to.y - from.y) * i / steps, { button: 'left', buttons: 1 })
  }
  if (release) await page.mouse('mouseReleased', to.x, to.y, { button: 'left', clickCount: 1 })
}

async function openPanel(part) {
  await press(part)
  await until('the title has the focus', async () => await focused() === 'Title')
}

test('shows the project from the data file, in order', async () => {
  const cards = (await names()).filter(name => /^\S+ OB-\d+ /.test(name)).map(name => Number(name.match(/OB-(\d+)/)[1]))
  const first = await inLane(0), second = await inLane(1)
  assert.deepEqual(cards.slice(0, first.length), first)
  assert.deepEqual(cards.slice(first.length, first.length + second.length), second.slice(0, cards.length - first.length))
  assert.deepEqual(page.errors(), [])
  await shot('board')
})

test('drags a card between lanes and within one, and saves it', async () => {
  const one = await card('OB-1 '), seven = await card('OB-8 ')
  await drag({ x: one.cx, y: one.y + 20 }, { x: seven.cx, y: seven.y + 10 }, { release: false })
  await sleep(100)
  await shot('drag')
  await page.mouse('mouseReleased', seven.cx, seven.y + 10, { button: 'left', clickCount: 1 })
  await until('the core has the move', async () => (await inLane(1)).includes(1))
  assert.deepEqual((await inLane(1)).slice(0, 3), [7, 1, 8])

  const two = await card('OB-2 '), four = await card('OB-4 ')
  await drag({ x: two.cx, y: two.y + 20 }, { x: four.cx, y: four.y + four.h - 5 })
  await until('the core has the second move', async () => (await inLane(0))[0] === 3)
  assert.deepEqual(await inLane(0), [3, 4, 2, 5, 6])
})

test('Escape cancels a drag', async () => {
  const start = await tasks()
  const one = await card('OB-1 '), seven = await card('OB-7 ')
  await drag({ x: one.cx, y: one.y + 20 }, { x: seven.cx, y: seven.y + 10 }, { release: false })
  await page.key('Escape')
  await page.mouse('mouseMoved', seven.cx, seven.y + 40, { button: 'left', buttons: 1 })
  await page.mouse('mouseReleased', seven.cx, seven.y + 40, { button: 'left', clickCount: 1 })
  await sleep(400)
  assert.deepEqual(await tasks(), start)
  assert.equal(await value('Title'), undefined, 'the release opened the card')
})

test('edits title, notes, due date, type, priority and status', async () => {
  await openPanel('OB-4 ')
  await shot('panel')
  await page.key('a', { ctrl: true })
  await page.type('Preview notes')
  await press('Notes')
  await page.type('First line\nSecond line')
  await press('Due date')
  await page.type('2027-02-03')
  await shot('panel-unsaved')
  await page.key('Enter')
  await until('the text is saved', async () => (await taskNo(4)).due_date === '2027-02-03')
  for (const [menu, choice] of [['Type ', 'Bug'], ['Priority ', 'Urgent'], ['Status ', 'Review']]) {
    await press(menu)
    await sleep(60)
    if (menu === 'Type ') await shot('panel-menu')
    await until('the menu is open', async () => (await names()).includes(choice))
    const r = await page.run(`(() => { const r = [...document.querySelectorAll('#access-overlay button')].find(b => b.ariaLabel === '${choice}').getBoundingClientRect(); return [r.x + 20, r.y + 10] })()`)
    await page.click(...r)
    await until(`${choice} is chosen`, async () => (await names()).includes(`${menu}${choice}`))
  }
  await until('the status is saved', async () => (await taskNo(4)).lane_id === lanes[3].id)
  const task = await taskNo(4)
  assert.equal(task.title, 'Preview notes')
  assert.equal(task.notes, 'First line\nSecond line')
  assert.equal(task.kind, 'bug')
  assert.equal(task.priority, 'urgent')
})

test('a bad date is refused in words and the text stays', async () => {
  await openPanel('OB-4 ')
  await press('Due date')
  await page.type('2027-13-40')
  await page.key('Enter')
  await sleep(400)
  assert.equal(await value('Due date'), '2027-13-40')
  assert.equal((await taskNo(4)).due_date, null)
  await shot('panel-refused')
})

test('a conflict shows both values and writes nothing until one is chosen', async () => {
  await openPanel('OB-4 ')
  await page.type(' mine')
  const task = await taskNo(4)
  await other.call('update_task_checked', { base: task, task: { ...task, title: 'Theirs', priority: 'high' } })
  await until('the other change arrived', async () => (await names()).includes('Priority High'))
  assert.equal(await value('Title'), `${task.title} mine`, 'the refresh lost typed text')
  await page.key('Enter')
  await card('Keep mine')
  await shot('conflict')
  assert.equal((await taskNo(4)).title, 'Theirs')
  await press('Keep mine')
  await until('mine is saved', async () => (await taskNo(4)).title === `${task.title} mine`)
  assert.equal((await taskNo(4)).priority, 'high', 'the other field was overwritten')

  // The other way round.
  const again = await taskNo(4)
  await press('Title')
  await page.key('End')
  await page.type('!')
  await other.call('update_task_checked', { base: again, task: { ...again, title: 'Theirs again' } })
  await sleep(600)
  await page.key('Enter')
  await press('Use the file')
  await until('the field shows it', async () => await value('Title') === 'Theirs again')
  assert.equal((await taskNo(4)).title, 'Theirs again')
})

test('another program\'s changes arrive within a second and keep focus, selection, text and scroll', async () => {
  await openPanel('OB-1 ')
  await page.type(' and more')
  await page.run('document.activeElement.setSelectionRange(3, 8)')
  await page.mouse('mouseWheel', 700, 400, { deltaX: 0, deltaY: 120 })
  await page.mouse('mouseWheel', 700, 400, { deltaX: 90, deltaY: 0 })
  await sleep(100)
  const before = await card('OB-9 ')
  const started = Date.now()
  await other.call('create_task', { lane_id: lanes[0].id, title: 'From elsewhere', at_top: true })
  await card('From elsewhere')
  const took = Date.now() - started
  assert.ok(took < 1000, `took ${took} ms`)
  await other.call('create_task', { lane_id: lanes[1].id, title: 'Above what is read', at_top: true })
  await sleep(600)
  assert.deepEqual(await card('OB-9 '), before, 'the cards being read moved')
  assert.equal(await focused(), 'Title')
  assert.equal(await value('Title'), 'Command palette with ⌘K to jump to any task and more')
  assert.deepEqual(await page.run('[document.activeElement.selectionStart, document.activeElement.selectionEnd]'), [3, 8])
})

test('creates a task and puts the focus on it', async () => {
  await press('Add work item')
  await until('the field has the focus', async () => await focused() === 'Title of the new task')
  await page.type('A new one')
  await shot('create')
  await page.key('Enter')
  await until('the new card has the focus', async () => /A new one/.test(await focused()))
  assert.equal((await tasks()).filter(t => t.title === 'A new one').length, 1)
  await page.key('Escape')
})

test('takes input methods and dead keys, also while the board refreshes', async () => {
  await openPanel('OB-4 ')
  await page.key('a', { ctrl: true })
  const compose = (text, at = text.length) => page.send('Input.imeSetComposition', { text, selectionStart: at, selectionEnd: at })
  await compose('に')
  await compose('にほ')
  await other.call('create_task', { lane_id: lanes[0].id, title: 'While composing', at_top: false })
  await sleep(600)
  await compose('にほん')
  await shot('composing')
  assert.equal(await value('Title'), 'にほん')
  await page.type('日本語')
  // A dead key composes too: an acute accent, then the letter.
  await compose('´')
  await page.type('é')
  assert.equal(await value('Title'), '日本語é')
  await press('Notes')
  await compose('zhong')
  await page.type('中文')
  assert.equal(await value('Notes'), '中文')
  await page.key('Enter', { ctrl: true })
  await until('both are saved', async () => (await taskNo(4)).notes === '中文')
  assert.equal((await taskNo(4)).title, '日本語é')
})

test('selects, copies, cuts, pastes and undoes in a field', async () => {
  await browser.send('Browser.grantPermissions', { origin: server.origin, permissions: ['clipboardReadWrite', 'clipboardSanitizedWrite'] })
  await openPanel('OB-5 ')
  const command = async (key, name) => {
    await page.send('Input.dispatchKeyEvent', { type: 'rawKeyDown', key, code: `Key${key.toUpperCase()}`, windowsVirtualKeyCode: key.toUpperCase().charCodeAt(0), modifiers: 2, commands: name ? [name] : [] })
    await page.send('Input.dispatchKeyEvent', { type: 'keyUp', key, modifiers: 2 })
  }
  await command('a', 'selectAll')
  await command('c', 'copy')
  await page.key('End')
  await page.type(' + ')
  await command('v', 'paste')
  const title = 'Investigate iCloud Drive as a backup target'
  assert.equal(await value('Title'), `${title} + ${title}`)
  await command('z')
  assert.equal(await value('Title'), `${title} + `)
  await command('z')
  assert.equal(await value('Title'), title)
  await command('y')
  assert.equal(await value('Title'), `${title} + `)
  await command('a', 'selectAll')
  await command('x', 'cut')
  assert.equal(await value('Title'), '')
})

test('works from the keyboard alone', async () => {
  const order = []
  for (let i = 0; i < 16; i++) { await page.key('Tab'); order.push(await focused()) }
  assert.ok(order[0].startsWith('New work item'), order.join(' | '))
  assert.ok(order.every(name => name && name !== 'surface'), `a stop without a name: ${order.join(' | ')}`)
  const first = order.findIndex(name => /OB-1 /.test(name))
  assert.ok(first > 0, order.join(' | '))
  // Tabbing scrolled the first lane, and Home in it scrolls back.
  await page.key('ArrowLeft')
  await page.key('Home')
  assert.match(await focused(), /OB-1 /)
  await page.key('Enter')
  await until('it is open', async () => await focused() === 'Title')
  await page.key('Escape')
  await until('the card has the focus again', async () => /OB-1 /.test(await focused()))
  await page.key('ArrowDown')
  assert.match(await focused(), /OB-2 /)
  await sleep(50)
  await shot('focus')
  await page.key('ArrowRight')
  assert.match(await focused(), /OB-(7|8) /)
  await page.key('Home')
  assert.match(await focused(), /OB-7 /)
  await page.key('End')
  assert.match(await focused(), /OB-11 /)
  await page.key('Home')
  await page.key('ArrowDown', { ctrl: true })
  await until('the card moved down', async () => (await inLane(1))[1] === 7)
  assert.match(await focused(), /OB-7 /)
  await page.key('ArrowRight', { ctrl: true })
  await until('the card moved right', async () => (await inLane(2)).includes(7))
  assert.match(await focused(), /OB-7 /)
  await page.key('Enter')
  await until('Enter opened it', async () => await focused() === 'Title')
  await page.key('Tab')
  assert.match(await focused(), /^Status/)
  await page.key('Enter')
  await until('the menu is open', async () => await focused() === 'In Progress')
  await page.key('ArrowDown')
  assert.equal(await focused(), 'Review')
  await page.key('Escape')
  assert.match(await focused(), /^Status/)
  await page.key('Escape')
  await until('Escape closed the panel', async () => /OB-7 /.test(await focused()))
  await page.key('n')
  await until('N makes a task', async () => await focused() === 'Title of the new task')
})

test('says when the server stops, keeps the text, and goes on when it is back', async () => {
  await openPanel('OB-4 ')
  await page.type(' kept')
  await server.stop('SIGKILL')
  await until('the page noticed', async () => (await page.run('performance.now()')) && page.events.some(e => e.method === 'Network.loadingFailed'))
  await page.key('Enter')
  await sleep(500)
  await shot('server-stopped')
  assert.match(await value('Title'), / kept$/)
  const { file, port } = server
  server = await startServer({ scratch, file, port })
  await sleep(1500)
  await shot('server-restarted')
  // The new run has a new key, so its link has to be opened once in this browser.
  other = await openClient(server)
  const second = await browser.newPage()
  await second.goto(server.link())
  await sleep(500)
  await page.send('Page.bringToFront')
  await sleep(1500)
  assert.match(await value('Title'), / kept$/)
  await shot('server-back')
  await press('Title')
  await page.key('Enter')
  await until('the kept text is saved', async () => / kept$/.test((await taskNo(4)).title))
})

test('text from the file never becomes markup or script', async () => {
  const evil = '<img src=x onerror="window.hacked=1"><script>window.hacked=1</script>'
  await other.call('create_task', { lane_id: lanes[0].id, title: evil, at_top: true })
  await openPanel('<img src=x')
  await press('Notes')
  await page.type(`${evil}</textarea>`)
  await page.key('Enter', { ctrl: true })
  await until('the notes are saved', async () => (await tasks()).some(t => t.notes.startsWith(evil)))
  await sleep(500)
  await shot('markup')
  assert.equal(await page.run('window.hacked'), undefined)
  assert.equal(await page.run('document.querySelectorAll("img, #surface script").length'), 0)
  assert.equal(await value('Title'), evil)
  assert.deepEqual(page.errors(), [])
})

test('leaves no key in the address, the history or a script, and asks no other server', async () => {
  assert.equal(await page.run('location.href'), `${server.origin}/`)
  const { entries } = await page.send('Page.getNavigationHistory')
  assert.ok(entries.every(entry => !entry.url.includes('/open/')), JSON.stringify(entries))
  assert.equal(await page.run('document.cookie + document.referrer + localStorage.length + sessionStorage.length'), '00')
  const asked = page.events.filter(e => e.method === 'Network.requestWillBeSent').map(e => e.params)
  assert.ok(asked.length > 10)
  for (const { request, documentURL } of asked) {
    assert.ok(request.url.startsWith(server.origin), request.url)
    assert.ok(!documentURL.includes('/open/') || request.url.includes('/open/'))
    assert.ok(!(request.headers.Referer ?? '').includes('/open/'))
  }
})

test('switches the project, but not away from unsaved text', async () => {
  await press('Personal Website')
  await until('its tasks are shown', async () => (await names()).some(name => name.includes('WEB-')))
  await press('OpenBoard App')
  await openPanel('OB-1 ')
  await page.type(' edited')
  await press('Personal Website')
  await sleep(300)
  assert.equal(await value('Title'), (await taskNo(1)).title + ' edited')
})
