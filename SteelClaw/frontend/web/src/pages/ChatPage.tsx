import { useEffect, useRef } from 'react'
import {
  listConversations,
  createConversation,
  sendMessage,
  subscribeToStream,
  uploadFile,
  listConversationMessages,
} from '../api/chat'
import { logout } from '../api/auth'
import { useAuthStore } from '../stores/auth'
import { useChatStore } from '../stores/chat'
import ChatSidebar from '../components/ChatSidebar'
import MessageList from '../components/MessageList'
import ChatInput from '../components/ChatInput'

export default function ChatPage() {
  const user = useAuthStore((s) => s.user)
  const clearUser = useAuthStore((s) => s.clearUser)
  const {
    conversations,
    activeConversationId,
    setConversations,
    setActiveConversation,
    messages,
    setMessages,
    addMessage,
    appendStreamDelta,
    replaceStreamingContent,
    addToolCall,
    updateLastToolCall,
    setStreaming,
    isStreaming,
    clearStream,
    streamingContent,
    streamingToolCalls,
  } = useChatStore()
  const streamRef = useRef<{ close: () => void } | null>(null)

  useEffect(() => {
    listConversations().then(setConversations).catch(console.error)
  }, [setConversations])

  const handleNewChat = async () => {
    const conv = await createConversation('New Chat', 'gpt-4o')
    const prev = useChatStore.getState().conversations
    setConversations([conv, ...prev])
    setActiveConversation(conv.id)
  }

  const handleSelectConversation = async (id: string) => {
    setActiveConversation(id)
    try {
      const msgs = await listConversationMessages(id)
      setMessages(msgs)
    } catch (e) {
      console.error(e)
      setMessages([])
    }
  }

  const handleSend = async (content: string, files: File[]) => {
    if (!activeConversationId || isStreaming) return

    streamRef.current?.close()
    streamRef.current = null

    const attachmentIds: string[] = []
    for (const file of files) {
      try {
        const result = await uploadFile(activeConversationId, file)
        attachmentIds.push(...result.files.map((f) => f.id))
      } catch (e) {
        console.error('Upload failed:', e)
      }
    }

    addMessage({
      id: crypto.randomUUID(),
      conversation_id: activeConversationId,
      role: 'user',
      content,
      metadata: attachmentIds.length > 0 ? { attachments: attachmentIds } : {},
      created_at: new Date().toISOString(),
    })

    clearStream()
    setStreaming(true)

    try {
      await sendMessage(activeConversationId, content, attachmentIds)

      streamRef.current = subscribeToStream(
        activeConversationId,
        (delta) => appendStreamDelta(delta),
        () => {
          const state = useChatStore.getState()
          if (state.streamingContent) {
            addMessage({
              id: crypto.randomUUID(),
              conversation_id: activeConversationId!,
              role: 'assistant',
              content: state.streamingContent,
              metadata: state.streamingToolCalls.length > 0
                ? { tool_calls: state.streamingToolCalls }
                : {},
              created_at: new Date().toISOString(),
            })
          }
          clearStream()
          streamRef.current = null
        },
        (err) => {
          console.error('Stream error:', err)
          clearStream()
          streamRef.current = null
        },
        (full) => replaceStreamingContent(full),
        (toolUse) => {
          addToolCall({
            tool: toolUse.tool,
            input: toolUse.input,
            status: toolUse.status === 'done' ? 'done' : 'running',
          })
        },
        (toolResult) => {
          updateLastToolCall({
            output: toolResult.output,
            status: 'done',
          })
        },
      )
    } catch (e) {
      console.error('Send failed:', e)
      clearStream()
      streamRef.current = null
    }
  }

  const handleLogout = async () => {
    streamRef.current?.close()
    streamRef.current = null
    await logout()
    clearUser()
  }

  useEffect(() => {
    return () => {
      streamRef.current?.close()
    }
  }, [])

  return (
    <div className="h-screen flex bg-zinc-950 text-white">
      <ChatSidebar
        conversations={conversations}
        activeId={activeConversationId}
        onSelect={handleSelectConversation}
        onNewChat={handleNewChat}
        user={user}
        onLogout={handleLogout}
      />
      <main className="flex-1 flex flex-col min-w-0">
        {activeConversationId ? (
          <>
            <MessageList
              messages={messages}
              streamingContent={streamingContent}
              streamingToolCalls={streamingToolCalls}
              isStreaming={isStreaming}
            />
            <ChatInput onSend={handleSend} disabled={isStreaming} />
          </>
        ) : (
          <div className="flex-1 flex items-center justify-center">
            <div className="text-center">
              <h2 className="text-2xl font-semibold text-zinc-300 mb-2">SteelClaw</h2>
              <p className="text-zinc-500">Select a conversation or start a new chat</p>
            </div>
          </div>
        )}
      </main>
    </div>
  )
}
