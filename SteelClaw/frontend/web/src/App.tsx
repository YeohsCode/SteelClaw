import { useAuthStore } from './stores/auth'
import { useUiStore } from './stores/ui'
import LoginPage from './pages/LoginPage'
import ChatPage from './pages/ChatPage'
import MemoryPage from './pages/MemoryPage'
import SettingsPage from './pages/SettingsPage'

export default function App() {
  const isAuthenticated = useAuthStore((s) => s.isAuthenticated)
  const currentPage = useUiStore((s) => s.currentPage)

  if (!isAuthenticated) return <LoginPage />

  switch (currentPage) {
    case 'memory':
      return <MemoryPage />
    case 'settings':
      return <SettingsPage />
    default:
      return <ChatPage />
  }
}
