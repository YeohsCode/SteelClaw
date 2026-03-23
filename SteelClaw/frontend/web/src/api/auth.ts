import { apiFetch, setAccessToken } from './client'

export interface User {
  id: string
  email: string
  display_name: string
  role: string
}

/** Matches `UserQuota` from the API `/api/v1/auth/me` response. */
export interface UserQuota {
  monthly_token_limit: number
  monthly_tokens_used: number
  token_reset_at: string
  plan?: string
}

export interface AuthResponse {
  user: User
  tokens: { access_token: string; refresh_token: string; expires_in: number }
}

async function readErrorMessage(resp: Response, fallback: string): Promise<string> {
  const text = await resp.text()
  try {
    const j = JSON.parse(text) as { error?: { message?: string } }
    return j.error?.message ?? fallback
  } catch {
    return text || fallback
  }
}

export async function register(
  email: string,
  password: string,
  displayName: string,
): Promise<AuthResponse> {
  const resp = await apiFetch('/api/v1/auth/register', {
    method: 'POST',
    body: JSON.stringify({ email, password, display_name: displayName }),
  })
  if (!resp.ok) throw new Error(await readErrorMessage(resp, 'Registration failed'))
  const data = (await resp.json()) as AuthResponse
  setAccessToken(data.tokens.access_token)
  return data
}

export async function login(email: string, password: string): Promise<AuthResponse> {
  const resp = await apiFetch('/api/v1/auth/login', {
    method: 'POST',
    body: JSON.stringify({ email, password }),
  })
  if (!resp.ok) throw new Error(await readErrorMessage(resp, 'Login failed'))
  const data = (await resp.json()) as AuthResponse
  setAccessToken(data.tokens.access_token)
  return data
}

export async function getMe(): Promise<{ user: User; quota: UserQuota | null }> {
  const resp = await apiFetch('/api/v1/auth/me')
  if (!resp.ok) throw new Error('Not authenticated')
  return resp.json()
}

export async function logout(): Promise<void> {
  await apiFetch('/api/v1/auth/logout', { method: 'DELETE' })
  setAccessToken(null)
}
