// Prints an import document with one project of COUNT tasks (2,000 by default), in the form of
// samples/sample-data.json. Usage: node big-board.mjs SAMPLE.json [COUNT]
import { readFile } from 'node:fs/promises'

const [sample, count = '2000'] = process.argv.slice(2)
const data = JSON.parse(await readFile(sample, 'utf8'))
const project = data.projects[0]
const own = list => list.filter(item => item.project_id === project.id)
const lanes = own(data.lanes), labels = own(data.labels), models = own(data.tasks)
const id = n => `00000000-0000-4000-8000-${String(n).padStart(12, '0')}`
// Most tasks go in the first two lanes, so that one lane is really long.
const share = [0.5, 0.25, 0.1, 0.05, 0.1]
const tasks = []
let number = 1
for (const [at, lane] of lanes.entries()) {
  for (let i = 0; i < Number(count) * share[at]; i++, number++) {
    const model = models[number % models.length]
    tasks.push({
      ...model, id: id(number), number, lane_id: lane.id, status: lane.status, sort_order: i + 1,
      title: `${model.title} (${number})`, label_ids: labels.filter((_, k) => (number >> k) % 3 === 0).map(label => label.id),
      completed_at: lane.status === 'done' ? model.created_at : null, module_id: null, cycle_id: null,
    })
  }
}
const kept = Object.fromEntries(Object.entries(data).map(([key, value]) => [key, Array.isArray(value) ? [] : value]))
console.log(JSON.stringify({ ...kept, projects: [project], lanes, labels, tasks }))
