import { useState } from 'react'
import { FolderGit2, X } from 'lucide-react'
import type { Project, Task } from '../types'
import { LaneStatusIcon } from './Icons'

interface ProjectPanelProps {
  project: Project
  tasks: Task[]
  onClose: () => void
  onUpdate: (
    key: string,
    patch: { name?: string; repository?: string; clear_repository?: boolean; notes?: string },
  ) => Promise<void>
}

export function ProjectPanel({ project, tasks, onClose, onUpdate }: ProjectPanelProps) {
  const [name, setName] = useState(project.name)
  const [repo, setRepo] = useState(project.repository ?? '')
  const [notes, setNotes] = useState(project.notes)

  const doneCount = tasks.filter((t) => t.status === 'done').length
  const claimedCount = tasks.filter((t) => t.agent_session === 'working' || t.agent_session === 'blocked').length

  return (
    <aside className="w-[360px] shrink-0 bg-[#0A0A0A] border-l border-[#282828] flex flex-col h-full">
      <div className="px-4 h-10 flex items-center justify-between border-b border-[#282828]">
        <span className="text-[11px] font-semibold tracking-wider uppercase text-[#F2F2F2]">
          Project Overview · {project.key}
        </span>
        <button
          type="button"
          onClick={onClose}
          aria-label="Close project panel"
          className="p-1 rounded-[2px] text-[#A4A4A4] hover:text-[#F2F2F2] hover:bg-white/8 cursor-pointer"
        >
          <X className="w-4 h-4" />
        </button>
      </div>

      <div className="flex-1 overflow-y-auto p-4 space-y-5">
        <div>
          <label className="block text-[11px] font-semibold uppercase tracking-wider text-[#A4A4A4] mb-1">
            Name
          </label>
          <input
            value={name}
            onChange={(e) => setName(e.target.value)}
            onBlur={() => {
              if (name.trim() && name.trim() !== project.name) {
                onUpdate(project.key, { name: name.trim() })
              }
            }}
            className="w-full h-9 px-2.5 rounded-[2px] bg-[#151515] border border-[#282828] text-[14px] font-semibold text-[#F2F2F2] focus:outline-none focus:border-[#FF2438]"
          />
        </div>

        <div>
          <label className="flex items-center gap-1.5 text-[11px] font-semibold uppercase tracking-wider text-[#A4A4A4] mb-1">
            <FolderGit2 className="w-3.5 h-3.5" /> Git Repository
          </label>
          <input
            value={repo}
            onChange={(e) => setRepo(e.target.value)}
            onBlur={() => {
              const trimmed = repo.trim()
              if (trimmed !== (project.repository ?? '')) {
                if (trimmed) onUpdate(project.key, { repository: trimmed })
                else onUpdate(project.key, { clear_repository: true })
              }
            }}
            placeholder="/path/to/repo"
            className="w-full h-8 px-2.5 rounded-[2px] bg-[#151515] border border-[#282828] text-[12px] font-mono text-[#F2F2F2] focus:outline-none focus:border-[#FF2438]"
          />
        </div>

        <div>
          <label className="block text-[11px] font-semibold uppercase tracking-wider text-[#A4A4A4] mb-1">
            Notes
          </label>
          <textarea
            rows={4}
            value={notes}
            onChange={(e) => setNotes(e.target.value)}
            onBlur={() => {
              if (notes !== project.notes) onUpdate(project.key, { notes })
            }}
            placeholder="Project notes..."
            className="w-full p-2.5 rounded-[2px] bg-[#151515] border border-[#282828] text-[13px] text-[#F2F2F2] focus:outline-none focus:border-[#FF2438]"
          />
        </div>

        <div className="pt-3 border-t border-[#282828] space-y-2.5">
          <div className="flex items-center justify-between text-[11px] font-semibold uppercase tracking-wider text-[#A4A4A4]">
            <span>Progress</span>
            <span className="font-mono text-[#F2F2F2]">
              {doneCount}/{tasks.length} done · {claimedCount} claimed
            </span>
          </div>
          <div className="space-y-1.5">
            {project.lanes.map((lane) => {
              const count = tasks.filter((t) => t.lane === lane.name).length
              const pct = tasks.length > 0 ? Math.round((count / tasks.length) * 100) : 0
              return (
                <div key={lane.id} className="space-y-1">
                  <div className="flex items-center justify-between text-[12px]">
                    <span className="flex items-center gap-1.5 text-[#F2F2F2]">
                      <LaneStatusIcon status={lane.status} />
                      {lane.name}
                    </span>
                    <span className="font-mono text-[#A4A4A4]">{count}</span>
                  </div>
                  <div className="h-1.5 rounded-[2px] bg-[#151515] overflow-hidden">
                    <div
                      className="h-full bg-[#FF2438]"
                      style={{ width: `${pct}%` }}
                    />
                  </div>
                </div>
              )
            })}
          </div>
        </div>
      </div>
    </aside>
  )
}
