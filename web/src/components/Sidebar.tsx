import { Plus, Search, SquareKanban, FolderPlus, BarChart3, Archive } from 'lucide-react'
import type { HealthInfo, Project } from '../types'

interface SidebarProps {
  projects: Project[]
  activeKey: string
  page: 'board' | 'metrics' | 'archive'
  health: HealthInfo | null
  onSelectProject: (key: string) => void
  onSelectMetrics: () => void
  onSelectArchive: () => void
  onNewTask: () => void
  onOpenSearch: () => void
  onOpenNewProject: () => void
}

export function Sidebar({
  projects,
  activeKey,
  page,
  health,
  onSelectProject,
  onSelectMetrics,
  onSelectArchive,
  onNewTask,
  onOpenSearch,
  onOpenNewProject,
}: SidebarProps) {

  return (
    <aside className="w-[240px] shrink-0 bg-[#0A0A0A] border-r border-[#282828] flex flex-col h-full select-none">
      <div className="px-4 h-12 flex items-center justify-between border-b border-[#282828]">
        <span className="text-[13px] font-bold tracking-[0.1em] text-[#F3F3F3]">
          BLOODY <span className="text-[#FF2438]">BOARD</span>
        </span>
        <span className="text-[11px] font-mono text-[#A4A4A4]">
          v{health?.version ?? '0.1.0'}
        </span>
      </div>

      <div className="p-2.5 space-y-1">
        <button
          type="button"
          onClick={onNewTask}
          className="w-full h-7 px-2.5 rounded-[2px] flex items-center justify-between text-[13px] text-[#F3F3F3] hover:bg-white/8 transition-colors cursor-pointer"
        >
          <span className="flex items-center gap-2">
            <Plus className="w-3.5 h-3.5 text-[#FF2438]" />
            New work item
          </span>
          <kbd className="text-[11px] text-[#A4A4A4] font-mono">Ctrl N</kbd>
        </button>

        <button
          type="button"
          onClick={onOpenSearch}
          className="w-full h-7 px-2.5 rounded-[2px] flex items-center justify-between text-[13px] text-[#F3F3F3] hover:bg-white/8 transition-colors cursor-pointer"
        >
          <span className="flex items-center gap-2">
            <Search className="w-3.5 h-3.5 text-[#A4A4A4]" />
            Search
          </span>
          <kbd className="text-[11px] text-[#A4A4A4] font-mono">Ctrl K</kbd>
        </button>

        <button
          type="button"
          onClick={onSelectMetrics}
          className={`w-full h-7 px-2.5 rounded-[2px] flex items-center justify-between text-[13px] transition-colors cursor-pointer ${
            page === 'metrics'
              ? 'bg-white/13 text-[#F3F3F3] font-medium'
              : 'text-[#A4A4A4] hover:bg-white/8 hover:text-[#F3F3F3]'
          }`}
        >
          <span className="flex items-center gap-2">
            <BarChart3 className="w-3.5 h-3.5 text-[#FF2438]" />
            Metrics
          </span>
        </button>

        <button
          type="button"
          onClick={onSelectArchive}
          className={`w-full h-7 px-2.5 rounded-[2px] flex items-center justify-between text-[13px] transition-colors cursor-pointer ${
            page === 'archive'
              ? 'bg-white/13 text-[#F3F3F3] font-medium'
              : 'text-[#A4A4A4] hover:bg-white/8 hover:text-[#F3F3F3]'
          }`}
        >
          <span className="flex items-center gap-2">
            <Archive className="w-3.5 h-3.5 text-[#A4A4A4]" />
            Archive
          </span>
        </button>
      </div>

      <div className="px-3 pt-3 pb-1.5 flex items-center justify-between">
        <span className="text-[11px] font-semibold tracking-wider text-[#A4A4A4] uppercase">
          Projects
        </span>
        <button
          type="button"
          onClick={onOpenNewProject}
          title="New project"
          className="p-1 rounded-[2px] text-[#A4A4A4] hover:text-[#F3F3F3] hover:bg-white/8 cursor-pointer"
        >
          <FolderPlus className="w-3.5 h-3.5" />
        </button>
      </div>

      <nav className="flex-1 overflow-y-auto px-2 space-y-0.5">
        {projects.map((p) => {
          const active = p.key === activeKey
          return (
            <button
              key={p.key}
              type="button"
              onClick={() => onSelectProject(p.key)}
              className={`w-full h-7 px-2.5 rounded-[2px] flex items-center justify-between text-[13px] transition-colors cursor-pointer ${
                active
                  ? 'bg-white/13 text-[#F3F3F3] font-medium'
                  : 'text-[#A4A4A4] hover:bg-white/8 hover:text-[#F3F3F3]'
              }`}
            >
              <span className="flex items-center gap-2 truncate">
                <SquareKanban className="w-3.5 h-3.5 shrink-0" />
                <span className="truncate">{p.name}</span>
              </span>
              <span className="text-[11px] font-mono text-[#A4A4A4]">{p.key}</span>
            </button>
          )
        })}
      </nav>

      <div className="px-3 py-2.5 border-t border-[#282828] flex items-center justify-between text-[11px] text-[#A4A4A4]">
        <span className="flex items-center gap-1.5">
          Blood
          <span className="w-1.5 h-1.5 rounded-full bg-[#FF2438]" />
          {health?.storage ?? 'bsqlite'}
        </span>
        <span className="font-mono">v{health?.blood_version ?? '0.0.25'}</span>
      </div>
    </aside>
  )
}
