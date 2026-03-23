import { create } from 'zustand'
import type { Conversation, Message } from '../api/chat'
import type { ToolCall } from '../components/ToolUseBlock'

interface ChatState {
  conversations: Conversation[]
  activeConversationId: string | null
  messages: Message[]
  streamingContent: string
  streamingToolCalls: ToolCall[]
  isStreaming: boolean
  setConversations: (convs: Conversation[]) => void
  setActiveConversation: (id: string | null) => void
  setMessages: (msgs: Message[]) => void
  addMessage: (msg: Message) => void
  appendStreamDelta: (delta: string) => void
  replaceStreamingContent: (content: string) => void
  addToolCall: (call: ToolCall) => void
  updateLastToolCall: (update: Partial<ToolCall>) => void
  setStreaming: (v: boolean) => void
  clearStream: () => void
}

export const useChatStore = create<ChatState>((set) => ({
  conversations: [],
  activeConversationId: null,
  messages: [],
  streamingContent: '',
  streamingToolCalls: [],
  isStreaming: false,
  setConversations: (conversations) => set({ conversations }),
  setActiveConversation: (id) =>
    set({ activeConversationId: id, messages: [], streamingContent: '', streamingToolCalls: [], isStreaming: false }),
  setMessages: (messages) => set({ messages }),
  addMessage: (msg) => set((s) => ({ messages: [...s.messages, msg] })),
  appendStreamDelta: (delta) => set((s) => ({ streamingContent: s.streamingContent + delta })),
  replaceStreamingContent: (content) => set({ streamingContent: content }),
  addToolCall: (call) => set((s) => ({ streamingToolCalls: [...s.streamingToolCalls, call] })),
  updateLastToolCall: (update) =>
    set((s) => {
      const calls = [...s.streamingToolCalls]
      if (calls.length > 0) {
        calls[calls.length - 1] = { ...calls[calls.length - 1], ...update }
      }
      return { streamingToolCalls: calls }
    }),
  setStreaming: (isStreaming) => set({ isStreaming }),
  clearStream: () => set({ streamingContent: '', streamingToolCalls: [], isStreaming: false }),
}))
