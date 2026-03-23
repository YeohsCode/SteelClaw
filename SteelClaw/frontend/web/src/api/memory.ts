import { apiFetch } from './client'

export interface MemoryDocument {
  id: string
  path: string
  content: string
  content_preview?: string
  updated_at: string
  created_at: string
}

export interface SearchResult {
  document_id: string
  path: string
  chunk_content: string
  score: number
  search_type: string
}

export interface ListDocumentsParams {
  path_prefix?: string
  search?: string
  page?: number
  per_page?: number
}

function normalizeDocument(row: unknown): MemoryDocument {
  const o = row as Record<string, unknown>
  return {
    id: String(o.id ?? ''),
    path: String(o.path ?? ''),
    content: typeof o.content === 'string' ? o.content : '',
    content_preview: typeof o.content_preview === 'string' ? o.content_preview : undefined,
    updated_at: String(o.updated_at ?? ''),
    created_at: String(o.created_at ?? o.updated_at ?? ''),
  }
}

export async function listDocuments(params?: ListDocumentsParams): Promise<MemoryDocument[]> {
  const q = new URLSearchParams()
  if (params?.path_prefix != null && params.path_prefix !== '') {
    q.set('path_prefix', params.path_prefix)
  }
  if (params?.search != null && params.search !== '') {
    q.set('search', params.search)
  }
  if (params?.page != null) {
    q.set('page', String(params.page))
  }
  if (params?.per_page != null) {
    q.set('per_page', String(params.per_page))
  }
  const qs = q.toString()
  const path = qs ? `/api/v1/memory/documents?${qs}` : '/api/v1/memory/documents'
  const resp = await apiFetch(path)
  if (!resp.ok) throw new Error('Failed to list documents')
  const json = (await resp.json()) as { data: unknown[] }
  return (json.data ?? []).map(normalizeDocument)
}

export async function getDocument(id: string): Promise<MemoryDocument> {
  const resp = await apiFetch(`/api/v1/memory/documents/${encodeURIComponent(id)}`)
  if (!resp.ok) throw new Error('Failed to load document')
  const json = (await resp.json()) as
    | { document?: MemoryDocument; data?: MemoryDocument }
    | MemoryDocument
  if (json && typeof json === 'object' && 'document' in json && json.document) {
    return normalizeDocument(json.document)
  }
  if (json && typeof json === 'object' && 'data' in json && json.data) {
    return normalizeDocument(json.data)
  }
  return normalizeDocument(json)
}

export async function upsertDocument(
  path: string,
  content: string,
): Promise<MemoryDocument | undefined> {
  const resp = await apiFetch('/api/v1/memory/documents', {
    method: 'PUT',
    body: JSON.stringify({ path, content }),
  })
  if (!resp.ok) throw new Error('Failed to save document')
  const text = await resp.text()
  if (!text) return undefined
  try {
    const json = JSON.parse(text) as { document?: MemoryDocument; data?: MemoryDocument }
    if (json.document) return normalizeDocument(json.document)
    if (json.data) return normalizeDocument(json.data)
  } catch {
    /* empty or non-JSON body */
  }
  return undefined
}

export async function deleteDocument(id: string): Promise<void> {
  const resp = await apiFetch(`/api/v1/memory/documents/${encodeURIComponent(id)}`, {
    method: 'DELETE',
  })
  if (!resp.ok) throw new Error('Failed to delete document')
}

export interface SearchMemoryBody {
  query: string
  limit?: number
  search_type?: string
}

export async function searchMemory(body: SearchMemoryBody): Promise<SearchResult[]> {
  const resp = await apiFetch('/api/v1/memory/search', {
    method: 'POST',
    body: JSON.stringify({
      query: body.query,
      limit: body.limit ?? 10,
      search_type: body.search_type ?? 'hybrid',
    }),
  })
  if (!resp.ok) throw new Error('Search failed')
  const json = (await resp.json()) as { data: SearchResult[] }
  return json.data ?? []
}
