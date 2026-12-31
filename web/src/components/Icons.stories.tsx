import type { Meta, StoryObj } from '@storybook/react-vite'
import { LaneStatusIcon, PriorityBadge, TaskTypeIcon } from './Icons'

const meta: Meta = {
  title: 'Primitives/Icons & Badges',
  tags: ['autodocs'],
}
export default meta

export const AllTokens: StoryObj = {
  render: () => (
    <div className="p-6 bg-[#0A0A0A] text-[#F2F2F2] space-y-6">
      <div>
        <h3 className="text-[11px] font-semibold uppercase tracking-wider text-[#A4A4A4] mb-2">Task Types</h3>
        <div className="flex items-center gap-4 text-[13px]">
          <span className="flex items-center gap-1.5"><TaskTypeIcon kind="task" /> Task</span>
          <span className="flex items-center gap-1.5"><TaskTypeIcon kind="feature" /> Feature</span>
          <span className="flex items-center gap-1.5"><TaskTypeIcon kind="improvement" /> Improvement</span>
          <span className="flex items-center gap-1.5"><TaskTypeIcon kind="bug" /> Bug</span>
        </div>
      </div>

      <div>
        <h3 className="text-[11px] font-semibold uppercase tracking-wider text-[#A4A4A4] mb-2">Lane Statuses</h3>
        <div className="flex items-center gap-4 text-[13px]">
          <span className="flex items-center gap-1.5"><LaneStatusIcon status="backlog" /> Backlog</span>
          <span className="flex items-center gap-1.5"><LaneStatusIcon status="todo" /> To Do</span>
          <span className="flex items-center gap-1.5"><LaneStatusIcon status="doing" /> In Progress</span>
          <span className="flex items-center gap-1.5"><LaneStatusIcon status="done" /> Done</span>
        </div>
      </div>

      <div>
        <h3 className="text-[11px] font-semibold uppercase tracking-wider text-[#A4A4A4] mb-2">Priority Badges</h3>
        <div className="flex items-center gap-2">
          <PriorityBadge priority="urgent" />
          <PriorityBadge priority="high" />
          <PriorityBadge priority="medium" />
          <PriorityBadge priority="low" />
        </div>
      </div>
    </div>
  ),
}
