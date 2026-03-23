import { useCallback, useEffect, useState } from 'react'
import type { LucideIcon } from 'lucide-react'
import { Settings, User, Brain, BarChart3, LogOut } from 'lucide-react'
import { getMe, logout, type UserQuota } from '../api/auth'
import { getSettings, updateSettings } from '../api/settings'
import { useAuthStore } from '../stores/auth'

const MODEL_OPTIONS = [
  'gpt-4o',
  'gpt-4o-mini',
  'claude-sonnet-4',
  'gemini-2.5-pro',
  'o1',
  'o1-mini',
] as const

function Section({
  icon: Icon,
  title,
  children,
}: {
  icon: LucideIcon
  title: string
  children: React.ReactNode
}) {
  return (
    <section className="rounded-xl border border-zinc-800 bg-zinc-900 overflow-hidden">
      <div className="flex items-center gap-2 px-4 py-3 border-b border-zinc-800">
        <Icon size={18} className="text-zinc-400 shrink-0" />
        <h2 className="text-sm font-semibold text-zinc-100">{title}</h2>
      </div>
      <div className="p-4">{children}</div>
    </section>
  )
}

export default function SettingsPage() {
  const user = useAuthStore((s) => s.user)
  const clearUser = useAuthStore((s) => s.clearUser)

  const [quota, setQuota] = useState<UserQuota | null>(null)
  const [quotaLoading, setQuotaLoading] = useState(true)
  const [defaultModel, setDefaultModel] = useState('gpt-4o')
  const [settingsLoading, setSettingsLoading] = useState(true)
  const [modelSaving, setModelSaving] = useState(false)
  const [modelError, setModelError] = useState<string | null>(null)

  useEffect(() => {
    let cancelled = false
    setQuotaLoading(true)
    getMe()
      .then((data) => {
        if (!cancelled) setQuota(data.quota)
      })
      .catch(() => {
        if (!cancelled) setQuota(null)
      })
      .finally(() => {
        if (!cancelled) setQuotaLoading(false)
      })
    return () => {
      cancelled = true
    }
  }, [])

  useEffect(() => {
    let cancelled = false
    setSettingsLoading(true)
    getSettings()
      .then((s) => {
        if (!cancelled && s.default_model) setDefaultModel(s.default_model)
      })
      .catch(console.error)
      .finally(() => {
        if (!cancelled) setSettingsLoading(false)
      })
    return () => {
      cancelled = true
    }
  }, [])

  const onModelChange = async (value: string) => {
    setDefaultModel(value)
    setModelError(null)
    setModelSaving(true)
    try {
      await updateSettings({ default_model: value })
    } catch (e) {
      setModelError(e instanceof Error ? e.message : 'Failed to save model')
    } finally {
      setModelSaving(false)
    }
  }

  const handleLogout = useCallback(async () => {
    await logout()
    clearUser()
  }, [clearUser])

  const used = quota?.monthly_tokens_used ?? 0
  const limit = Math.max(quota?.monthly_token_limit ?? 1, 1)
  const pct = Math.min(100, (used / limit) * 100)
  const resetLabel = quota?.token_reset_at
    ? new Date(quota.token_reset_at).toLocaleString()
    : null

  return (
    <div className="min-h-screen min-h-[100dvh] bg-zinc-950 text-zinc-100">
      <div className="max-w-2xl mx-auto px-4 py-10 pb-16">
        <header className="flex items-center gap-3 mb-8">
          <div className="flex h-11 w-11 items-center justify-center rounded-xl bg-zinc-900 border border-zinc-800">
            <Settings size={22} className="text-zinc-300" />
          </div>
          <div>
            <h1 className="text-xl font-semibold text-white tracking-tight">Settings</h1>
            <p className="text-sm text-zinc-500">Account and preferences</p>
          </div>
        </header>

        <div className="space-y-4">
          <Section icon={User} title="Profile">
            <div className="space-y-3">
              <div>
                <label className="text-xs font-medium text-zinc-500 uppercase tracking-wide">
                  Display name
                </label>
                <input
                  readOnly
                  value={user?.display_name ?? '—'}
                  className="mt-1 w-full bg-zinc-950 border border-zinc-800 rounded-lg px-3 py-2 text-sm text-zinc-300 cursor-not-allowed"
                />
              </div>
              <div>
                <label className="text-xs font-medium text-zinc-500 uppercase tracking-wide">Email</label>
                <input
                  readOnly
                  value={user?.email ?? '—'}
                  className="mt-1 w-full bg-zinc-950 border border-zinc-800 rounded-lg px-3 py-2 text-sm text-zinc-300 cursor-not-allowed"
                />
              </div>
            </div>
          </Section>

          <Section icon={Brain} title="Model">
            {modelError ? (
              <p className="text-sm text-red-400 mb-3">{modelError}</p>
            ) : null}
            <label className="text-xs font-medium text-zinc-500 uppercase tracking-wide block mb-2">
              Default model
            </label>
            <select
              value={defaultModel}
              disabled={settingsLoading || modelSaving}
              onChange={(e) => void onModelChange(e.target.value)}
              className="w-full bg-zinc-950 border border-zinc-800 rounded-lg px-3 py-2.5 text-sm text-zinc-200 focus:outline-none focus:ring-2 focus:ring-zinc-600 disabled:opacity-50"
            >
              {MODEL_OPTIONS.map((m) => (
                <option key={m} value={m}>
                  {m}
                </option>
              ))}
              {!(MODEL_OPTIONS as readonly string[]).includes(defaultModel) ? (
                <option value={defaultModel}>{defaultModel}</option>
              ) : null}
            </select>
            {modelSaving ? <p className="text-xs text-zinc-500 mt-2">Saving…</p> : null}
          </Section>

          <Section icon={BarChart3} title="Quota">
            {quotaLoading ? (
              <p className="text-sm text-zinc-500">Loading usage…</p>
            ) : quota ? (
              <>
                <div className="flex justify-between text-sm mb-2">
                  <span className="text-zinc-400">Monthly tokens</span>
                  <span className="text-zinc-200 tabular-nums">
                    {used.toLocaleString()} / {limit.toLocaleString()}
                  </span>
                </div>
                <div className="h-2 rounded-full bg-zinc-800 overflow-hidden border border-zinc-800">
                  <div
                    className="h-full rounded-full bg-emerald-600/90 transition-[width] duration-300"
                    style={{ width: `${pct}%` }}
                  />
                </div>
                {quota.plan ? (
                  <p className="text-xs text-zinc-500 mt-2">Plan: {quota.plan}</p>
                ) : null}
                {resetLabel ? (
                  <p className="text-xs text-zinc-500 mt-1">Resets: {resetLabel}</p>
                ) : null}
              </>
            ) : (
              <p className="text-sm text-zinc-500">Usage data unavailable.</p>
            )}
          </Section>

          <Section icon={LogOut} title="Danger zone">
            <p className="text-sm text-zinc-500 mb-3">
              Sign out on this device. You will need to log in again to use SteelClaw.
            </p>
            <button
              type="button"
              onClick={() => void handleLogout()}
              className="inline-flex items-center gap-2 rounded-lg border border-red-900/50 bg-red-950/40 hover:bg-red-950/70 text-red-300 px-4 py-2.5 text-sm font-medium transition-colors"
            >
              <LogOut size={16} />
              Log out
            </button>
          </Section>
        </div>
      </div>
    </div>
  )
}
