import { useState, useRef, useCallback, useEffect } from 'react'
import { Send, Paperclip, X, FileText } from 'lucide-react'

interface Props {
  onSend: (content: string, files: File[]) => void
  disabled: boolean
}

export default function ChatInput({ onSend, disabled }: Props) {
  const [content, setContent] = useState('')
  const [files, setFiles] = useState<File[]>([])
  const fileInputRef = useRef<HTMLInputElement>(null)
  const textareaRef = useRef<HTMLTextAreaElement>(null)

  const autoResize = useCallback(() => {
    const el = textareaRef.current
    if (!el) return
    el.style.height = 'auto'
    el.style.height = `${Math.min(el.scrollHeight, 200)}px`
  }, [])

  useEffect(() => {
    autoResize()
  }, [content, autoResize])

  const handleSubmit = () => {
    if (!content.trim() && files.length === 0) return
    onSend(content.trim(), files)
    setContent('')
    setFiles([])
  }

  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault()
      handleSubmit()
    }
  }

  const handleFileChange = (e: React.ChangeEvent<HTMLInputElement>) => {
    if (e.target.files) {
      setFiles((prev) => [...prev, ...Array.from(e.target.files!)])
    }
    e.target.value = ''
  }

  const removeFile = (idx: number) => {
    setFiles((prev) => prev.filter((_, i) => i !== idx))
  }

  const handleDrop = useCallback((e: React.DragEvent) => {
    e.preventDefault()
    if (e.dataTransfer.files) {
      setFiles((prev) => [...prev, ...Array.from(e.dataTransfer.files)])
    }
  }, [])

  const formatFileSize = (bytes: number): string => {
    if (bytes < 1024) return `${bytes} B`
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`
  }

  return (
    <div className="border-t border-zinc-800 p-4 shrink-0">
      <div className="max-w-3xl mx-auto">
        {files.length > 0 ? (
          <div className="flex flex-wrap gap-2 mb-3">
            {files.map((f, i) => (
              <div
                key={`${f.name}-${i}`}
                className="flex items-center gap-2 bg-zinc-800 rounded-lg px-3 py-1.5 text-sm"
              >
                <FileText size={14} className="text-zinc-400 shrink-0" />
                <span className="text-zinc-300 truncate max-w-[200px]">{f.name}</span>
                <span className="text-zinc-500 text-xs">{formatFileSize(f.size)}</span>
                <button
                  type="button"
                  onClick={() => removeFile(i)}
                  className="text-zinc-500 hover:text-zinc-300"
                  aria-label={`Remove ${f.name}`}
                >
                  <X size={14} />
                </button>
              </div>
            ))}
          </div>
        ) : null}
        <div
          className="flex items-end gap-2 bg-zinc-900 border border-zinc-800 rounded-2xl px-4 py-3"
          onDragOver={(e) => e.preventDefault()}
          onDrop={handleDrop}
        >
          <button
            type="button"
            onClick={() => fileInputRef.current?.click()}
            className="text-zinc-500 hover:text-zinc-300 p-1 transition-colors shrink-0"
            title="Attach file"
          >
            <Paperclip size={18} />
          </button>
          <input ref={fileInputRef} type="file" multiple className="hidden" onChange={handleFileChange} />
          <textarea
            ref={textareaRef}
            value={content}
            onChange={(e) => setContent(e.target.value)}
            onKeyDown={handleKeyDown}
            placeholder="Send a message..."
            rows={1}
            className="flex-1 bg-transparent text-white placeholder-zinc-500 resize-none focus:outline-none text-sm leading-6"
            style={{ minHeight: '24px', maxHeight: '200px' }}
            disabled={disabled}
          />
          <button
            type="button"
            onClick={handleSubmit}
            disabled={disabled || (!content.trim() && files.length === 0)}
            className="text-zinc-500 hover:text-white disabled:text-zinc-700 p-1 transition-colors shrink-0"
            aria-label="Send"
          >
            <Send size={18} />
          </button>
        </div>
        <p className="text-xs text-zinc-600 text-center mt-2">
          Press Enter to send, Shift+Enter for new line
        </p>
      </div>
    </div>
  )
}
