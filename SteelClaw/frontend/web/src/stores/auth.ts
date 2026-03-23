import { create } from 'zustand'
import type { User } from '../api/auth'
import { setAccessToken } from '../api/client'

interface AuthState {
  user: User | null
  isAuthenticated: boolean
  setUser: (user: User, token: string) => void
  clearUser: () => void
}

export const useAuthStore = create<AuthState>((set) => ({
  user: null,
  isAuthenticated: false,
  setUser: (user, token) => {
    setAccessToken(token)
    set({ user, isAuthenticated: true })
  },
  clearUser: () => {
    setAccessToken(null)
    set({ user: null, isAuthenticated: false })
  },
}))
