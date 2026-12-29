// Prints the advance tables in ui/advances.blood: widths of U+0020 to U+00FF in thousandths of the
// font size, as Chromium measures them at 14 px (Inter is wider at text sizes than at display sizes). Usage: node measure-fonts.mjs INTER.ttf SCRATCH
import { readFile } from 'node:fs/promises'
import { openBrowser } from './browser.mjs'

const [font, scratch] = process.argv.slice(2)
const browser = await openBrowser({ scratch })
const page = await browser.newPage()
const data = (await readFile(font)).toString('base64')
const tables = await page.run(`(async () => {
  const face = new FontFace('Measured', 'url(data:font/ttf;base64,${data})', { weight: '100 900' })
  document.fonts.add(await face.load())
  const ink = document.createElement('canvas').getContext('2d')
  return [400, 600, 700].map(weight => {
    ink.font = weight + ' 14px Measured'
    return Array.from({ length: 224 }, (_, i) => Math.round(ink.measureText(String.fromCharCode(32 + i)).width * 1000 / 14))
  })
})()`)
await browser.close()
console.log('/// Made by tests/measure-fonts.mjs from the Inter this page ships.\nnamespace bloody_board_ui\n')
for (const [i, name] of ['REGULAR', 'SEMIBOLD', 'BOLD'].entries()) {
  const rows = []
  for (let at = 0; at < 224; at += 16) rows.push('    ' + tables[i].slice(at, at + 16).join(', ') + ',')
  console.log(`const INTER_${name}: [u16; 224] = [\n${rows.join('\n')}\n]`)
}
