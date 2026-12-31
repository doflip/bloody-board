export interface Lane {
  id: string
  name: string
  status: 'backlog' | 'todo' | 'doing' | 'done'
  sort_order: number
}

export interface Project {
  key: string
  name: string
  notes: string
  repository: string | null
  next_number: number
  created_at: number
  lanes: Lane[]
}

export interface Task {
  id: string
  project: string
  number: number
  title: string
  notes: string
  lane: string
  status: 'backlog' | 'todo' | 'doing' | 'done'
  priority: 'none' | 'low' | 'medium' | 'high' | 'urgent'
  task_type: 'task' | 'bug' | 'feature' | 'improvement'
  labels: string[]
  due: string | null
  commit_id: string | null
  agent: string | null
  agent_session: string
  archived: boolean
  created_at: number
  updated_at: number
  completed_at: number | null
}

export interface HistoryEntry {
  id: number
  task_id: string
  actor: string
  field: string
  old_value: string
  new_value: string
  created_at: number
}

export interface TaskLink {
  id: number
  source_id: string
  kind: string
  target: string
  created_at: number
}

export interface TaskDetail {
  task: Task
  history: HistoryEntry[]
  links: TaskLink[]
}

export interface HealthInfo {
  ok: boolean
  version: string
  protocol: number
  storage: string
  blood_version: string
}

export interface LatencyStats {
  p50_ms: number
  p95_ms: number
  avg_ms: number
}

export interface BenchResult {
  name: string
  impl: string
  status: string
  tasks: number
  cold_start_ms?: number
  create_per_sec?: number
  list?: LatencyStats
  search?: LatencyStats
  detail?: LatencyStats
  update?: LatencyStats | null
  claim_release?: LatencyStats | null
  archive_restore?: LatencyStats | null
  links?: LatencyStats | null
  links_status?: string
  sse?: LatencyStats | null
  sse_status?: string
  peak_rss_mb?: number | null
}

export interface TimelineRun {
  timestamp: string
  app_version: string
  blood_version: string
  git_commit: string
  count: number
  results: BenchResult[]
}

export interface MetricsReport {
  available: boolean
  count?: number
  samples?: number
  app_version?: string
  blood_version?: string
  git_commit?: string
  system?: {
    cpu: string
    cores: number
    ram_gb: number
    platform: string
    timestamp: string
  }
  results: BenchResult[]
  history?: TimelineRun[]
}
