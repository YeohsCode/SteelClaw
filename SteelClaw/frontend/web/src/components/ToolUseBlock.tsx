import { useState } from 'react'
import { ChevronDown, ChevronRight, Wrench, Check, Loader2, AlertCircle } from 'lucide-react'

export interface ToolCall {
  tool: string
  input?: Record<string, unknown>
  output?: string
  status: 'running' | 'done' | 'error'
}

interface Props {
  call: ToolCall
}

export default function ToolUseBlock({ call }: Props) {
  const [expanded, setExpanded] = useState(false)

  const statusIcon =
    call.status === 'running' ? (
      <Loader2 size={14} className="animate-spin text-blue-400" />
    ) : call.status === 'error' ? (
      <AlertCircle size={14} className="text-red-400" />
    ) : (
      <Check size={14} className="text-emerald-400" />
    )

  return (
    <div className="rounded-lg border border-zinc-800 bg-zinc-900/60 my-2 overflow-hidden">
      <button
        type="button"
        onClick={() => setExpanded(!expanded)}
        className="w-full flex items-center gap-2 px-3 py-2 text-sm text-left hover:bg-zinc-800/50 transition-colors"
      >
        {expanded ? (
          <ChevronDown size={14} className="text-zinc-500 shrink-0" />
        ) : (
          <ChevronRight size={14} className="text-zinc-500 shrink-0" />
        )}
        <Wrench size={14} className="text-zinc-400 shrink-0" />
        <span className="text-zinc-300 font-medium truncate">{call.tool}</span>
        <span className="ml-auto shrink-0">{statusIcon}</span>
      </button>
      {expanded && (
        <div className="border-t border-zinc-800 px-3 py-2 space-y-2">
          {call.input != null && Object.keys(call.input).length > 0 && (
            <div>
              <div className="text-xs font-medium text-zinc-500 mb-1">Input</div>
              <pre className="text-xs text-zinc-400 bg-zinc-950 rounded p-2 overflow-x-auto whitespace-pre-wrap">
                {JSON.stringify(call.input, null, 2)}
              </pre>
            </div>
          )}
          {call.output != null && (
            <div>
              <div className="text-xs font-medium text-zinc-500 mb-1">Output</div>
              <pre className="text-xs text-zinc-400 bg-zinc-950 rounded p-2 overflow-x-auto whitespace-pre-wrap max-h-60 overflow-y-auto">
                {call.output}
              </pre>
            </div>
          )}
          {call.status === 'running' && !call.output && (
            <div className="text-xs text-zinc-500 italic">Running...</div>
          )}
        </div>
      )}
    </div>
  )
}
