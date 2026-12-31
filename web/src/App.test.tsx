import '@testing-library/jest-dom/vitest'
import { render, screen, waitFor } from '@testing-library/react'
import { describe, expect, it, vi } from 'vitest'
import App from './App'
import { api } from './api'

describe('App', () => {
  it('renders project board and tasks from the HTTP contract', async () => {
    vi.spyOn(api, 'listProjects').mockResolvedValue([
      {
        key: 'BB',
        name: 'Bloody Board',
        notes: '',
        repository: null,
        next_number: 2,
        created_at: 1,
        lanes: [
          { id: 'BB-lane-1', name: 'To Do', status: 'todo', sort_order: 1 },
          { id: 'BB-lane-2', name: 'In Progress', status: 'doing', sort_order: 2 },
        ],
      },
    ])
    vi.spyOn(api, 'listTasks').mockResolvedValue([
      {
        id: 'BB-1',
        project: 'BB',
        number: 1,
        title: 'Wire GPU UI',
        notes: '',
        lane: 'To Do',
        status: 'todo',
        priority: 'high',
        task_type: 'feature',
        labels: ['UI'],
        due: null,
        commit_id: null,
        agent: null,
        agent_session: 'idle',
        archived: false,
        created_at: 1,
        updated_at: 1,
        completed_at: null,
      },
    ])

    render(<App />)

    await waitFor(() => {
      expect(screen.getByText('Wire GPU UI')).toBeInTheDocument()
    })
    expect(screen.getByText('BB-1')).toBeInTheDocument()
  })
})
