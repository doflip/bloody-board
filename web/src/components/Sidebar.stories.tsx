import type { Meta, StoryObj } from '@storybook/react-vite'
import { expect, fn } from 'storybook/test'
import { Sidebar } from './Sidebar'

const meta: Meta<typeof Sidebar> = {
  title: 'Components/Sidebar',
  component: Sidebar,
  tags: ['autodocs'],
  decorators: [
    (Story) => (
      <div className="h-[640px] flex bg-[#0A0A0A]">
        <Story />
      </div>
    ),
  ],
}
export default meta
type Story = StoryObj<typeof Sidebar>

export const Default: Story = {
  args: {
    projects: [
      { key: 'BB', name: 'Bloody Board', notes: '', repository: null, next_number: 4, created_at: 1, lanes: [] },
      { key: 'RB', name: 'Rattleboard', notes: '', repository: null, next_number: 12, created_at: 2, lanes: [] },
    ],
    activeKey: 'BB',
    page: 'board',
    health: { ok: true, version: '0.1.0', protocol: 1, storage: 'bsqlite', blood_version: '0.0.25' },
    pinnedTasks: [
      {
        id: 'BB-1',
        project: 'BB',
        number: 1,
        title: 'Stress test bsqlite',
        notes: '',
        lane: 'To Do',
        status: 'todo',
        priority: 'high',
        task_type: 'task',
        labels: ['Core'],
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
    modules: ['Planning', 'Core', 'Web UI'],
    pinnedModules: ['Core'],
    activeModule: null,
    labels: ['Core', 'Plan', 'UI'],
    activeLabel: null,
    onSelectProject: fn(),
    onSelectMetrics: fn(),
    onSelectArchive: fn(),
    onSelectTask: fn(),
    onSelectModule: fn(),
    onTogglePinModule: fn(),
    onSelectLabel: fn(),
    onNewTask: fn(),
    onOpenSearch: fn(),
    onOpenNewProject: fn(),
    onOpenProjectPanel: fn(),
  },
  play: async ({ canvas, userEvent, args }) => {
    await expect(canvas.getByText('v0.1.0')).toBeInTheDocument()
    await expect(canvas.getByText('v0.0.25')).toBeInTheDocument()
    await expect(canvas.getByText('Bloody Board')).toBeInTheDocument()
    await userEvent.click(canvas.getByRole('button', { name: 'Overview' }))
    await expect(args.onOpenProjectPanel).toHaveBeenCalled()
    await userEvent.click(canvas.getByRole('button', { name: 'Metrics' }))
    await expect(args.onSelectMetrics).toHaveBeenCalled()
    await userEvent.click(canvas.getByLabelText('Next project'))
    await expect(args.onSelectProject).toHaveBeenCalledWith('RB')
  },
}

export const MetricsActive: Story = {
  args: {
    ...Default.args,
    page: 'metrics',
  },
}

export const ArchiveActive: Story = {
  args: {
    ...Default.args,
    page: 'archive',
  },
}
