import type { Meta, StoryObj } from '@storybook/react-vite'
import { TaskPanel } from './TaskPanel'

const meta: Meta<typeof TaskPanel> = {
  title: 'Components/TaskPanel',
  component: TaskPanel,
  decorators: [
    (Story) => (
      <div className="h-[640px] flex justify-end bg-[#0A0A0A]">
        <Story />
      </div>
    ),
  ],
}
export default meta
type Story = StoryObj<typeof TaskPanel>

export const Default: Story = {
  args: {
    lanes: [
      { id: 'l1', name: 'To Do', status: 'todo', sort_order: 1 },
      { id: 'l2', name: 'In Progress', status: 'doing', sort_order: 2 },
      { id: 'l3', name: 'Done', status: 'done', sort_order: 3 },
    ],
    detail: {
      task: {
        id: 'BB-63',
        project: 'BB',
        number: 63,
        title: 'Implement S9: Links and Blocks graph',
        notes: 'Supports blocks (cycle-checked), relates, and evidence links.',
        lane: 'In Progress',
        status: 'doing',
        priority: 'high',
        task_type: 'feature',
        labels: ['Core'],
        due: null,
        commit_id: null,
        agent: 'antigravity',
        agent_session: 'working',
        archived: false,
        created_at: 1798676435435,
        updated_at: 1798676435435,
        completed_at: null,
      },
      history: [
        {
          id: 1,
          task_id: 'BB-63',
          actor: 'antigravity',
          field: 'claim',
          old_value: '',
          new_value: 'In Progress',
          created_at: 1798676435435,
        },
      ],
      links: [{ id: 1, source_id: 'BB-63', kind: 'blocks', target: 'BB-64', created_at: 1798676435435 }],
    },
    onClose: () => {},
    onUpdate: () => {},
    onArchive: () => {},
    onClaim: () => {},
    onAddLink: async () => {},
    onRemoveLink: async () => {},
  },
}
