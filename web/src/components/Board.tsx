import { Plus } from 'lucide-react'
import type { Lane, Task } from '../types'
import { LaneStatusIcon, PriorityBadge, TaskTypeIcon } from './Icons'

interface BoardProps {
  lanes: Lane[]
  tasks: Task[]
  selectedId: string | null
  onSelectTask: (id: string) => void
  onNewInLane: (laneName: string) => void
  onMoveTask: (taskId: string, laneName: string) => void
}

export function Board({
  lanes,
  tasks,
  selectedId,
  onSelectTask,
  onNewInLane,
  onMoveTask,
}: BoardProps) {
  return (
    <div className="flex-1 overflow-x-auto overflow-y-hidden p-4 flex gap-3">
      {lanes.map((lane) => {
        const laneTasks = tasks.filter((t) => t.lane === lane.name)
        return (
          <section
            key={lane.id}
            onDragOver={(e) => e.preventDefault()}
            onDrop={(e) => {
              e.preventDefault()
              const taskId = e.dataTransfer.getData('text/plain')
              if (taskId) onMoveTask(taskId, lane.name)
            }}
            className="flex-1 min-w-[210px] bg-[#121212] border border-[#282828] flex flex-col h-full"
          >
            <header className="px-3 h-10 flex items-center justify-between border-b border-[#282828]">
              <div className="flex items-center gap-2">
                <LaneStatusIcon status={lane.status} />
                <span className="text-[11px] font-semibold tracking-[0.06em] uppercase text-[#F2F2F2]">
                  {lane.name}
                </span>
                <span className="px-1.5 py-0.5 rounded-[2px] bg-white/11 text-[11px] font-mono text-[#A4A4A4]">
                  {laneTasks.length}
                </span>
              </div>
              <button
                type="button"
                onClick={() => onNewInLane(lane.name)}
                aria-label={`Add task to ${lane.name}`}
                className="p-1 rounded-[2px] text-[#A4A4A4] hover:text-[#F2F2F2] hover:bg-white/8 cursor-pointer"
              >
                <Plus className="w-3.5 h-3.5" />
              </button>
            </header>

            <div className="flex-1 overflow-y-auto p-2 space-y-2">
              <button
                type="button"
                onClick={() => onNewInLane(lane.name)}
                className="w-full h-7 px-2 rounded-[2px] flex items-center gap-1.5 text-[12px] text-[#A4A4A4] hover:text-[#F2F2F2] hover:bg-white/5 transition-colors cursor-pointer"
              >
                <Plus className="w-3.5 h-3.5" />
                New task
              </button>
              {laneTasks.map((task) => {
                const selected = task.id === selectedId
                return (
                  <article
                    key={task.id}
                    draggable
                    onDragStart={(e) => e.dataTransfer.setData('text/plain', task.id)}
                    onClick={() => onSelectTask(task.id)}
                    className={`p-3 rounded-[2px] bg-[#1E1E1E] hover:bg-[#282828] border transition-colors cursor-pointer ${
                      selected ? 'border-[#FF2438]' : 'border-[#282828]'
                    }`}
                  >
                    <div className="flex items-center justify-between gap-2 mb-1.5">
                      <span className="flex items-center gap-1.5 text-[11px] font-mono text-[#A4A4A4]">
                        <TaskTypeIcon kind={task.task_type} />
                        {task.id}
                      </span>
                      {task.agent && (
                        <span className="px-1.5 py-0.5 rounded-[2px] bg-[#2A0C11] border border-[#FF2438]/50 text-[#FF8F9C] text-[10px] font-mono">
                          {task.agent}
                        </span>
                      )}
                    </div>

                    <h3 className="text-[14px] leading-[17px] font-medium text-[#F2F2F2] mb-2">
                      {task.title}
                    </h3>

                    <div className="flex flex-wrap gap-1.5">
                      <PriorityBadge priority={task.priority} />
                      {task.labels.map((lbl) => (
                        <span
                          key={lbl}
                          className="inline-flex items-center px-1.5 h-[22px] rounded-[2px] bg-[#2A2A2A] border border-[#454545] text-[#DADADA] text-[11px]"
                        >
                          {lbl}
                        </span>
                      ))}
                      {task.due && (
                        <span className="inline-flex items-center px-1.5 h-[22px] rounded-[2px] bg-[#2A2A2A] border border-[#454545] text-[#A4A4A4] text-[11px] font-mono">
                          {task.due}
                        </span>
                      )}
                    </div>
                  </article>
                )
              })}
            </div>
          </section>
        )
      })}
    </div>
  )
}
