import { useCallback, useEffect, useState } from 'react'
import { Kanban, List, Plus, Search, RotateCcw, SlidersHorizontal } from 'lucide-react'
import { api } from './api'
import type { HealthInfo, MetricsReport, Project, Task, TaskDetail } from './types'
import { Sidebar } from './components/Sidebar'
import { Board } from './components/Board'
import { TaskPanel } from './components/TaskPanel'
import { ProjectPanel } from './components/ProjectPanel'
import { MetricsView } from './components/MetricsView'
import { NewProjectModal, NewTaskModal } from './components/Modals'
import { PriorityBadge, TaskTypeIcon } from './components/Icons'

export function App() {
  const [projects, setProjects] = useState<Project[]>([])
  const [health, setHealth] = useState<HealthInfo | null>(null)
  const [activeKey, setActiveKey] = useState<string>('')
  const [tasks, setTasks] = useState<Task[]>([])
  const [selectedDetail, setSelectedDetail] = useState<TaskDetail | null>(null)
  const [view, setView] = useState<'kanban' | 'list'>('kanban')
  const [page, setPage] = useState<'board' | 'metrics' | 'archive'>('board')
  const [metrics, setMetrics] = useState<MetricsReport | null>(null)
  const [archivedTasks, setArchivedTasks] = useState<Task[]>([])
  const [priorityFilter, setPriorityFilter] = useState<string>('all')
  const [activeLabel, setActiveLabel] = useState<string | null>(null)
  const [activeModule, setActiveModule] = useState<string | null>(null)
  const [pinnedModulesByProj, setPinnedModulesByProj] = useState<Record<string, string[]>>({})
  const [newTaskLane, setNewTaskLane] = useState<string | null>(null)
  const [newProjectOpen, setNewProjectOpen] = useState(false)
  const [projectPanelOpen, setProjectPanelOpen] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [searchOpen, setSearchOpen] = useState(false)
  const [searchQuery, setSearchQuery] = useState('')
  const [searchResults, setSearchResults] = useState<Task[]>([])

  const activeProject = projects.find((p) => p.key === activeKey) ?? null

  const refreshBoard = useCallback(async (key: string) => {
    const list = await api.listTasks(key)
    setTasks(list)
  }, [])

  useEffect(() => {
    let cancelled = false
    api.health().then((h) => {
      if (!cancelled) setHealth(h)
    }).catch(() => {
      // Non-fatal: sidebar falls back to default version labels if health check fails.
    })
    api
      .listProjects()
      .then(async (list) => {
        if (cancelled) return
        let projList = list
        if (projList.length === 0) {
          const created = await api.createProject({ name: 'Bloody Board', key: 'BB' })
          projList = [created]
        }
        setProjects(projList)
        setActiveKey(projList[0].key)
      })
      .catch((e) => {
        if (!cancelled) setError(e instanceof Error ? e.message : String(e))
      })
    return () => {
      cancelled = true
    }
  }, [])

  useEffect(() => {
    if (!activeKey) return
    let cancelled = false
    api
      .listTasks(activeKey)
      .then((list) => {
        if (!cancelled) setTasks(list)
      })
      .catch((e) => {
        if (!cancelled) setError(e instanceof Error ? e.message : String(e))
      })
    return () => {
      cancelled = true
    }
  }, [activeKey])

  useEffect(() => {
    if (!activeKey) return
    const es = new EventSource('/api/events')
    const onEvent = () => {
      refreshBoard(activeKey).catch((e) => {
        setError(e instanceof Error ? e.message : String(e))
      })
    }
    es.addEventListener('board.changed', onEvent)
    es.addEventListener('task.updated', onEvent)
    es.addEventListener('claim.changed', onEvent)
    return () => {
      es.close()
    }
  }, [activeKey, refreshBoard])

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.ctrlKey && e.key.toLowerCase() === 'k') {
        e.preventDefault()
        setSearchOpen((v) => !v)
      } else if (e.ctrlKey && e.key.toLowerCase() === 'n') {
        e.preventDefault()
        setNewTaskLane('To Do')
      } else if (e.key === 'Escape') {
        setSearchOpen(false)
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [])

  const allLabels = Array.from(new Set(tasks.flatMap((t) => t.labels))).sort()
  const pinnedModules = pinnedModulesByProj[activeKey] ?? []
  const visibleTasks = tasks.filter((t) => {
    if (priorityFilter !== 'all' && t.priority !== priorityFilter) return false
    if (activeLabel && !t.labels.includes(activeLabel)) return false
    if (activeModule && t.task_type !== activeModule) return false
    return true
  })

  const handleTogglePinModule = (mod: string) => {
    if (!activeKey) return
    setPinnedModulesByProj((prev) => {
      const cur = prev[activeKey] ?? []
      const next = cur.includes(mod) ? cur.filter((m) => m !== mod) : [...cur, mod]
      return { ...prev, [activeKey]: next }
    })
  }

  const handleSelectTask = async (id: string) => {
    const detail = await api.getTaskDetail(id)
    setProjectPanelOpen(false)
    setSelectedDetail(detail)
  }

  const handleCreateTask = async (data: {
    title: string
    lane: string
    task_type: string
    priority: string
    labels: string[]
    notes: string
  }) => {
    if (!activeProject) return
    const created = await api.createTask({
      project: activeProject.key,
      title: data.title,
      lane: data.lane,
      task_type: data.task_type,
      priority: data.priority,
      labels: data.labels,
      notes: data.notes,
    })
    await refreshBoard(activeProject.key)
    setSelectedDetail(await api.getTaskDetail(created.id))
  }

  const handleUpdateTask = async (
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
  ) => {
    await api.updateTask(id, patch)
    if (activeKey) await refreshBoard(activeKey)
    setSelectedDetail(await api.getTaskDetail(id))
  }

  const handleArchiveTask = async (id: string) => {
    await api.archiveTask(id)
    setSelectedDetail(null)
    if (activeKey) await refreshBoard(activeKey)
  }

  const handleClaimTask = async (id: string) => {
    await api.claimTask(id, 'user')
    if (activeKey) await refreshBoard(activeKey)
    setSelectedDetail(await api.getTaskDetail(id))
  }

  const handleAddLink = async (id: string, kind: string, target: string) => {
    await api.addLink(id, kind, target)
    setSelectedDetail(await api.getTaskDetail(id))
  }

  const handleRemoveLink = async (linkId: number) => {
    if (!selectedDetail) return
    await api.removeLink(linkId)
    setSelectedDetail(await api.getTaskDetail(selectedDetail.task.id))
  }

  const handleCreateProject = async (name: string, key: string, repository?: string) => {
    const created = await api.createProject({ name, key, repository })
    setProjects((prev) => [...prev, created])
    setActiveKey(created.key)
    setPage('board')
    setSelectedDetail(null)
  }

  const handleUpdateProject = async (
    key: string,
    patch: { name?: string; repository?: string; clear_repository?: boolean; notes?: string },
  ) => {
    const updated = await api.updateProject(key, patch)
    setProjects((prev) => prev.map((p) => (p.key === key ? updated : p)))
  }

  const loadArchive = async (key: string) => {
    const all = await api.listTasks(key, true)
    setArchivedTasks(all.filter((t) => t.archived))
  }

  const runSearch = async (q: string) => {
    setSearchQuery(q)
    if (!q.trim()) {
      setSearchResults([])
      return
    }
    setSearchResults(await api.searchTasks(q, activeKey || undefined))
  }

  return (
    <div className="h-screen w-screen overflow-hidden flex bg-[#0A0A0A] text-[#F2F2F2]">
      <Sidebar
        projects={projects}
        activeKey={activeKey}
        page={page}
        health={health}
        pinnedTasks={tasks.filter((t) => t.priority === 'urgent').slice(0, 5)}
        pinnedModules={pinnedModules}
        modules={Array.from(new Set(tasks.map((t) => t.task_type))).sort()}
        activeModule={activeModule}
        labels={allLabels}
        activeLabel={activeLabel}
        onSelectProject={(k) => {
          setActiveKey(k)
          setPage('board')
          setActiveLabel(null)
          setActiveModule(null)
          setSelectedDetail(null)
        }}
        onSelectMetrics={() => {
          setPage('metrics')
          setSelectedDetail(null)
          api.getMetrics().then(setMetrics).catch((e) => {
            setError(e instanceof Error ? e.message : String(e))
          })
        }}
        onSelectArchive={() => {
          setPage('archive')
          setSelectedDetail(null)
          if (activeKey) {
            loadArchive(activeKey).catch((e) => {
              setError(e instanceof Error ? e.message : String(e))
            })
          }
        }}
        onSelectTask={handleSelectTask}
        onSelectModule={(mod) => {
          setPage('board')
          setActiveModule(mod)
        }}
        onTogglePinModule={handleTogglePinModule}
        onSelectLabel={(lbl) => {
          setPage('board')
          setActiveLabel(lbl)
        }}
        onNewTask={() => setNewTaskLane('To Do')}
        onOpenSearch={() => setSearchOpen(true)}
        onOpenNewProject={() => setNewProjectOpen(true)}
        onOpenProjectPanel={() => {
          setPage('board')
          setSelectedDetail(null)
          setProjectPanelOpen((v) => !v)
        }}
      />

      <main className="flex-1 flex flex-col min-w-0 h-full">
        <header className="px-5 h-12 flex items-center justify-between border-b border-[#282828] shrink-0">
          <div className="flex items-center gap-2 text-[14px]">
            <span className="font-semibold text-[#F2F2F2]">
              {page === 'metrics' ? 'Performance' : activeProject?.name ?? 'Loading...'}
            </span>
            <span className="text-[#A4A4A4]">&rsaquo;</span>
            <span className="text-[#A4A4A4]">
              {({ metrics: 'Metrics Table', archive: 'Archive', board: 'Work items' })[page]}
            </span>
            {page === 'board' && activeProject && (
              <button
                type="button"
                onClick={() => {
                  setSelectedDetail(null)
                  setProjectPanelOpen((v) => !v)
                }}
                title="Project overview & settings"
                className={`ml-1 p-1 rounded-[2px] cursor-pointer ${
                  projectPanelOpen
                    ? 'bg-white/13 text-[#F2F2F2]'
                    : 'text-[#A4A4A4] hover:text-[#F2F2F2] hover:bg-white/8'
                }`}
              >
                <SlidersHorizontal className="w-3.5 h-3.5" />
              </button>
            )}
          </div>
          {error && (
            <span className="text-[12px] text-[#FF909E] bg-[#2B1216] border border-[#C8485A] px-2 py-0.5 rounded-[2px]">
              {error}
            </span>
          )}
        </header>

        <div className="px-5 h-12 flex items-center justify-between border-b border-[#282828] shrink-0">
          <div className="flex items-center gap-2.5">
            <span className="text-[12px] font-semibold tracking-wider uppercase text-[#F2F2F2]">
              Work Items
            </span>
            <span className="px-1.5 py-0.5 rounded-[2px] bg-white/11 text-[11px] font-mono text-[#A4A4A4]">
              {tasks.length}
            </span>
          </div>

          <div className="flex items-center gap-2">
            {page === 'board' && (
              <select
                value={priorityFilter}
                onChange={(e) => setPriorityFilter(e.target.value)}
                aria-label="Filter by priority"
                className="h-8 px-2 rounded-[2px] bg-[#121212] border border-[#282828] text-[11px] text-[#A4A4A4]"
              >
                <option value="all">All priorities</option>
                <option value="urgent">Urgent</option>
                <option value="high">High</option>
                <option value="medium">Medium</option>
                <option value="low">Low</option>
              </select>
            )}
            <div className="inline-flex rounded-[2px] border border-[#282828] bg-[#121212] p-0.5">
              <button
                type="button"
                onClick={() => setView('kanban')}
                className={`h-7 px-2.5 rounded-[2px] text-[11px] font-semibold tracking-wider uppercase inline-flex items-center gap-1.5 cursor-pointer ${
                  view === 'kanban' ? 'bg-white/15 text-[#F2F2F2]' : 'text-[#A4A4A4] hover:text-[#F2F2F2]'
                }`}
              >
                <Kanban className="w-3.5 h-3.5" /> Kanban
              </button>
              <button
                type="button"
                onClick={() => setView('list')}
                className={`h-7 px-2.5 rounded-[2px] text-[11px] font-semibold tracking-wider uppercase inline-flex items-center gap-1.5 cursor-pointer ${
                  view === 'list' ? 'bg-white/15 text-[#F2F2F2]' : 'text-[#A4A4A4] hover:text-[#F2F2F2]'
                }`}
              >
                <List className="w-3.5 h-3.5" /> List
              </button>
            </div>

            <button
              type="button"
              onClick={() => setNewTaskLane('To Do')}
              className="h-8 px-3 rounded-[2px] bg-[#FF2438] hover:bg-[#FF5060] active:bg-[#EC2036] text-[#090909] text-[12px] font-semibold inline-flex items-center gap-1.5 cursor-pointer"
            >
              <Plus className="w-3.5 h-3.5" /> Add work item
            </button>
          </div>
        </div>

        {page === 'metrics' && <MetricsView report={metrics} />}

        {page === 'archive' && (
          <div className="flex-1 overflow-y-auto p-4 space-y-1.5">
            {archivedTasks.length === 0 ? (
              <p className="text-[13px] text-[#A4A4A4] p-2">No archived work items in {activeKey}.</p>
            ) : (
              archivedTasks.map((t) => (
                <div
                  key={t.id}
                  className="px-3 h-10 rounded-[2px] bg-[#121212] border border-[#282828] flex items-center justify-between"
                >
                  <span className="flex items-center gap-3 min-w-0">
                    <TaskTypeIcon kind={t.task_type} />
                    <span className="text-[11px] font-mono text-[#A4A4A4] w-16 shrink-0">{t.id}</span>
                    <span className="text-[13px] text-[#F2F2F2] truncate">{t.title}</span>
                  </span>
                  <button
                    type="button"
                    onClick={async () => {
                      await api.restoreTask(t.id)
                      if (activeKey) {
                        await loadArchive(activeKey)
                        await refreshBoard(activeKey)
                      }
                    }}
                    className="h-7 px-2.5 rounded-[2px] bg-[#2A2A2A] hover:bg-[#363636] text-[11px] text-[#F2F2F2] inline-flex items-center gap-1 cursor-pointer"
                  >
                    <RotateCcw className="w-3 h-3" /> Restore
                  </button>
                </div>
              ))
            )}
          </div>
        )}

        {page === 'board' && activeProject && view === 'kanban' && (
          <Board
            lanes={activeProject.lanes}
            tasks={visibleTasks}
            selectedId={selectedDetail?.task.id ?? null}
            onSelectTask={handleSelectTask}
            onNewInLane={(lane) => setNewTaskLane(lane)}
            onMoveTask={(id, lane) => handleUpdateTask(id, { lane })}
          />
        )}

        {page === 'board' && activeProject && view === 'list' && (
          <div className="flex-1 overflow-y-auto p-4 space-y-1">
            {visibleTasks.map((t) => (
              <button
                key={t.id}
                type="button"
                onClick={() => handleSelectTask(t.id)}
                className="w-full px-3 h-10 rounded-[2px] bg-[#121212] hover:bg-[#1E1E1E] border border-[#282828] flex items-center justify-between text-left cursor-pointer"
              >
                <span className="flex items-center gap-3 min-w-0">
                  <TaskTypeIcon kind={t.task_type} />
                  <span className="text-[11px] font-mono text-[#A4A4A4] w-16 shrink-0">{t.id}</span>
                  <span className="text-[13px] text-[#F2F2F2] truncate">{t.title}</span>
                </span>
                <span className="flex items-center gap-2 shrink-0">
                  <PriorityBadge priority={t.priority} />
                  <span className="text-[11px] text-[#A4A4A4] w-24 text-right">{t.lane}</span>
                </span>
              </button>
            ))}
          </div>
        )}
      </main>

      {projectPanelOpen && activeProject && (
        <ProjectPanel
          key={activeProject.key}
          project={activeProject}
          tasks={tasks}
          onClose={() => setProjectPanelOpen(false)}
          onUpdate={handleUpdateProject}
        />
      )}

      {selectedDetail && activeProject && (
        <TaskPanel
          key={selectedDetail.task.id}
          detail={selectedDetail}
          lanes={activeProject.lanes}
          onClose={() => setSelectedDetail(null)}
          onUpdate={handleUpdateTask}
          onArchive={handleArchiveTask}
          onClaim={handleClaimTask}
          onAddLink={handleAddLink}
          onRemoveLink={handleRemoveLink}
        />
      )}

      {searchOpen && (
        <div
          className="fixed inset-0 bg-black/70 flex items-start justify-center pt-24 z-50"
          onClick={() => setSearchOpen(false)}
        >
          <div
            className="w-[520px] bg-[#1C1C1C] border border-[#717171] rounded-[2px] p-3"
            onClick={(e) => e.stopPropagation()}
          >
            <div className="flex items-center gap-2 px-2 pb-2 border-b border-[#282828]">
              <Search className="w-4 h-4 text-[#A4A4A4]" />
              <input
                autoFocus
                value={searchQuery}
                onChange={(e) => runSearch(e.target.value)}
                placeholder="Search work items..."
                className="w-full bg-transparent text-[14px] text-[#F2F2F2] focus:outline-none"
              />
            </div>
            <div className="max-h-72 overflow-y-auto pt-2 space-y-1">
              {searchResults.map((r) => (
                <button
                  key={r.id}
                  type="button"
                  onClick={() => {
                    setSearchOpen(false)
                    handleSelectTask(r.id)
                  }}
                  className="w-full px-2.5 py-2 rounded-[2px] hover:bg-white/8 flex items-center justify-between text-left text-[13px] cursor-pointer"
                >
                  <span className="flex items-center gap-2 truncate">
                    <span className="font-mono text-[11px] text-[#A4A4A4]">{r.id}</span>
                    <span className="truncate">{r.title}</span>
                  </span>
                  <span className="text-[11px] text-[#A4A4A4]">{r.lane}</span>
                </button>
              ))}
            </div>
          </div>
        </div>
      )}
      {newTaskLane && activeProject && (
        <NewTaskModal
          lanes={activeProject.lanes}
          initialLane={newTaskLane}
          onClose={() => setNewTaskLane(null)}
          onCreate={handleCreateTask}
        />
      )}

      {newProjectOpen && (
        <NewProjectModal onClose={() => setNewProjectOpen(false)} onCreate={handleCreateProject} />
      )}
    </div>
  )
}

export default App
