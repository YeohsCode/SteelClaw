import type { Conversation } from '../api/chat'
import type { User } from '../api/auth'
import { Plus, LogOut, MessageSquare, Trash2, Database, Settings } from 'lucide-react'
import { deleteConversation } from '../api/chat'
import { useChatStore } from '../stores/chat'
import { useUiStore } from '../stores/ui'

interface Props {
  conversations: Conversation[]
  activeId: string | null
  onSelect: (id: string) => void
  onNewChat: () => void
  user: User | null
  onLogout: () => void
}

export default function ChatSidebar({
  conversations,
  activeId,
  onSelect,
  onNewChat,
  user,
  onLogout,
}: Props) {
  const setConversations = useChatStore((s) => s.setConversations)
  const setActiveConversation = useChatStore((s) => s.setActiveConversation)
  const currentPage = useUiStore((s) => s.currentPage)
  const setPage = useUiStore((s) => s.setPage)

  const handleDelete = async (e: React.MouseEvent, id: string) => {
    e.stopPropagation()
    await deleteConversation(id)
    setConversations(conversations.filter((c) => c.id !== id))
    if (activeId === id) {
      setActiveConversation(null)
    }
  }

  return (
    <aside className="w-72 bg-zinc-900 border-r border-zinc-800 flex flex-col shrink-0">
      <div className="p-4">
        <button
          type="button"
          onClick={onNewChat}
          className="w-full flex items-center gap-2 bg-zinc-800 hover:bg-zinc-700 text-white rounded-lg px-4 py-2.5 transition-colors text-sm font-medium"
        >
          <Plus size={16} />
          New Chat
        </button>
      </div>
      <nav className="flex-1 overflow-y-auto px-2 space-y-0.5">
        {conversations.map((conv) => (
          <button
            key={conv.id}
            type="button"
            onClick={() => onSelect(conv.id)}
            className={`w-full flex items-center gap-2 px-3 py-2 rounded-lg text-sm transition-colors group ${
              activeId === conv.id
                ? 'bg-zinc-800 text-white'
                : 'text-zinc-400 hover:bg-zinc-800/50 hover:text-zinc-200'
            }`}
          >
            <MessageSquare size={14} className="shrink-0" />
            <span className="truncate flex-1 text-left">{conv.title || 'Untitled'}</span>
            <Trash2
              size={14}
              className="shrink-0 opacity-0 group-hover:opacity-100 text-zinc-500 hover:text-red-400 transition-opacity"
              onClick={(e) => void handleDelete(e, conv.id)}
            />
          </button>
        ))}
      </nav>
      <nav className="px-2 py-2 border-t border-zinc-800 space-y-0.5">
        {[
          { page: 'chat' as const, icon: MessageSquare, label: 'Chat' },
          { page: 'memory' as const, icon: Database, label: 'Memory' },
          { page: 'settings' as const, icon: Settings, label: 'Settings' },
        ].map(({ page, icon: Icon, label }) => (
          <button
            key={page}
            type="button"
            onClick={() => setPage(page)}
            className={`w-full flex items-center gap-2 px-3 py-2 rounded-lg text-sm transition-colors ${
              currentPage === page
                ? 'bg-zinc-800 text-white'
                : 'text-zinc-400 hover:bg-zinc-800/50 hover:text-zinc-200'
            }`}
          >
            <Icon size={14} />
            {label}
          </button>
        ))}
      </nav>
      <div className="p-4 border-t border-zinc-800">
        <div className="flex items-center justify-between gap-2">
          <div className="text-sm min-w-0">
            <div className="text-zinc-300 font-medium truncate">
              {user?.display_name || user?.email}
            </div>
            <div className="text-zinc-500 text-xs truncate">{user?.email}</div>
          </div>
          <button
            type="button"
            onClick={() => void onLogout()}
            className="text-zinc-500 hover:text-zinc-300 p-1.5 rounded-lg hover:bg-zinc-800 transition-colors shrink-0"
            aria-label="Log out"
          >
            <LogOut size={16} />
          </button>
        </div>
      </div>
    </aside>
  )
}
