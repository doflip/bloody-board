import type { Meta, StoryObj } from '@storybook/react-vite'
import { Sidebar } from './Sidebar'

const meta: Meta<typeof Sidebar> = {
  title: 'Components/Sidebar',
  component: Sidebar,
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
    onSelectProject: () => {},
    onSelectMetrics: () => {},
    onSelectArchive: () => {},
    onNewTask: () => {},
    onOpenSearch: () => {},
    onOpenNewProject: () => {},
  },
}
