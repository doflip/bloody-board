import type { Meta, StoryObj } from '@storybook/react-vite'
import { NewProjectModal, NewTaskModal } from './Modals'

const meta: Meta<typeof NewTaskModal> = {
  title: 'Components/Modals',
  component: NewTaskModal,
}
export default meta

export const TaskModal: StoryObj<typeof NewTaskModal> = {
  args: {
    lanes: [
      { id: 'l1', name: 'To Do', status: 'todo', sort_order: 1 },
      { id: 'l2', name: 'In Progress', status: 'doing', sort_order: 2 },
    ],
    initialLane: 'To Do',
    onClose: () => {},
    onCreate: async () => {},
  },
}

export const ProjectModal: StoryObj<typeof NewProjectModal> = {
  render: () => <NewProjectModal onClose={() => {}} onCreate={async () => {}} />,
}
