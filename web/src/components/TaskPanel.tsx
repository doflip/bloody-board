import { useState } from 'react'
import { X, Archive, Bot, Plus, Trash2 } from 'lucide-react'
import type { Lane, TaskDetail } from '../types'

interface TaskPanelProps {
  detail: TaskDetail
  lanes: Lane[]
  onClose: () => void
  onUpdate: (
    id: string,
    patch: {
      title?: string
      notes?: string
      lane?: string
      priority?: string
      task_type?: string
      labels?: string[]
      due?: string
      clear_due?: boolean
    },
  ) => void
  onArchive: (id: string) => void
  onClaim: (id: string) => void
  onAddLink: (id: string, kind: string, target: string) => Promise<void>
  onRemoveLink: (linkId: number) => Promise<void>
}

export function TaskPanel({
  detail,
  lanes,
  onClose,
  onUpdate,
  onArchive,
  onClaim,
  onAddLink,
  onRemoveLink,
}: TaskPanelProps) {
  const { task, history, links } = detail
  const [tab, setTab] = useState<'details' | 'history' | 'links'>('details')
  const [title, setTitle] = useState(task.title)
  const [notes, setNotes] = useState(task.notes)
  const [linkKind, setLinkKind] = useState<'blocks' | 'relates' | 'evidence'>('blocks')
  const [linkTarget, setLinkTarget] = useState('')
  const [linkErr, setLinkErr] = useState<string | null>(null)
  const [newLabel, setNewLabel] = useState('')

  return (
    <aside className="w-[360px] shrink-0 bg-[#0A0A0A] border-l border-[#282828] flex flex-col h-full">
      <div className="px-4 h-10 flex items-center justify-between border-b border-[#282828]">
        <div className="flex items-center gap-4 h-full">
          {(['details', 'history', 'links'] as const).map((t) => (
            <button
              key={t}
              type="button"
              onClick={() => setTab(t)}
              className={`h-full text-[11px] font-semibold tracking-wider uppercase border-b-2 transition-colors cursor-pointer ${
                tab === t
                  ? 'border-[#FF2438] text-[#F2F2F2]'
                  : 'border-transparent text-[#A4A4A4] hover:text-[#F2F2F2]'
              }`}
            >
              {t}
            </button>
          ))}
        </div>
        <button
          type="button"
          onClick={onClose}
          aria-label="Close panel"
          className="p-1 rounded-[2px] text-[#A4A4A4] hover:text-[#F2F2F2] hover:bg-white/8 cursor-pointer"
        >
          <X className="w-4 h-4" />
        </button>
      </div>

      <div className="flex-1 overflow-y-auto p-4">
        <div className="text-[11px] font-mono text-[#A4A4A4] mb-2">
          {task.project} &rsaquo; {task.id}
        </div>

        <input
          value={title}
          onChange={(e) => setTitle(e.target.value)}
          onBlur={() => {
            if (title.trim() && title !== task.title) onUpdate(task.id, { title: title.trim() })
          }}
          className="w-full bg-transparent text-[16px] leading-[20px] font-semibold text-[#F2F2F2] focus:outline-none border-b border-transparent focus:border-[#FF2438] pb-1 mb-4"
        />

        {tab === 'details' && (
          <div className="space-y-3">
            <div className="grid grid-cols-[96px_1fr] items-center h-9 text-[13px]">
              <span className="text-[#A4A4A4]">Status</span>
              <select
                value={task.lane}
                onChange={(e) => onUpdate(task.id, { lane: e.target.value })}
                className="h-[34px] px-2.5 rounded-[2px] bg-[#151515] border border-[#282828] text-[#F2F2F2] text-[13px]"
              >
                {lanes.map((l) => (
                  <option key={l.id} value={l.name}>
                    {l.name}
                  </option>
                ))}
              </select>
            </div>

            <div className="grid grid-cols-[96px_1fr] items-center h-9 text-[13px]">
              <span className="text-[#A4A4A4]">Type</span>
              <select
                value={task.task_type}
                onChange={(e) => onUpdate(task.id, { task_type: e.target.value })}
                className="h-[34px] px-2.5 rounded-[2px] bg-[#151515] border border-[#282828] text-[#F2F2F2] text-[13px]"
              >
                <option value="task">Task</option>
                <option value="feature">Feature</option>
                <option value="improvement">Improvement</option>
                <option value="bug">Bug</option>
              </select>
            </div>

            <div className="grid grid-cols-[96px_1fr] items-center h-9 text-[13px]">
              <span className="text-[#A4A4A4]">Priority</span>
              <select
                value={task.priority}
                onChange={(e) => onUpdate(task.id, { priority: e.target.value })}
                className="h-[34px] px-2.5 rounded-[2px] bg-[#151515] border border-[#282828] text-[#F2F2F2] text-[13px]"
              >
                <option value="none">None</option>
                <option value="low">Low</option>
                <option value="medium">Medium</option>
                <option value="high">High</option>
                <option value="urgent">Urgent</option>
              </select>
            </div>

            <div className="grid grid-cols-[96px_1fr] items-center h-9 text-[13px]">
              <span className="text-[#A4A4A4]">Due date</span>
              <input
                type="date"
                value={task.due ?? ''}
                onChange={(e) => {
                  const v = e.target.value
                  if (v) onUpdate(task.id, { due: v })
                  else onUpdate(task.id, { clear_due: true })
                }}
                className="h-[34px] px-2.5 rounded-[2px] bg-[#151515] border border-[#282828] text-[#F2F2F2] text-[12px] font-mono"
              />
            </div>

            <div className="grid grid-cols-[96px_1fr] items-start pt-1 text-[13px]">
              <span className="text-[#A4A4A4] pt-1">Labels</span>
              <div className="space-y-1.5">
                <div className="flex flex-wrap gap-1">
                  {task.labels.map((lbl) => (
                    <span
                      key={lbl}
                      className="inline-flex items-center gap-1 px-1.5 h-[22px] rounded-[2px] bg-[#2A2A2A] border border-[#454545] text-[#DADADA] text-[11px]"
                    >
                      {lbl}
                      <button
                        type="button"
                        onClick={() => onUpdate(task.id, { labels: task.labels.filter((l) => l !== lbl) })}
                        className="text-[#A4A4A4] hover:text-[#FF909E] cursor-pointer"
                        aria-label={`Remove label ${lbl}`}
                      >
                        &times;
                      </button>
                    </span>
                  ))}
                </div>
                <form
                  onSubmit={(e) => {
                    e.preventDefault()
                    const v = newLabel.trim()
                    if (!v) return
                    if (!task.labels.includes(v)) {
                      onUpdate(task.id, { labels: [...task.labels, v] })
                    }
                    setNewLabel('')
                  }}
                  className="flex gap-1"
                >
                  <input
                    value={newLabel}
                    onChange={(e) => setNewLabel(e.target.value)}
                    placeholder="Add label..."
                    className="flex-1 min-w-0 h-7 px-2 rounded-[2px] bg-[#151515] border border-[#282828] text-[12px] text-[#F2F2F2] focus:outline-none focus:border-[#FF2438]"
                  />
                  <button
                    type="submit"
                    className="h-7 px-2 rounded-[2px] bg-[#2A2A2A] hover:bg-[#363636] text-[11px] text-[#F2F2F2] cursor-pointer"
                  >
                    +
                  </button>
                </form>
              </div>
            </div>

            <div className="grid grid-cols-[96px_1fr] items-center h-9 text-[13px]">
              <span className="text-[#A4A4A4]">Agent</span>
              <div className="flex items-center justify-between gap-2">
                <span className="text-[#F2F2F2] font-mono text-[12px]">
                  {task.agent ? `${task.agent} (${task.agent_session})` : 'Unclaimed'}
                </span>
                <button
                  type="button"
                  onClick={() => onClaim(task.id)}
                  className="h-7 px-2 rounded-[2px] bg-[#2A2A2A] hover:bg-[#363636] border border-[#454545] text-[11px] text-[#F2F2F2] inline-flex items-center gap-1 cursor-pointer"
                >
                  <Bot className="w-3 h-3" /> Claim
                </button>
              </div>
            </div>

            <div className="pt-2">
              <label className="block text-[12px] text-[#A4A4A4] mb-1.5">Notes</label>
              <textarea
                rows={7}
                value={notes}
                onChange={(e) => setNotes(e.target.value)}
                onBlur={() => {
                  if (notes !== task.notes) onUpdate(task.id, { notes })
                }}
                placeholder="Write notes..."
                className="w-full p-2.5 rounded-[2px] bg-[#151515] border border-[#282828] text-[13px] text-[#F2F2F2] focus:outline-none focus:border-[#FF2438]"
              />
            </div>

            <div className="pt-3 border-t border-[#282828] flex items-center justify-between">
              <span className="text-[11px] text-[#A4A4A4]">
                Updated {new Date(task.updated_at).toLocaleDateString()}
              </span>
              <button
                type="button"
                onClick={() => onArchive(task.id)}
                className="h-7 px-2.5 rounded-[2px] bg-[#2B1216] hover:bg-[#3B181E] border border-[#C8485A] text-[#FF909E] text-[11px] inline-flex items-center gap-1 cursor-pointer"
              >
                <Archive className="w-3 h-3" /> Archive
              </button>
            </div>
          </div>
        )}

        {tab === 'history' && (
          <div className="space-y-2">
            {history.length === 0 ? (
              <p className="text-[12px] text-[#A4A4A4]">No history entries yet.</p>
            ) : (
              history.map((h) => (
                <div key={h.id} className="p-2.5 rounded-[2px] bg-[#151515] border border-[#282828] text-[12px]">
                  <div className="flex justify-between text-[#A4A4A4] mb-1">
                    <span className="font-mono">{h.actor}</span>
                    <span>{new Date(h.created_at).toLocaleTimeString()}</span>
                  </div>
                  <div className="text-[#F2F2F2]">
                    <span className="text-[#A4A4A4]">{h.field}:</span> {h.old_value || '—'} &rarr;{' '}
                    <span className="text-[#FF909E]">{h.new_value}</span>
                  </div>
                </div>
              ))
            )}
          </div>
        )}

        {tab === 'links' && (
          <div className="space-y-3">
            <form
              onSubmit={async (e) => {
                e.preventDefault()
                if (!linkTarget.trim()) return
                setLinkErr(null)
                try {
                  await onAddLink(task.id, linkKind, linkTarget.trim())
                  setLinkTarget('')
                } catch (err) {
                  setLinkErr(err instanceof Error ? err.message : String(err))
                }
              }}
              className="space-y-2"
            >
              <div className="flex gap-1.5">
                <select
                  value={linkKind}
                  onChange={(e) => setLinkKind(e.target.value as 'blocks' | 'relates' | 'evidence')}
                  className="h-8 px-2 rounded-[2px] bg-[#151515] border border-[#282828] text-[12px] text-[#F2F2F2]"
                >
                  <option value="blocks">blocks</option>
                  <option value="relates">relates</option>
                  <option value="evidence">evidence</option>
                </select>
                <input
                  value={linkTarget}
                  onChange={(e) => setLinkTarget(e.target.value)}
                  placeholder={linkKind === 'evidence' ? 'https://... or path' : 'Task ID (e.g. BB-2)'}
                  className="flex-1 min-w-0 h-8 px-2.5 rounded-[2px] bg-[#151515] border border-[#282828] text-[12px] text-[#F2F2F2] focus:outline-none focus:border-[#FF2438]"
                />
                <button
                  type="submit"
                  className="h-8 px-2.5 rounded-[2px] bg-[#FF2438] hover:bg-[#FF5060] text-[#090909] text-[12px] font-semibold inline-flex items-center gap-1 cursor-pointer"
                >
                  <Plus className="w-3.5 h-3.5" />
                </button>
              </div>
              {linkErr && <p className="text-[11px] text-[#FF909E]">{linkErr}</p>}
            </form>

            <div className="space-y-1.5">
              {links.length === 0 ? (
                <p className="text-[12px] text-[#A4A4A4]">No links attached.</p>
              ) : (
                links.map((l) => (
                  <div
                    key={l.id}
                    className="p-2.5 rounded-[2px] bg-[#151515] border border-[#282828] text-[12px] flex items-center justify-between gap-2"
                  >
                    <div className="truncate">
                      <span className="font-mono text-[#FF909E] mr-1.5">{l.kind}</span>
                      <span className="font-mono text-[#F2F2F2]">{l.target}</span>
                    </div>
                    <button
                      type="button"
                      onClick={() => onRemoveLink(l.id)}
                      aria-label={`Remove link ${l.id}`}
                      className="p-1 rounded-[2px] text-[#A4A4A4] hover:text-[#FF909E] hover:bg-white/8 cursor-pointer shrink-0"
                    >
                      <Trash2 className="w-3.5 h-3.5" />
                    </button>
                  </div>
                ))
              )}
            </div>
          </div>
        )}
      </div>
    </aside>
  )
}
