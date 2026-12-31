import { useState } from 'react'
import { X } from 'lucide-react'
import type { Lane } from '../types'

export function NewTaskModal({
  lanes,
  initialLane,
  onClose,
  onCreate,
}: {
  lanes: Lane[]
  initialLane: string
  onClose: () => void
  onCreate: (data: {
    title: string
    lane: string
    task_type: string
    priority: string
    labels: string[]
    notes: string
  }) => Promise<void>
}) {
  const [title, setTitle] = useState('')
  const [lane, setLane] = useState(initialLane)
  const [taskType, setTaskType] = useState('task')
  const [priority, setPriority] = useState('none')
  const [labelsRaw, setLabelsRaw] = useState('')
  const [notes, setNotes] = useState('')
  const [submitting, setSubmitting] = useState(false)

  return (
    <div className="fixed inset-0 bg-black/70 flex items-center justify-center z-50" onClick={onClose}>
      <form
        onClick={(e) => e.stopPropagation()}
        onSubmit={async (e) => {
          e.preventDefault()
          if (!title.trim() || submitting) return
          setSubmitting(true)
          try {
            const labels = labelsRaw
              .split(',')
              .map((s) => s.trim())
              .filter(Boolean)
            await onCreate({ title: title.trim(), lane, task_type: taskType, priority, labels, notes })
            onClose()
          } finally {
            setSubmitting(false)
          }
        }}
        className="w-[460px] bg-[#1C1C1C] border border-[#717171] rounded-[2px] p-4 space-y-3"
      >
        <div className="flex items-center justify-between pb-2 border-b border-[#282828]">
          <h2 className="text-[14px] font-semibold text-[#F2F2F2]">New work item</h2>
          <button type="button" onClick={onClose} className="p-1 text-[#A4A4A4] hover:text-[#F2F2F2] cursor-pointer">
            <X className="w-4 h-4" />
          </button>
        </div>

        <input
          autoFocus
          required
          value={title}
          onChange={(e) => setTitle(e.target.value)}
          placeholder="Work item title..."
          className="w-full h-9 px-3 rounded-[2px] bg-[#151515] border border-[#282828] text-[13px] text-[#F2F2F2] focus:outline-none focus:border-[#FF2438]"
        />

        <div className="grid grid-cols-3 gap-2">
          <select
            value={lane}
            onChange={(e) => setLane(e.target.value)}
            className="h-8 px-2 rounded-[2px] bg-[#151515] border border-[#282828] text-[12px] text-[#F2F2F2]"
          >
            {lanes.map((l) => (
              <option key={l.id} value={l.name}>
                {l.name}
              </option>
            ))}
          </select>
          <select
            value={taskType}
            onChange={(e) => setTaskType(e.target.value)}
            className="h-8 px-2 rounded-[2px] bg-[#151515] border border-[#282828] text-[12px] text-[#F2F2F2]"
          >
            <option value="task">Task</option>
            <option value="feature">Feature</option>
            <option value="improvement">Improvement</option>
            <option value="bug">Bug</option>
          </select>
          <select
            value={priority}
            onChange={(e) => setPriority(e.target.value)}
            className="h-8 px-2 rounded-[2px] bg-[#151515] border border-[#282828] text-[12px] text-[#F2F2F2]"
          >
            <option value="none">No priority</option>
            <option value="low">Low</option>
            <option value="medium">Medium</option>
            <option value="high">High</option>
            <option value="urgent">Urgent</option>
          </select>
        </div>

        <input
          value={labelsRaw}
          onChange={(e) => setLabelsRaw(e.target.value)}
          placeholder="Labels (comma-separated, e.g. Core, UI)"
          className="w-full h-8 px-2.5 rounded-[2px] bg-[#151515] border border-[#282828] text-[12px] text-[#F2F2F2] focus:outline-none focus:border-[#FF2438]"
        />

        <textarea
          rows={4}
          value={notes}
          onChange={(e) => setNotes(e.target.value)}
          placeholder="Notes (optional)..."
          className="w-full p-2.5 rounded-[2px] bg-[#151515] border border-[#282828] text-[12px] text-[#F2F2F2] focus:outline-none focus:border-[#FF2438]"
        />

        <div className="flex justify-end gap-2 pt-2 border-t border-[#282828]">
          <button
            type="button"
            onClick={onClose}
            className="h-8 px-3 rounded-[2px] bg-[#2A2A2A] hover:bg-[#363636] text-[12px] text-[#F2F2F2] cursor-pointer"
          >
            Cancel
          </button>
          <button
            type="submit"
            disabled={submitting || !title.trim()}
            className="h-8 px-3 rounded-[2px] bg-[#FF2438] hover:bg-[#FF5060] text-[#090909] text-[12px] font-semibold cursor-pointer disabled:opacity-50"
          >
            Create
          </button>
        </div>
      </form>
    </div>
  )
}

export function NewProjectModal({
  onClose,
  onCreate,
}: {
  onClose: () => void
  onCreate: (name: string, key: string, repository?: string) => Promise<void>
}) {
  const [name, setName] = useState('')
  const [key, setKey] = useState('')
  const [repo, setRepo] = useState('')
  const [submitting, setSubmitting] = useState(false)

  const handleNameChange = (v: string) => {
    setName(v)
    if (!key) {
      const auto = v
        .trim()
        .split(/\s+/)
        .map((w) => w[0]?.toUpperCase() ?? '')
        .join('')
        .slice(0, 4)
      if (auto) setKey(auto)
    }
  }

  return (
    <div className="fixed inset-0 bg-black/70 flex items-center justify-center z-50" onClick={onClose}>
      <form
        onClick={(e) => e.stopPropagation()}
        onSubmit={async (e) => {
          e.preventDefault()
          if (!name.trim() || !key.trim() || submitting) return
          setSubmitting(true)
          try {
            await onCreate(name.trim(), key.trim().toUpperCase(), repo.trim() || undefined)
            onClose()
          } finally {
            setSubmitting(false)
          }
        }}
        className="w-[400px] bg-[#1C1C1C] border border-[#717171] rounded-[2px] p-4 space-y-3"
      >
        <div className="flex items-center justify-between pb-2 border-b border-[#282828]">
          <h2 className="text-[14px] font-semibold text-[#F2F2F2]">New project</h2>
          <button type="button" onClick={onClose} className="p-1 text-[#A4A4A4] hover:text-[#F2F2F2] cursor-pointer">
            <X className="w-4 h-4" />
          </button>
        </div>

        <input
          autoFocus
          required
          value={name}
          onChange={(e) => handleNameChange(e.target.value)}
          placeholder="Project name..."
          className="w-full h-9 px-3 rounded-[2px] bg-[#151515] border border-[#282828] text-[13px] text-[#F2F2F2] focus:outline-none focus:border-[#FF2438]"
        />

        <input
          required
          value={key}
          onChange={(e) => setKey(e.target.value.toUpperCase())}
          placeholder="Key (e.g. BB)"
          maxLength={12}
          className="w-full h-8 px-2.5 rounded-[2px] bg-[#151515] border border-[#282828] text-[12px] font-mono text-[#F2F2F2] focus:outline-none focus:border-[#FF2438]"
        />

        <input
          value={repo}
          onChange={(e) => setRepo(e.target.value)}
          placeholder="Git repository path (optional)"
          className="w-full h-8 px-2.5 rounded-[2px] bg-[#151515] border border-[#282828] text-[12px] font-mono text-[#F2F2F2] focus:outline-none focus:border-[#FF2438]"
        />

        <div className="flex justify-end gap-2 pt-2 border-t border-[#282828]">
          <button
            type="button"
            onClick={onClose}
            className="h-8 px-3 rounded-[2px] bg-[#2A2A2A] hover:bg-[#363636] text-[12px] text-[#F2F2F2] cursor-pointer"
          >
            Cancel
          </button>
          <button
            type="submit"
            disabled={submitting || !name.trim() || !key.trim()}
            className="h-8 px-3 rounded-[2px] bg-[#FF2438] hover:bg-[#FF5060] text-[#090909] text-[12px] font-semibold cursor-pointer disabled:opacity-50"
          >
            Create project
          </button>
        </div>
      </form>
    </div>
  )
}
