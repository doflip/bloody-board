import type { Meta, StoryObj } from '@storybook/react-vite'
import { ProjectPanel } from './ProjectPanel'

const meta: Meta<typeof ProjectPanel> = {
  title: 'Components/ProjectPanel',
  component: ProjectPanel,
  tags: ['autodocs'],
  decorators: [
    (Story) => (
      <div className="h-[640px] flex justify-end bg-[#0A0A0A]">
        <Story />
      </div>
    ),
  ],
}
export default meta
type Story = StoryObj<typeof ProjectPanel>

export const Default: Story = {
  args: {
    project: {
      key: 'BB',
      name: 'Bloody Board',
      notes: 'Contract-first Blood core + GPU web UI.',
      repository: '/home/plus/Projects/blood-carnage/project/bloody-board',
      next_number: 68,
      created_at: 1,
      lanes: [
        { id: 'l0', name: 'Backlog', status: 'backlog', sort_order: 0 },
        { id: 'l1', name: 'To Do', status: 'todo', sort_order: 1 },
        { id: 'l2', name: 'In Progress', status: 'doing', sort_order: 2 },
        { id: 'l3', name: 'Done', status: 'done', sort_order: 3 },
      ],
    },
    tasks: [
      {
        id: 'BB-1',
        project: 'BB',
        number: 1,
        title: 'Task 1',
        notes: '',
        lane: 'Done',
        status: 'done',
        priority: 'high',
        task_type: 'feature',
        labels: [],
        due: null,
        commit_id: null,
        agent: null,
        agent_session: 'idle',
        archived: false,
        created_at: 1,
        updated_at: 1,
        completed_at: 2,
      },
      {
        id: 'BB-2',
        project: 'BB',
        number: 2,
        title: 'Task 2',
        notes: '',
        lane: 'In Progress',
        status: 'doing',
        priority: 'medium',
        task_type: 'task',
        labels: [],
        due: null,
        commit_id: null,
        agent: 'antigravity',
        agent_session: 'working',
        archived: false,
        created_at: 1,
        updated_at: 1,
        completed_at: null,
      },
    ],
    onClose: () => {},
    onUpdate: async () => {},
  },
}
