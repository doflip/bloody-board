import {
  AlertCircle,
  Bug,
  CheckCircle2,
  Circle,
  CircleDot,
  Sparkles,
  TrendingUp,
  CheckSquare,
  SignalHigh,
  SignalMedium,
  SignalLow,
} from 'lucide-react'

export function TaskTypeIcon({ kind }: { kind: string }) {
  switch (kind) {
    case 'bug':
      return <Bug className="w-3.5 h-3.5 text-[#FF909E] shrink-0" />
    case 'feature':
      return <Sparkles className="w-3.5 h-3.5 text-[#64C4D8] shrink-0" />
    case 'improvement':
      return <TrendingUp className="w-3.5 h-3.5 text-[#7AD092] shrink-0" />
    default:
      return <CheckSquare className="w-3.5 h-3.5 text-[#C6C6C6] shrink-0" />
  }
}

export function LaneStatusIcon({ status }: { status: string }) {
  switch (status) {
    case 'doing':
      return <CircleDot className="w-3.5 h-3.5 text-[#F0A33A] shrink-0" />
    case 'done':
      return <CheckCircle2 className="w-3.5 h-3.5 text-[#5FBF77] shrink-0" />
    default:
      return <Circle className="w-3.5 h-3.5 text-[#A4A4A4] shrink-0" />
  }
}

export function PriorityBadge({ priority }: { priority: string }) {
  if (!priority || priority === 'none') return null
  switch (priority) {
    case 'urgent':
      return (
        <span className="inline-flex items-center gap-1 px-1.5 h-[22px] rounded-[2px] bg-[#2B1216] border border-[#C8485A] text-[#FF8F9C] text-[11px] font-medium">
          <AlertCircle className="w-3 h-3" /> Urgent
        </span>
      )
    case 'high':
      return (
        <span className="inline-flex items-center gap-1 px-1.5 h-[22px] rounded-[2px] bg-[#2A2A2A] border border-[#454545] text-[#FF9A4D] text-[11px]">
          <SignalHigh className="w-3 h-3" /> High
        </span>
      )
    case 'medium':
      return (
        <span className="inline-flex items-center gap-1 px-1.5 h-[22px] rounded-[2px] bg-[#2A2A2A] border border-[#454545] text-[#E8C24A] text-[11px]">
          <SignalMedium className="w-3 h-3" /> Medium
        </span>
      )
    default:
      return (
        <span className="inline-flex items-center gap-1 px-1.5 h-[22px] rounded-[2px] bg-[#2A2A2A] border border-[#454545] text-[#9A9A9A] text-[11px]">
          <SignalLow className="w-3 h-3" /> Low
        </span>
      )
  }
}
