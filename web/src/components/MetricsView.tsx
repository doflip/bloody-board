import { BarChart3, Cpu, History, Info, Zap } from 'lucide-react'
import type { BenchResult, MetricsReport } from '../types'

interface SliceRow {
  id: string
  name: string
  direction: 'higher' | 'lower' | 'info'
  score?: (r: BenchResult) => number | null
  render: (r: BenchResult) => string
}

const SLICES: SliceRow[] = [
  {
    id: 'S1',
    name: 'Cold Start & Ready',
    direction: 'lower',
    score: (r) => r.cold_start_ms ?? null,
    render: (r) => (r.cold_start_ms != null ? `${r.cold_start_ms} ms` : '—'),
  },
  {
    id: 'S2',
    name: 'Bulk Create (N tasks)',
    direction: 'higher',
    score: (r) => r.create_per_sec ?? null,
    render: (r) => (r.create_per_sec != null ? `${r.create_per_sec}/s` : '—'),
  },
  {
    id: 'S3',
    name: 'List / Board Query (p50 / p95)',
    direction: 'lower',
    score: (r) => r.list?.p50_ms ?? null,
    render: (r) => (r.list ? `${r.list.p50_ms} / ${r.list.p95_ms} ms` : '—'),
  },
  {
    id: 'S4',
    name: 'Keyword Search (p50 / p95)',
    direction: 'lower',
    score: (r) => r.search?.p50_ms ?? null,
    render: (r) => (r.search ? `${r.search.p50_ms} / ${r.search.p95_ms} ms` : '—'),
  },
  {
    id: 'S5',
    name: 'Task Detail + History (p50 / p95)',
    direction: 'lower',
    score: (r) => r.detail?.p50_ms ?? null,
    render: (r) => (r.detail ? `${r.detail.p50_ms} / ${r.detail.p95_ms} ms` : '—'),
  },
  {
    id: 'S6',
    name: 'Update / Move Lane (p50 / p95)',
    direction: 'lower',
    score: (r) => r.update?.p50_ms ?? null,
    render: (r) => (r.update ? `${r.update.p50_ms} / ${r.update.p95_ms} ms` : '—'),
  },
  {
    id: 'S7',
    name: 'Agent Claim + Release (p50 / p95)',
    direction: 'lower',
    score: (r) => r.claim_release?.p50_ms ?? null,
    render: (r) => (r.claim_release ? `${r.claim_release.p50_ms} / ${r.claim_release.p95_ms} ms` : '—'),
  },
  {
    id: 'S8',
    name: 'Archive & Restore (p50 / p95)',
    direction: 'lower',
    score: (r) => r.archive_restore?.p50_ms ?? null,
    render: (r) => (r.archive_restore ? `${r.archive_restore.p50_ms} / ${r.archive_restore.p95_ms} ms` : '—'),
  },
  {
    id: 'S9',
    name: 'Links / Blocks Graph (p50 / p95)',
    direction: 'lower',
    score: (r) => r.links?.p50_ms ?? null,
    render: (r) => (r.links ? `${r.links.p50_ms} / ${r.links.p95_ms} ms` : r.links_status ?? 'unimplemented'),
  },
  {
    id: 'S10',
    name: 'Live Event Push (SSE, p50 / p95)',
    direction: 'lower',
    score: (r) => r.sse?.p50_ms ?? null,
    render: (r) => (r.sse ? `${r.sse.p50_ms} / ${r.sse.p95_ms} ms` : r.sse_status ?? 'unimplemented'),
  },
  {
    id: 'MEM',
    name: 'Peak RSS Memory',
    direction: 'lower',
    score: (r) => r.peak_rss_mb ?? null,
    render: (r) => (r.peak_rss_mb != null ? `${r.peak_rss_mb} MB` : '—'),
  },
]

function bestValueForRow(slice: SliceRow, results: BenchResult[]): number | null {
  if (!slice.score || slice.direction === 'info') return null
  const vals = results.map(slice.score).filter((v): v is number => v != null)
  if (vals.length === 0) return null
  return slice.direction === 'higher' ? Math.max(...vals) : Math.min(...vals)
}

function cellTextClass(val: string, isBest: boolean): string {
  if (val === 'unimplemented') return 'text-[#FF909E]'
  if (isBest) return 'text-[#5FBF77] font-semibold'
  if (val === 'n/a') return 'text-[#A4A4A4]'
  return 'text-[#F2F2F2]'
}

function formatSpeedup(bbVal: number | null, otherVal: number | null, higherIsBetter: boolean): string | null {
  if (bbVal == null || otherVal == null || bbVal <= 0 || otherVal <= 0) return null
  const ratio = higherIsBetter ? bbVal / otherVal : otherVal / bbVal
  if (ratio >= 1) return `${ratio.toFixed(1)}× faster`
  return `${(1 / ratio).toFixed(1)}× slower`
}

export function MetricsView({ report }: { report: MetricsReport | null }) {
  if (!report || !report.available) {
    return (
      <div className="flex-1 p-6 overflow-y-auto">
        <div className="max-w-3xl p-6 rounded-[2px] bg-[#121212] border border-[#282828]">
          <div className="flex items-center gap-2 text-[14px] font-semibold text-[#F2F2F2] mb-2">
            <BarChart3 className="w-4 h-4 text-[#FF2438]" />
            No benchmark results yet
          </div>
          <p className="text-[13px] text-[#A4A4A4] mb-3">
            Run the 1-to-1 benchmark suite across Bloody Board, Rattleboard, and OpenBoard:
          </p>
          <pre className="p-3 rounded-[2px] bg-[#0A0A0A] border border-[#282828] text-[12px] font-mono text-[#F2F2F2]">
            ./bb bench 5000 10
          </pre>
        </div>
      </div>
    )
  }

  return (
    <div className="flex-1 p-6 overflow-y-auto space-y-5">
      {report.system && (
        <div className="p-4 rounded-[2px] bg-[#121212] border border-[#282828] flex flex-wrap items-center justify-between gap-4 text-[12px]">
          <div className="flex items-center gap-2 text-[#F2F2F2]">
            <Cpu className="w-4 h-4 text-[#FF2438]" />
            <span className="font-semibold">{report.system.cpu}</span>
            <span className="text-[#A4A4A4]">
              ({report.system.cores} cores, {report.system.ram_gb} GB RAM)
            </span>
          </div>
          <div className="text-[#A4A4A4] font-mono">
            v{report.app_version ?? '0.1.0'} · Blood {report.blood_version ?? '0.0.25'} ·{' '}
            {report.git_commit ?? 'head'} · N={report.count} · samples={report.samples ?? 50}
          </div>
        </div>
      )}

      <div className="p-3.5 rounded-[2px] bg-[#121212] border border-[#282828] flex items-start gap-2.5 text-[12px] text-[#A4A4A4]">
        <Info className="w-4 h-4 text-[#FF2438] shrink-0 mt-0.5" />
        <div className="space-y-1">
          <div>
            <span className="text-[#F2F2F2] font-medium">Reading the table:</span>{' '}
            <span className="text-[#5FBF77] font-mono">green</span> marks the fastest value per row.{' '}
            <span className="font-mono text-[#F2F2F2]">&uarr;</span> = higher is better (throughput);{' '}
            <span className="font-mono text-[#F2F2F2]">&darr;</span> = lower is better (latency &amp; memory).
          </div>
          <div>
            Bloody Board runs over <span className="font-mono text-[#F2F2F2]">HTTP/1.1 + bsqlite (WAL)</span>;
            Rattleboard (<span className="font-mono text-[#F2F2F2]">in-memory + JSONL</span>) and OpenBoard (
            <span className="font-mono text-[#F2F2F2]">SQLite</span>) run over persistent{' '}
            <span className="font-mono text-[#F2F2F2]">stdio MCP</span>.
          </div>
        </div>
      </div>

      <div className="rounded-[2px] border border-[#282828] overflow-x-auto bg-[#121212]">
        <table className="w-full text-left border-collapse text-[13px]">
          <thead>
            <tr className="border-b border-[#282828] bg-[#151515] text-[11px] font-semibold uppercase tracking-wider text-[#A4A4A4]">
              <th className="py-3 px-4 w-20">Slice</th>
              <th className="py-3 px-4">Feature / Operation</th>
              {report.results.map((r) => (
                <th key={r.name} className="py-3 px-4">
                  <div className="text-[#F2F2F2]">{r.name}</div>
                  <div className="text-[10px] font-normal normal-case font-mono text-[#A4A4A4]">{r.impl}</div>
                </th>
              ))}
            </tr>
          </thead>
          <tbody className="divide-y divide-[#282828]">
            {SLICES.map((slice) => {
              const best = bestValueForRow(slice, report.results)
              const dirLabel = slice.direction === 'higher' ? '↑' : slice.direction === 'lower' ? '↓' : ''
              return (
                <tr key={slice.id} className="hover:bg-white/5">
                  <td className="py-2.5 px-4 font-mono text-[11px] text-[#FF909E]">{slice.id}</td>
                  <td className="py-2.5 px-4 text-[#F2F2F2]">
                    <span>{slice.name}</span>
                    {dirLabel && (
                      <span className="ml-1.5 text-[11px] font-mono text-[#A4A4A4]">{dirLabel}</span>
                    )}
                  </td>
                  {report.results.map((r) => {
                    const val = slice.render(r)
                    const score = slice.score ? slice.score(r) : null
                    const isBest = best != null && score != null && score === best
                    return (
                      <td
                        key={`${slice.id}-${r.name}`}
                        className={`py-2.5 px-4 font-mono text-[12px] ${cellTextClass(val, isBest)}`}
                      >
                        {val}
                      </td>
                    )
                  })}
                </tr>
              )
            })}
          </tbody>
        </table>
      </div>

      {(() => {
        const bb = report.results.find((r) => r.name === 'Bloody Board')
        const others = report.results.filter((r) => r.name !== 'Bloody Board' && r.status === 'ok')
        if (!bb || others.length === 0) return null
        const keySlices = SLICES.filter((s) => s.id === 'S2' || s.id === 'S3' || s.id === 'S4' || s.id === 'S5')
        const rb = others.find((o) => o.name === 'Rattleboard')
        const ob = others.find((o) => o.name === 'OpenBoard')
        const ratio = (bbV: number | undefined, oV: number | undefined, higher: boolean) =>
          bbV && oV && bbV > 0 && oV > 0 ? (higher ? bbV / oV : oV / bbV).toFixed(1) : null
        const cRb = ratio(bb.create_per_sec, rb?.create_per_sec, true)
        const cOb = ratio(bb.create_per_sec, ob?.create_per_sec, true)
        const lRb = ratio(bb.list?.p50_ms, rb?.list?.p50_ms, false)
        const lOb = ratio(bb.list?.p50_ms, ob?.list?.p50_ms, false)
        const sRb = ratio(bb.search?.p50_ms, rb?.search?.p50_ms, false)
        const sOb = ratio(bb.search?.p50_ms, ob?.search?.p50_ms, false)
        return (
          <div className="p-4 rounded-[2px] bg-[#121212] border border-[#282828] space-y-3">
            <div className="flex items-center gap-2 text-[12px] font-semibold uppercase tracking-wider text-[#F2F2F2]">
              <Zap className="w-3.5 h-3.5 text-[#FF2438]" />
              Bloody Board Relative Speedup
            </div>
            <p className="text-[13px] leading-relaxed text-[#DADADA]">
              At <span className="font-mono text-[#F2F2F2]">N={report.count}</span> tasks,{' '}
              <span className="font-semibold text-[#F2F2F2]">Bloody Board</span>{' '}
              {cRb && cOb && (
                <>
                  creates tasks{' '}
                  <span className="font-mono font-semibold text-[#5FBF77]">{cRb}× faster</span> than Rattleboard and{' '}
                  <span className="font-mono font-semibold text-[#5FBF77]">{cOb}× faster</span> than OpenBoard
                </>
              )}
              {lRb && lOb && (
                <>
                  , lists all {report.count} tasks{' '}
                  <span className="font-mono font-semibold text-[#5FBF77]">{lRb}× faster</span> than Rattleboard and{' '}
                  <span className="font-mono font-semibold text-[#5FBF77]">{lOb}× faster</span> than OpenBoard
                </>
              )}
              {sRb && sOb && (
                <>
                  , and searches{' '}
                  <span className="font-mono font-semibold text-[#5FBF77]">{sRb}× faster</span> than Rattleboard and{' '}
                  <span className="font-mono font-semibold text-[#5FBF77]">{sOb}× faster</span> than OpenBoard
                </>
              )}
              .
            </p>
            <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
              {others.map((other) => (
                <div key={other.name} className="p-3 rounded-[2px] bg-[#151515] border border-[#282828] space-y-2">
                  <div className="text-[12px] font-semibold text-[#F2F2F2]">
                    vs {other.name} <span className="text-[11px] font-normal font-mono text-[#A4A4A4]">({other.impl})</span>
                  </div>
                  <div className="grid grid-cols-2 gap-2 text-[12px]">
                    {keySlices.map((s) => {
                      const ratio = formatSpeedup(
                        s.score ? s.score(bb) : null,
                        s.score ? s.score(other) : null,
                        s.direction === 'higher',
                      )
                      if (!ratio) return null
                      const faster = ratio.endsWith('faster')
                      return (
                        <div key={s.id} className="flex items-center justify-between bg-[#0A0A0A] px-2.5 py-1.5 rounded-[2px] border border-[#282828]">
                          <span className="text-[#A4A4A4] font-mono text-[11px]">{s.id}</span>
                          <span className={`font-mono font-semibold ${faster ? 'text-[#5FBF77]' : 'text-[#FF909E]'}`}>
                            {ratio}
                          </span>
                        </div>
                      )
                    })}
                  </div>
                </div>
              ))}
            </div>
          </div>
        )
      })()}

      {report.history && report.history.length > 0 && (
        <div className="space-y-2.5">
          <div className="flex items-center gap-2 text-[12px] font-semibold uppercase tracking-wider text-[#A4A4A4]">
            <History className="w-3.5 h-3.5 text-[#FF2438]" />
            Version Timeline ({report.history.length} runs · bench/history.jsonl)
          </div>
          <div className="rounded-[2px] border border-[#282828] overflow-x-auto bg-[#121212]">
            <table className="w-full text-left border-collapse text-[12px]">
              <thead>
                <tr className="border-b border-[#282828] bg-[#151515] text-[11px] font-semibold uppercase tracking-wider text-[#A4A4A4]">
                  <th className="py-2.5 px-4">Timestamp</th>
                  <th className="py-2.5 px-4">App</th>
                  <th className="py-2.5 px-4">Blood</th>
                  <th className="py-2.5 px-4">Commit</th>
                  <th className="py-2.5 px-4">N</th>
                  <th className="py-2.5 px-4">BB Create/s &uarr;</th>
                  <th className="py-2.5 px-4">BB List p50 &darr;</th>
                  <th className="py-2.5 px-4">BB Search p50 &darr;</th>
                  <th className="py-2.5 px-4">BB Claim+Rel p50 &darr;</th>
                  <th className="py-2.5 px-4">BB RSS &darr;</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-[#282828]">
                {report.history.map((run, idx) => {
                  const bb = run.results.find((x) => x.name === 'Bloody Board')
                  return (
                    <tr key={`${run.timestamp}-${idx}`} className="hover:bg-white/5 font-mono">
                      <td className="py-2 px-4 text-[#A4A4A4]">
                        {new Date(run.timestamp).toLocaleString()}
                      </td>
                      <td className="py-2 px-4 text-[#F2F2F2]">v{run.app_version}</td>
                      <td className="py-2 px-4 text-[#A4A4A4]">v{run.blood_version}</td>
                      <td className="py-2 px-4 text-[#A4A4A4]">{run.git_commit}</td>
                      <td className="py-2 px-4 text-[#A4A4A4]">{run.count}</td>
                      <td className="py-2 px-4 text-[#5FBF77]">
                        {bb?.create_per_sec != null ? `${bb.create_per_sec}/s` : '—'}
                      </td>
                      <td className="py-2 px-4 text-[#F2F2F2]">
                        {bb?.list ? `${bb.list.p50_ms} ms` : '—'}
                      </td>
                      <td className="py-2 px-4 text-[#F2F2F2]">
                        {bb?.search ? `${bb.search.p50_ms} ms` : '—'}
                      </td>
                      <td className="py-2 px-4 text-[#F2F2F2]">
                        {bb?.claim_release ? `${bb.claim_release.p50_ms} ms` : '—'}
                      </td>
                      <td className="py-2 px-4 text-[#F2F2F2]">
                        {bb?.peak_rss_mb != null ? `${bb.peak_rss_mb} MB` : '—'}
                      </td>
                    </tr>
                  )
                })}
              </tbody>
            </table>
          </div>
        </div>
      )}
    </div>
  )
}
