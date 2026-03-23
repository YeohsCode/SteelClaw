import { useEffect, useRef } from 'react'
import type { Message } from '../api/chat'
import type { ToolCall } from './ToolUseBlock'
import MessageBubble from './MessageBubble'

interface Props {
  messages: Message[]
  streamingContent: string
  streamingToolCalls: ToolCall[]
  isStreaming: boolean
}

export default function MessageList({ messages, streamingContent, streamingToolCalls, isStreaming }: Props) {
  const endRef = useRef<HTMLDivElement>(null)

  useEffect(() => {
    endRef.current?.scrollIntoView({ behavior: 'smooth' })
  }, [messages, streamingContent, isStreaming])

  return (
    <div className="flex-1 overflow-y-auto min-h-0">
      <div className="max-w-3xl mx-auto py-8 px-4 space-y-6">
        {messages.map((msg) => (
          <MessageBubble
            key={msg.id}
            role={msg.role}
            content={msg.content}
            toolCalls={parseToolCalls(msg.metadata)}
          />
        ))}
        {isStreaming && (streamingContent || streamingToolCalls.length > 0) ? (
          <MessageBubble
            role="assistant"
            content={streamingContent}
            isStreaming
            toolCalls={streamingToolCalls}
          />
        ) : null}
        {isStreaming && !streamingContent && streamingToolCalls.length === 0 ? (
          <div className="flex gap-3">
            <div className="w-8 h-8 rounded-full bg-emerald-600 flex items-center justify-center text-xs font-bold shrink-0">
              AI
            </div>
            <div className="flex items-center gap-1 text-zinc-500">
              <span className="animate-pulse">Thinking</span>
              <span className="animate-bounce" style={{ animationDelay: '0.1s' }}>.</span>
              <span className="animate-bounce" style={{ animationDelay: '0.2s' }}>.</span>
              <span className="animate-bounce" style={{ animationDelay: '0.3s' }}>.</span>
            </div>
          </div>
        ) : null}
        <div ref={endRef} />
      </div>
    </div>
  )
}

function parseToolCalls(metadata: unknown): ToolCall[] | undefined {
  if (!metadata || typeof metadata !== 'object') return undefined
  const m = metadata as Record<string, unknown>
  if (Array.isArray(m.tool_calls)) {
    return (m.tool_calls as ToolCall[]).filter((c) => c && typeof c.tool === 'string')
  }
  return undefined
}
