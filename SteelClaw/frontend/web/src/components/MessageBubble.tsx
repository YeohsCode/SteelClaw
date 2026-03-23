import ReactMarkdown from 'react-markdown'
import remarkGfm from 'remark-gfm'
import { Prism as SyntaxHighlighter } from 'react-syntax-highlighter'
import { oneDark } from 'react-syntax-highlighter/dist/esm/styles/prism'
import type { Components } from 'react-markdown'
import { User, Bot } from 'lucide-react'
import ToolUseBlock, { type ToolCall } from './ToolUseBlock'

interface Props {
  role: string
  content: string
  isStreaming?: boolean
  toolCalls?: ToolCall[]
}

export default function MessageBubble({ role, content, isStreaming, toolCalls }: Props) {
  const isUser = role === 'user'

  const components: Components = {
    code({ className, children, ...props }) {
      const match = /language-(\w+)/.exec(className || '')
      const inline = !match
      return inline ? (
        <code className="bg-zinc-800 px-1.5 py-0.5 rounded text-sm" {...props}>
          {children}
        </code>
      ) : (
        <SyntaxHighlighter
          style={oneDark}
          language={match[1]}
          PreTag="div"
          customStyle={{ margin: 0, borderRadius: '0.5rem', fontSize: '0.8125rem' }}
        >
          {String(children).replace(/\n$/, '')}
        </SyntaxHighlighter>
      )
    },
  }

  return (
    <div className="flex gap-3">
      <div
        className={`w-8 h-8 rounded-full flex items-center justify-center shrink-0 ${
          isUser ? 'bg-blue-600' : 'bg-emerald-600'
        }`}
      >
        {isUser ? <User size={14} className="text-white" /> : <Bot size={14} className="text-white" />}
      </div>
      <div className="flex-1 min-w-0">
        <div className="text-xs text-zinc-500 mb-1 font-medium">{isUser ? 'You' : 'Assistant'}</div>
        {toolCalls && toolCalls.length > 0 && (
          <div className="mb-2">
            {toolCalls.map((call, i) => (
              <ToolUseBlock key={`${call.tool}-${i}`} call={call} />
            ))}
          </div>
        )}
        <div className="prose prose-invert prose-sm max-w-none prose-pre:bg-zinc-900 prose-pre:border prose-pre:border-zinc-800 prose-code:text-emerald-400 prose-code:before:content-none prose-code:after:content-none">
          <ReactMarkdown remarkPlugins={[remarkGfm]} components={components}>
            {content}
          </ReactMarkdown>
          {isStreaming ? (
            <span className="inline-block w-2 h-4 bg-emerald-400 animate-pulse ml-0.5 align-middle" />
          ) : null}
        </div>
      </div>
    </div>
  )
}
