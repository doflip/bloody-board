import type { Meta, StoryObj } from '@storybook/react-vite'
import { Board } from './Board'

const meta: Meta<typeof Board> = {
  title: 'Components/Board',
  component: Board,
  tags: ['autodocs'],
  decorators: [
    (Story) => (
      <div className="h-[600px] flex bg-[#0A0A0A]">
        <Story />
      </div>
    ),
  ],
}
export default meta
type Story = StoryObj<typeof Board>

export const Default: Story = {
  args: {
    lanes: [
      { id: 'l0', name: 'Backlog', status: 'backlog', sort_order: 0 },
      { id: 'l1', name: 'To Do', status: 'todo', sort_order: 1 },
      { id: 'l2', name: 'In Progress', status: 'doing', sort_order: 2 },
      { id: 'l3', name: 'Done', status: 'done', sort_order: 3 },
    ],
    tasks: [
      {
        id: 'BB-1',
        project: 'BB',
        number: 1,
        title: 'Wire S10 Live Event Push (SSE)',
        notes: '',
        lane: 'In Progress',
        status: 'doing',
        priority: 'urgent',
        task_type: 'feature',
        labels: ['Core', 'SSE'],
        due: '2026-12-31',
        commit_id: null,
        agent: 'antigravity',
        agent_session: 'working',
        archived: false,
        created_at: 1,
        updated_at: 1,
        completed_at: null,
      },
      {
        id: 'BB-2',
        project: 'BB',
        number: 2,
        title: 'Optimize S4 indexed search',
        notes: '',
        lane: 'To Do',
        status: 'todo',
        priority: 'high',
        task_type: 'improvement',
        labels: ['bsqlite'],
        due: null,
        commit_id: null,
        agent: null,
        agent_session: 'idle',
        archived: false,
        created_at: 1,
        updated_at: 1,
        completed_at: null,
      },
    ],
    selectedId: 'BB-1',
    onSelectTask: () => {},
    onNewInLane: () => {},
    onMoveTask: () => {},
  },
}

export const EmptyBoard: Story = {
  args: {
    ...Default.args,
    tasks: [],
    selectedId: null,
  },
}
