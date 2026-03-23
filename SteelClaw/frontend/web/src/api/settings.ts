import { apiFetch } from './client'

export interface UserSettings {
  default_model: string
  theme: string
  language: string
}

export async function getSettings(): Promise<UserSettings> {
  const resp = await apiFetch('/api/v1/settings')
  if (!resp.ok) return { default_model: 'gpt-4o', theme: 'dark', language: 'en' }
  const data = (await resp.json()) as { settings?: UserSettings; data?: UserSettings }
  return data.settings ?? data.data ?? { default_model: 'gpt-4o', theme: 'dark', language: 'en' }
}

export async function updateSettings(settings: Partial<UserSettings>): Promise<void> {
  const resp = await apiFetch('/api/v1/settings', {
    method: 'PATCH',
    body: JSON.stringify(settings),
  })
  if (!resp.ok) throw new Error('Failed to update settings')
}
