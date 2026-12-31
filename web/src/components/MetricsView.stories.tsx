import type { Meta, StoryObj } from '@storybook/react-vite'
import { MetricsView } from './MetricsView'

const meta: Meta<typeof MetricsView> = {
  title: 'Components/MetricsView',
  component: MetricsView,
  tags: ['autodocs'],
  decorators: [
    (Story) => (
      <div className="min-h-[600px] flex bg-[#0A0A0A]">
        <Story />
      </div>
    ),
  ],
}
export default meta
type Story = StoryObj<typeof MetricsView>

export const WithComparison: Story = {
  args: {
    report: {
      available: true,
      count: 5000,
      samples: 10,
      app_version: '0.1.0',
      blood_version: '0.0.25',
      git_commit: 'f549c4f',
      system: {
        cpu: '12th Gen Intel(R) Core(TM) i9-12900',
        cores: 24,
        ram_gb: 30.8,
        platform: 'linux 7.3.11-2-omarchy',
        timestamp: '2026-12-31T00:27:19.143Z',
      },
      results: [
        {
          name: 'Bloody Board',
          impl: 'Blood + bsqlite (HTTP)',
          status: 'ok',
          tasks: 5000,
          cold_start_ms: 27,
          create_per_sec: 3761.3,
          list: { p50_ms: 6.34, p95_ms: 8.4, avg_ms: 6.65 },
          search: { p50_ms: 0.16, p95_ms: 0.7, avg_ms: 0.23 },
          detail: { p50_ms: 0.09, p95_ms: 0.14, avg_ms: 0.09 },
          update: { p50_ms: 0.59, p95_ms: 22.02, avg_ms: 2.72 },
          claim_release: { p50_ms: 0.52, p95_ms: 0.8, avg_ms: 0.55 },
          archive_restore: { p50_ms: 0.35, p95_ms: 0.6, avg_ms: 0.38 },
          links: { p50_ms: 0.39, p95_ms: 0.46, avg_ms: 0.39 },
          links_status: 'ok',
          sse: { p50_ms: 0.35, p95_ms: 0.82, avg_ms: 0.41 },
          sse_status: 'ok',
          peak_rss_mb: 48.2,
        },
        {
          name: 'Rattleboard',
          impl: 'Rattle + JSONL (MCP)',
          status: 'ok',
          tasks: 5000,
          cold_start_ms: 3.1,
          create_per_sec: 1617.3,
          list: { p50_ms: 20.36, p95_ms: 24.66, avg_ms: 20.87 },
          search: { p50_ms: 2.65, p95_ms: 3.63, avg_ms: 2.83 },
          detail: { p50_ms: 0.16, p95_ms: 0.43, avg_ms: 0.2 },
          update: { p50_ms: 0.09, p95_ms: 0.16, avg_ms: 0.1 },
          claim_release: { p50_ms: 0.08, p95_ms: 0.17, avg_ms: 0.09 },
          archive_restore: { p50_ms: 0.07, p95_ms: 0.11, avg_ms: 0.08 },
          links: { p50_ms: 0.06, p95_ms: 0.1, avg_ms: 0.06 },
          links_status: 'ok',
          sse_status: 'n/a',
          peak_rss_mb: 42.4,
        },
      ],
      history: [],
    },
  },
}

export const EmptyState: Story = {
  args: {
    report: { available: false, results: [] },
  },
}
