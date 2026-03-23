import { apiFetch, getAccessToken } from './client'

export interface Conversation {
  id: string
  title: string | null
  model: string | null
  archived: boolean
  last_activity: string
  created_at: string
}

export interface Message {
  id: string
  conversation_id: string
  role: string
  content: string
  metadata: unknown
  created_at: string
}

export async function listConversations(): Promise<Conversation[]> {
  const resp = await apiFetch('/api/v1/chat/conversations')
  if (!resp.ok) throw new Error('Failed to load conversations')
  const data = (await resp.json()) as { conversations: Conversation[] }
  return data.conversations
}

export async function createConversation(title?: string, model?: string): Promise<Conversation> {
  const resp = await apiFetch('/api/v1/chat/conversations', {
    method: 'POST',
    body: JSON.stringify({ title, model }),
  })
  if (!resp.ok) throw new Error('Failed to create conversation')
  const data = (await resp.json()) as { conversation: Conversation }
  return data.conversation
}

export async function deleteConversation(id: string): Promise<void> {
  await apiFetch(`/api/v1/chat/conversations/${id}`, { method: 'DELETE' })
}

export async function getConversation(id: string): Promise<Conversation> {
  const resp = await apiFetch(`/api/v1/chat/conversations/${id}`)
  if (!resp.ok) throw new Error('Failed to load conversation')
  const data = (await resp.json()) as { conversation: Conversation }
  return data.conversation
}

export async function listConversationMessages(conversationId: string): Promise<Message[]> {
  const resp = await apiFetch(`/api/v1/chat/conversations/${conversationId}/messages`)
  if (!resp.ok) throw new Error('Failed to load messages')
  const data = (await resp.json()) as { messages: Message[] }
  return data.messages
}

export async function sendMessage(
  conversationId: string,
  content: string,
  attachments: string[] = [],
): Promise<{ message_id: string; stream_url: string }> {
  const resp = await apiFetch(`/api/v1/chat/conversations/${conversationId}/messages`, {
    method: 'POST',
    body: JSON.stringify({ content, attachments }),
  })
  if (!resp.ok) throw new Error('Failed to send message')
  return resp.json()
}

export async function uploadFile(
  conversationId: string,
  file: File,
): Promise<{ files: Array<{ id: string; name: string; size: number }> }> {
  const formData = new FormData()
  formData.append('file', file)
  const headers: Record<string, string> = {}
  const token = getAccessToken()
  if (token) headers['Authorization'] = `Bearer ${token}`
  const resp = await fetch(`/api/v1/chat/conversations/${conversationId}/upload`, {
    method: 'POST',
    headers,
    body: formData,
  })
  if (!resp.ok) throw new Error('Upload failed')
  return resp.json()
}

/** Split buffer into complete SSE frames (Axum: `event:` + `data:` + blank line). */
function splitSseFrames(buffer: string): { frames: string[]; rest: string } {
  const frames: string[] = []
  let rest = buffer
  while (rest.length > 0) {
    const rn = rest.indexOf('\r\n\r\n')
    const n = rest.indexOf('\n\n')
    let cut: number
    let skip: number
    if (rn === -1 && n === -1) break
    if (rn === -1 || (n !== -1 && n < rn)) {
      cut = n
      skip = 2
    } else {
      cut = rn
      skip = 4
    }
    frames.push(rest.slice(0, cut))
    rest = rest.slice(cut + skip)
  }
  return { frames, rest }
}

function parseSseFrame(frame: string): { event: string; data: string } | null {
  let eventType = 'message'
  const dataLines: string[] = []
  for (const line of frame.split(/\r?\n/)) {
    if (line.startsWith('event:')) {
      eventType = line.slice(6).trim()
    } else if (line.startsWith('data:')) {
      dataLines.push(line.slice(5).replace(/^\s/, ''))
    }
  }
  const dataStr = dataLines.join('\n')
  if (!dataStr) return null
  return { event: eventType, data: dataStr }
}

export interface ToolUseEvent {
  tool: string
  input?: Record<string, unknown>
  status: string
}

export interface ToolResultEvent {
  tool: string
  output: string
}

export interface StreamSubscription {
  close: () => void
}

export function subscribeToStream(
  conversationId: string,
  onDelta: (delta: string) => void,
  onDone: () => void,
  onError: (msg: string) => void,
  onFullContent?: (content: string) => void,
  onToolUse?: (event: ToolUseEvent) => void,
  onToolResult?: (event: ToolResultEvent) => void,
): StreamSubscription {
  const token = getAccessToken()
  const url = `/api/v1/chat/conversations/${conversationId}/stream`
  const controller = new AbortController()

  if (!token) {
    onError('Not authenticated')
    return { close: () => {} }
  }

  void fetch(url, {
    headers: { Authorization: `Bearer ${token}` },
    signal: controller.signal,
  })
    .then(async (resp) => {
      if (!resp.ok || !resp.body) {
        onError('Stream connection failed')
        return
      }
      const reader = resp.body.getReader()
      const decoder = new TextDecoder()
      let buffer = ''

      const handleEvent = (eventType: string, dataStr: string): boolean => {
        let parsed: Record<string, unknown>
        try {
          parsed = JSON.parse(dataStr) as Record<string, unknown>
        } catch {
          return false
        }
        switch (eventType) {
          case 'content_delta':
            if (typeof parsed.delta === 'string') onDelta(parsed.delta)
            return false
          case 'content_done':
            if (typeof parsed.content === 'string' && onFullContent) {
              onFullContent(parsed.content)
            }
            return false
          case 'tool_use':
            if (onToolUse && typeof parsed.tool === 'string') {
              onToolUse({
                tool: parsed.tool,
                input: parsed.input as Record<string, unknown> | undefined,
                status: typeof parsed.status === 'string' ? parsed.status : 'running',
              })
            }
            return false
          case 'tool_result':
            if (onToolResult && typeof parsed.tool === 'string') {
              onToolResult({
                tool: parsed.tool,
                output: typeof parsed.output === 'string' ? parsed.output : JSON.stringify(parsed.output),
              })
            }
            return false
          case 'error':
            onError(typeof parsed.message === 'string' ? parsed.message : 'Stream error')
            return true
          case 'done':
            onDone()
            return true
          default:
            return false
        }
      }

      while (true) {
        const { done, value } = await reader.read()
        if (done) break
        buffer += decoder.decode(value, { stream: true })
        const { frames, rest } = splitSseFrames(buffer)
        buffer = rest
        for (const raw of frames) {
          const parsed = parseSseFrame(raw)
          if (!parsed) continue
          const stop = handleEvent(parsed.event, parsed.data)
          if (stop) return
        }
      }
      onDone()
    })
    .catch((e: Error) => {
      if (e.name !== 'AbortError') {
        onError(e.message || 'Stream failed')
      }
    })

  return { close: () => controller.abort() }
}
