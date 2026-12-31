import type { HealthInfo, MetricsReport, Project, Task, TaskDetail, TaskLink } from './types'

async function req<T>(path: string, init?: RequestInit): Promise<T> {
  const res = await fetch(path, {
    signal: AbortSignal.timeout(15_000),
    ...init,
    headers: {
      'Content-Type': 'application/json',
      ...(init?.headers ?? {}),
    },
  })
  const data = await res.json().catch(() => null)
  if (!res.ok) {
    const msg = data?.error?.message ?? `Request failed (${res.status})`
    throw new Error(msg)
  }
  return data as T
}

export const api = {
  health: () => req<HealthInfo>('/api/health'),

  getMetrics: () => req<MetricsReport>('/api/metrics'),

  listProjects: async (): Promise<Project[]> => {
    const data = await req<{ projects: Project[] }>('/api/projects')
    return data.projects
  },

  createProject: async (body: { name: string; key: string; repository?: string }): Promise<Project> => {
    const data = await req<{ project: Project }>('/api/projects', {
      method: 'POST',
      body: JSON.stringify(body),
    })
    return data.project
  },

  updateProject: async (
    key: string,
    body: { name?: string; repository?: string; clear_repository?: boolean; notes?: string },
  ): Promise<Project> => {
    const data = await req<{ project: Project }>(`/api/projects/${encodeURIComponent(key)}`, {
      method: 'PATCH',
      body: JSON.stringify(body),
    })
    return data.project
  },

  listTasks: async (project: string, includeArchived = false): Promise<Task[]> => {
    const data = await req<{ tasks: Task[] }>(
      `/api/projects/${encodeURIComponent(project)}/tasks?archived=${includeArchived ? 'true' : 'false'}`,
    )
    return data.tasks
  },

  getTaskDetail: (id: string) => req<TaskDetail>(`/api/tasks/${encodeURIComponent(id)}`),

  createTask: async (body: {
    project: string
    title: string
    notes?: string
    lane?: string
    priority?: string
    task_type?: string
    labels?: string[]
    due?: string
  }): Promise<Task> => {
    const data = await req<{ task: Task }>('/api/tasks', {
      method: 'POST',
      body: JSON.stringify(body),
    })
    return data.task
  },

  updateTask: async (
    id: string,
    body: {
      title?: string
      notes?: string
      lane?: string
      priority?: string
      task_type?: string
      labels?: string[]
      due?: string
      clear_due?: boolean
    },
  ): Promise<Task> => {
    const data = await req<{ task: Task }>(`/api/tasks/${encodeURIComponent(id)}`, {
      method: 'PATCH',
      body: JSON.stringify(body),
    })
    return data.task
  },

  archiveTask: async (id: string): Promise<Task> => {
    const data = await req<{ task: Task }>(`/api/tasks/${encodeURIComponent(id)}/archive`, {
      method: 'POST',
    })
    return data.task
  },

  restoreTask: async (id: string): Promise<Task> => {
    const data = await req<{ task: Task }>(`/api/tasks/${encodeURIComponent(id)}/restore`, {
      method: 'POST',
    })
    return data.task
  },

  claimTask: async (id: string, agent: string): Promise<{ task: Task; claim: string }> => {
    return req<{ task: Task; claim: string }>(`/api/tasks/${encodeURIComponent(id)}/claim`, {
      method: 'POST',
      body: JSON.stringify({ agent }),
    })
  },

  addLink: async (id: string, kind: string, target: string): Promise<TaskLink> => {
    const data = await req<{ link: TaskLink }>(`/api/tasks/${encodeURIComponent(id)}/links`, {
      method: 'POST',
      body: JSON.stringify({ kind, target }),
    })
    return data.link
  },

  removeLink: async (linkId: number): Promise<void> => {
    const res = await fetch(`/api/links/${linkId}`, {
      method: 'DELETE',
      signal: AbortSignal.timeout(15_000),
    })
    if (!res.ok) throw new Error(`Failed to remove link (${res.status})`)
  },

  searchTasks: async (q: string, project?: string): Promise<Task[]> => {
    const qs = new URLSearchParams({ q })
    if (project) qs.set('project', project)
    const data = await req<{ results: Task[] }>(`/api/search?${qs.toString()}`)
    return data.results
  },
}
