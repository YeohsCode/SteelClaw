import { create } from 'zustand'

type Page = 'chat' | 'memory' | 'settings'

interface UiState {
  currentPage: Page
  sidebarCollapsed: boolean
  setPage: (page: Page) => void
  toggleSidebar: () => void
}

export const useUiStore = create<UiState>((set) => ({
  currentPage: 'chat',
  sidebarCollapsed: false,
  setPage: (currentPage) => set({ currentPage }),
  toggleSidebar: () => set((s) => ({ sidebarCollapsed: !s.sidebarCollapsed })),
}))
