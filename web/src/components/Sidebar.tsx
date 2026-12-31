import { useEffect, useState } from 'react'
import {
  Plus,
  Search,
  SquareKanban,
  BarChart3,
  Archive,
  Settings,
  ChevronLeft,
  ChevronRight,
  Tag,
  Layers,
  Pin,
  LayoutGrid,
} from 'lucide-react'
import type { HealthInfo, Project, Task } from '../types'

interface SidebarProps {
  projects: Project[]
  activeKey: string
  page: 'board' | 'metrics' | 'archive'
  health: HealthInfo | null
  pinnedTasks?: Task[]
  pinnedModules?: string[]
  modules?: string[]
  activeModule?: string | null
  labels?: string[]
  activeLabel?: string | null
  onSelectProject: (key: string) => void
  onSelectMetrics: () => void
  onSelectArchive: () => void
  onSelectTask?: (id: string) => void
  onSelectModule?: (mod: string | null) => void
  onTogglePinModule?: (mod: string) => void
  onSelectLabel?: (label: string | null) => void
  onNewTask: () => void
  onOpenSearch: () => void
  onOpenNewProject: () => void
  onOpenProjectPanel?: () => void
}

const LABEL_COLORS = ['#A855F7', '#0A84FF', '#FF9F0A', '#32D74B', '#FF375F', '#6AC4DC']

export function Sidebar({
  projects,
  activeKey,
  page,
  health,
  pinnedTasks = [],
  pinnedModules = [],
  modules = [],
  activeModule = null,
  labels = [],
  activeLabel = null,
  onSelectProject,
  onSelectMetrics,
  onSelectArchive,
  onSelectTask,
  onSelectModule,
  onTogglePinModule,
  onSelectLabel,
  onNewTask,
  onOpenSearch,
  onOpenNewProject,
  onOpenProjectPanel,
}: SidebarProps) {
  const [ctxMenu, setCtxMenu] = useState<{ mod: string; x: number; y: number } | null>(null)

  useEffect(() => {
    if (!ctxMenu) return
    const close = () => setCtxMenu(null)
    window.addEventListener('click', close)
    return () => window.removeEventListener('click', close)
  }, [ctxMenu])
  const activeIdx = Math.max(0, projects.findIndex((p) => p.key === activeKey))
  const prevProject = () => {
    if (projects.length <= 1) return
    const next = (activeIdx - 1 + projects.length) % projects.length
    onSelectProject(projects[next].key)
  }
  const nextProject = () => {
    if (projects.length <= 1) return
    const next = (activeIdx + 1) % projects.length
    onSelectProject(projects[next].key)
  }

  return (
    <aside className="w-[240px] shrink-0 bg-[#0A0A0A] border-r border-[#282828] flex flex-col h-full select-none">
      {/* Brand header */}
      <div className="px-4 h-12 flex items-center justify-between border-b border-[#282828]">
        <span className="flex items-center gap-2 text-[13px] font-bold tracking-[0.1em] text-[#F3F3F3]">
          <span className="w-2.5 h-2.5 rounded-[1px] bg-[#FF2438] shrink-0" />
          <span>
            BLOODY <span className="text-[#FF2438]">BOARD</span>
          </span>
        </span>
        <span className="text-[11px] font-mono text-[#A4A4A4]">
          v{health?.version ?? '0.1.0'}
        </span>
      </div>

      {/* Primary actions */}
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
      </div>

      {/* Global navigation */}
      <div className="px-2.5 pb-2 space-y-0.5">
        <button
          type="button"
          onClick={onSelectMetrics}
          className={`w-full h-7 px-2.5 rounded-[2px] flex items-center gap-2 text-[13px] transition-colors cursor-pointer ${
            page === 'metrics'
              ? 'bg-white/13 text-[#F3F3F3] font-medium'
              : 'text-[#A4A4A4] hover:bg-white/8 hover:text-[#F3F3F3]'
          }`}
        >
          <BarChart3 className="w-3.5 h-3.5 text-[#FF2438] shrink-0" />
          Metrics
        </button>

        <button
          type="button"
          onClick={onSelectArchive}
          className={`w-full h-7 px-2.5 rounded-[2px] flex items-center gap-2 text-[13px] transition-colors cursor-pointer ${
            page === 'archive'
              ? 'bg-white/13 text-[#F3F3F3] font-medium'
              : 'text-[#A4A4A4] hover:bg-white/8 hover:text-[#F3F3F3]'
          }`}
        >
          <Archive className="w-3.5 h-3.5 shrink-0" />
          Archive
        </button>
      </div>

      {/* Active project section */}
      <div className="px-3 pt-2 pb-1 flex items-center justify-between border-t border-[#282828]">
        <span className="text-[11px] font-semibold tracking-wider text-[#F3F3F3] uppercase truncate">
          {projects[activeIdx]?.name ?? 'Project'}
        </span>
        <span className="text-[10px] font-mono text-[#A4A4A4]">{activeKey}</span>
      </div>

      <div className="px-2.5 pb-2 space-y-0.5">
        <button
          type="button"
          onClick={() => onOpenProjectPanel?.()}
          className="w-full h-7 px-2.5 rounded-[2px] flex items-center gap-2 text-[13px] text-[#A4A4A4] hover:bg-white/8 hover:text-[#F3F3F3] transition-colors cursor-pointer"
        >
          <LayoutGrid className="w-3.5 h-3.5 shrink-0" />
          Overview
        </button>

        <button
          type="button"
          onClick={() => {
            onSelectLabel?.(null)
            onSelectModule?.(null)
            if (activeKey) onSelectProject(activeKey)
          }}
          className={`w-full h-7 px-2.5 rounded-[2px] flex items-center gap-2 text-[13px] transition-colors cursor-pointer ${
            page === 'board' && !activeLabel && !activeModule
              ? 'bg-white/13 text-[#F3F3F3] font-medium'
              : 'text-[#A4A4A4] hover:bg-white/8 hover:text-[#F3F3F3]'
          }`}
        >
          <SquareKanban className="w-3.5 h-3.5 shrink-0" />
          Work items
        </button>

        <button
          type="button"
          onClick={() => {
            onSelectLabel?.(null)
            if (modules.length > 0) onSelectModule?.(activeModule ? null : modules[0])
          }}
          className={`w-full h-7 px-2.5 rounded-[2px] flex items-center gap-2 text-[13px] transition-colors cursor-pointer ${
            activeModule
              ? 'bg-white/13 text-[#F3F3F3] font-medium'
              : 'text-[#A4A4A4] hover:bg-white/8 hover:text-[#F3F3F3]'
          }`}
        >
          <Layers className="w-3.5 h-3.5 shrink-0" />
          Modules
        </button>

        <button
          type="button"
          onClick={() => {
            onSelectModule?.(null)
            if (labels.length > 0) onSelectLabel?.(activeLabel ? null : labels[0])
          }}
          className={`w-full h-7 px-2.5 rounded-[2px] flex items-center gap-2 text-[13px] transition-colors cursor-pointer ${
            activeLabel
              ? 'bg-white/13 text-[#F3F3F3] font-medium'
              : 'text-[#A4A4A4] hover:bg-white/8 hover:text-[#F3F3F3]'
          }`}
        >
          <Tag className="w-3.5 h-3.5 shrink-0" />
          Labels
        </button>
      </div>

      {/* Scrollable Pinned / Modules / Labels sections */}
      <nav className="flex-1 overflow-y-auto px-2 space-y-3 pb-2">
        {/* PINNED */}
        <div>
          <div className="px-1.5 pb-1 text-[10px] font-semibold tracking-wider text-[#A4A4A4] uppercase flex items-center gap-1.5">
            <Pin className="w-3 h-3" /> Pinned
          </div>
          {pinnedTasks.length === 0 && pinnedModules.length === 0 ? (
            <p className="px-2 py-0.5 text-[11px] text-[#A4A4A4]/60">No pinned items</p>
          ) : (
            <div className="space-y-0.5">
              {pinnedModules.map((m) => (
                <button
                  key={`pin-mod-${m}`}
                  type="button"
                  onClick={() => onSelectModule?.(activeModule === m ? null : m)}
                  onContextMenu={(e) => {
                    e.preventDefault()
                    setCtxMenu({ mod: m, x: e.clientX, y: e.clientY })
                  }}
                  className={`w-full h-7 px-2 rounded-[2px] flex items-center gap-2 text-[12px] cursor-pointer ${
                    page === 'board' && activeModule === m
                      ? 'bg-white/13 text-[#F3F3F3] font-medium'
                      : 'text-[#A4A4A4] hover:bg-white/8 hover:text-[#F3F3F3]'
                  }`}
                >
                  <Layers className="w-3 h-3 shrink-0 text-[#FF2438]" />
                  <span className="truncate">{m}</span>
                </button>
              ))}
              {pinnedTasks.map((t) => (
                <button
                  key={t.id}
                  type="button"
                  onClick={() => onSelectTask?.(t.id)}
                  className="w-full h-7 px-2 rounded-[2px] flex items-center justify-between text-[12px] text-[#A4A4A4] hover:bg-white/8 hover:text-[#F3F3F3] cursor-pointer"
                >
                  <span className="truncate">{t.title}</span>
                  <span className="text-[10px] font-mono text-[#A4A4A4]/80 ml-2 shrink-0">{t.id}</span>
                </button>
              ))}
            </div>
          )}
        </div>

        {/* MODULES */}
        <div>
          <div className="px-1.5 pb-1 flex items-center justify-between">
            <span className="text-[10px] font-semibold tracking-wider text-[#A4A4A4] uppercase">
              Modules
            </span>
            {activeModule && (
              <button
                type="button"
                onClick={() => onSelectModule?.(null)}
                className="text-[10px] text-[#FF909E] hover:underline cursor-pointer"
              >
                Clear
              </button>
            )}
          </div>
          {modules.length === 0 ? (
            <p className="px-2 py-0.5 text-[11px] text-[#A4A4A4]/60">No modules</p>
          ) : (
            <div className="space-y-0.5">
              {modules.map((m) => {
                const active = page === 'board' && activeModule === m
                return (
                  <button
                    key={m}
                    type="button"
                    onClick={() => onSelectModule?.(active ? null : m)}
                    onContextMenu={(e) => {
                      e.preventDefault()
                      setCtxMenu({ mod: m, x: e.clientX, y: e.clientY })
                    }}
                    className={`w-full h-7 px-2 rounded-[2px] flex items-center gap-2 text-[12px] transition-colors cursor-pointer ${
                      active
                        ? 'bg-white/13 text-[#F3F3F3] font-medium'
                        : 'text-[#A4A4A4] hover:bg-white/8 hover:text-[#F3F3F3]'
                    }`}
                  >
                    <Layers className="w-3 h-3 shrink-0" />
                    <span className="truncate">{m}</span>
                  </button>
                )
              })}
            </div>
          )}
        </div>

        {/* LABELS */}
        <div>
          <div className="px-1.5 pb-1 flex items-center justify-between">
            <span className="text-[10px] font-semibold tracking-wider text-[#A4A4A4] uppercase">
              Labels
            </span>
            {activeLabel && (
              <button
                type="button"
                onClick={() => onSelectLabel?.(null)}
                className="text-[10px] text-[#FF909E] hover:underline cursor-pointer"
              >
                Clear
              </button>
            )}
          </div>
          {labels.length === 0 ? (
            <p className="px-2 py-0.5 text-[11px] text-[#A4A4A4]/60">No labels</p>
          ) : (
            <div className="space-y-0.5">
              {labels.map((lbl, idx) => {
                const active = page === 'board' && activeLabel === lbl
                const color = LABEL_COLORS[idx % LABEL_COLORS.length]
                return (
                  <button
                    key={lbl}
                    type="button"
                    onClick={() => onSelectLabel?.(active ? null : lbl)}
                    className={`w-full h-7 px-2 rounded-[2px] flex items-center gap-2 text-[12px] transition-colors cursor-pointer ${
                      active
                        ? 'bg-white/13 text-[#F3F3F3] font-medium'
                        : 'text-[#A4A4A4] hover:bg-white/8 hover:text-[#F3F3F3]'
                    }`}
                  >
                    <span className="w-2 h-2 rounded-full shrink-0" style={{ backgroundColor: color }} />
                    <span className="truncate">{lbl}</span>
                  </button>
                )
              })}
            </div>
          )}
        </div>
      </nav>

      {/* OpenPencil Project switcher: [Settings] < [dots / active] > [+] */}
      <div className="px-2 py-2 border-t border-[#282828] flex items-center justify-between gap-1">
        <button
          type="button"
          onClick={() => onOpenProjectPanel?.()}
          title="Project overview & settings"
          aria-label="Project settings"
          className="w-7 h-7 rounded-[2px] flex items-center justify-center text-[#A4A4A4] hover:text-[#F3F3F3] hover:bg-white/8 cursor-pointer shrink-0"
        >
          <Settings className="w-3.5 h-3.5" />
        </button>

        <div className="flex-1 min-w-0 h-7 flex items-center justify-between px-1">
          <button
            type="button"
            onClick={prevProject}
            disabled={projects.length <= 1}
            aria-label="Previous project"
            className="w-5 h-6 rounded-[2px] flex items-center justify-center text-[#A4A4A4] hover:text-[#F3F3F3] hover:bg-white/8 disabled:opacity-30 cursor-pointer"
          >
            <ChevronLeft className="w-3.5 h-3.5" />
          </button>

          <div className="flex items-center gap-1.5 overflow-hidden" title={projects[activeIdx]?.name ?? ''}>
            {projects.map((p) => {
              const isCurrent = p.key === activeKey
              return (
                <button
                  key={p.key}
                  type="button"
                  onClick={() => onSelectProject(p.key)}
                  title={`${p.name} (${p.key})`}
                  aria-label={`Select project ${p.name}`}
                  className={`transition-all cursor-pointer rounded-full ${
                    isCurrent
                      ? 'px-1.5 h-4 bg-[#FF2438] text-[#090909] text-[10px] font-mono font-bold flex items-center'
                      : 'w-1.5 h-1.5 bg-[#6E6E6E] hover:bg-[#A4A4A4]'
                  }`}
                >
                  {isCurrent ? p.key : null}
                </button>
              )
            })}
          </div>

          <button
            type="button"
            onClick={nextProject}
            disabled={projects.length <= 1}
            aria-label="Next project"
            className="w-5 h-6 rounded-[2px] flex items-center justify-center text-[#A4A4A4] hover:text-[#F3F3F3] hover:bg-white/8 disabled:opacity-30 cursor-pointer"
          >
            <ChevronRight className="w-3.5 h-3.5" />
          </button>
        </div>

        <button
          type="button"
          onClick={onOpenNewProject}
          title="New project"
          aria-label="New project"
          className="w-7 h-7 rounded-[2px] flex items-center justify-center text-[#A4A4A4] hover:text-[#F3F3F3] hover:bg-white/8 cursor-pointer shrink-0"
        >
          <Plus className="w-3.5 h-3.5" />
        </button>
      </div>

      {/* Bloody Footer */}
      <div className="px-3 py-2 border-t border-[#282828] flex items-center justify-between text-[11px] text-[#A4A4A4]">
        <span className="flex items-center gap-1.5">
          Blood
          <span className="w-1.5 h-1.5 rounded-full bg-[#FF2438]" />
          {health?.storage ?? 'bsqlite'}
        </span>
        <span className="font-mono">v{health?.blood_version ?? '0.0.25'}</span>
      </div>

      {ctxMenu && (
        <div
          style={{ left: ctxMenu.x, top: ctxMenu.y }}
          className="fixed z-50 min-w-[120px] py-1 rounded-[2px] bg-[#1C1C1C] border border-[#717171] shadow-lg"
          onClick={(e) => e.stopPropagation()}
        >
          <button
            type="button"
            onClick={() => {
              onTogglePinModule?.(ctxMenu.mod)
              setCtxMenu(null)
            }}
            className="w-full px-3 py-1.5 text-left text-[12px] text-[#F2F2F2] hover:bg-white/10 flex items-center gap-2 cursor-pointer"
          >
            <Pin className="w-3 h-3 text-[#FF2438]" />
            {pinnedModules.includes(ctxMenu.mod) ? 'Unpin' : 'Pin'}
          </button>
        </div>
      )}
    </aside>
  )
}
