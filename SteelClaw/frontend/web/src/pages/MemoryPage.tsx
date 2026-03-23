import { useCallback, useEffect, useState } from 'react'
import ReactMarkdown from 'react-markdown'
import remarkGfm from 'remark-gfm'
import { Search, Plus, Trash2, Save, Edit3, FileText, X } from 'lucide-react'
import {
  listDocuments,
  getDocument,
  upsertDocument,
  deleteDocument,
  searchMemory,
  type MemoryDocument,
} from '../api/memory'
import { useMemoryStore } from '../stores/memory'

async function refreshDocuments(setDocuments: (d: MemoryDocument[]) => void) {
  const docs = await listDocuments()
  setDocuments(docs)
}

export default function MemoryPage() {
  const {
    documents,
    selectedDocId,
    selectedDoc,
    searchResults,
    isLoading,
    setDocuments,
    setSelectedDoc,
    setSelectedDocFull,
    setSearchResults,
    setLoading,
  } = useMemoryStore()

  const [searchInput, setSearchInput] = useState('')
  const [searching, setSearching] = useState(false)
  /** Non-null after user runs hybrid search (including zero hits). */
  const [activeSearchQuery, setActiveSearchQuery] = useState<string | null>(null)
  const [isEditing, setIsEditing] = useState(false)
  const [draftContent, setDraftContent] = useState('')
  const [createMode, setCreateMode] = useState(false)
  const [newPath, setNewPath] = useState('')
  const [error, setError] = useState<string | null>(null)

  const showSearchHits = activeSearchQuery !== null || searching

  const loadList = useCallback(async () => {
    setError(null)
    try {
      await refreshDocuments(setDocuments)
    } catch (e) {
      setError(e instanceof Error ? e.message : 'Failed to load documents')
    }
  }, [setDocuments])

  useEffect(() => {
    void loadList()
  }, [loadList])

  const openDocument = async (id: string) => {
    setError(null)
    setCreateMode(false)
    setIsEditing(false)
    setSelectedDoc(id)
    setLoading(true)
    try {
      const doc = await getDocument(id)
      setSelectedDocFull(doc)
    } catch (e) {
      setError(e instanceof Error ? e.message : 'Failed to open document')
      setSelectedDocFull(null)
    } finally {
      setLoading(false)
    }
  }

  const runHybridSearch = async (e?: React.FormEvent) => {
    e?.preventDefault()
    const q = searchInput.trim()
    if (!q) {
      setSearchResults([])
      setActiveSearchQuery(null)
      setSearching(false)
      void loadList()
      return
    }
    setError(null)
    setSearching(true)
    setSearchResults([])
    try {
      const results = await searchMemory({ query: q, limit: 20, search_type: 'hybrid' })
      setSearchResults(results)
      setActiveSearchQuery(q)
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Search failed')
      setActiveSearchQuery(null)
    } finally {
      setSearching(false)
    }
  }

  const clearSearch = () => {
    setSearchInput('')
    setSearchResults([])
    setActiveSearchQuery(null)
    setSearching(false)
    void loadList()
  }

  const startNew = () => {
    setError(null)
    setSearchResults([])
    setActiveSearchQuery(null)
    setSearchInput('')
    setSelectedDocFull(null)
    setSelectedDoc(null)
    setCreateMode(true)
    setIsEditing(true)
    setNewPath(`notes/${crypto.randomUUID().slice(0, 8)}.md`)
    setDraftContent('')
  }

  const startEdit = () => {
    if (!selectedDoc) return
    setDraftContent(selectedDoc.content)
    setIsEditing(true)
  }

  const cancelEdit = () => {
    setIsEditing(false)
    setDraftContent('')
    if (createMode) {
      setCreateMode(false)
      setNewPath('')
      setSelectedDocFull(null)
    }
  }

  const saveDocument = async () => {
    const path = createMode ? newPath.trim() : selectedDoc?.path.trim() ?? ''
    if (!path) {
      setError('Path is required')
      return
    }
    setError(null)
    setLoading(true)
    try {
      const saved = await upsertDocument(path, draftContent)
      await refreshDocuments(setDocuments)
      if (saved?.id) {
        const full = await getDocument(saved.id)
        setSelectedDocFull(full)
      } else {
        const docs = await listDocuments()
        const found = docs.find((d) => d.path === path)
        if (found?.id) {
          const full = await getDocument(found.id)
          setSelectedDocFull(full)
        }
      }
      setCreateMode(false)
      setIsEditing(false)
      setDraftContent('')
    } catch (e) {
      setError(e instanceof Error ? e.message : 'Save failed')
    } finally {
      setLoading(false)
    }
  }

  const removeDocument = async () => {
    if (!selectedDoc?.id) return
    if (!window.confirm(`Delete “${selectedDoc.path}”? This cannot be undone.`)) return
    setError(null)
    setLoading(true)
    try {
      await deleteDocument(selectedDoc.id)
      setSelectedDocFull(null)
      setSelectedDoc(null)
      setIsEditing(false)
      await refreshDocuments(setDocuments)
    } catch (e) {
      setError(e instanceof Error ? e.message : 'Delete failed')
    } finally {
      setLoading(false)
    }
  }

  const selectSearchHit = (documentId: string) => {
    void openDocument(documentId)
    setSearchResults([])
    setActiveSearchQuery(null)
    setSearchInput('')
  }

  return (
    <div className="min-h-screen min-h-[100dvh] flex flex-col lg:flex-row bg-zinc-950 text-zinc-100">
      <aside className="flex flex-col border-b lg:border-b-0 lg:border-r border-zinc-800 bg-zinc-900 lg:w-80 xl:w-96 shrink-0 lg:min-h-0 lg:h-screen max-h-[min(45vh,28rem)] lg:max-h-none">
        <div className="flex items-center justify-between gap-2 px-4 py-3 border-b border-zinc-800 shrink-0">
          <h1 className="text-base font-semibold text-zinc-100 flex items-center gap-2 min-w-0">
            <FileText size={18} className="shrink-0 text-zinc-400" />
            <span className="truncate">Memory Documents</span>
          </h1>
          <button
            type="button"
            onClick={() => startNew()}
            className="shrink-0 flex items-center gap-1.5 rounded-lg bg-zinc-800 hover:bg-zinc-700 text-white px-3 py-2 text-sm font-medium transition-colors"
          >
            <Plus size={16} />
            <span className="hidden sm:inline">New</span>
          </button>
        </div>

        <form onSubmit={(e) => void runHybridSearch(e)} className="p-3 border-b border-zinc-800 shrink-0">
          <div className="relative">
            <Search
              size={16}
              className="absolute left-3 top-1/2 -translate-y-1/2 text-zinc-500 pointer-events-none"
            />
            <input
              type="search"
              value={searchInput}
              onChange={(e) => setSearchInput(e.target.value)}
              placeholder="Hybrid search…"
              className="w-full bg-zinc-950 border border-zinc-800 rounded-lg pl-9 pr-10 py-2 text-sm text-zinc-200 placeholder:text-zinc-600 focus:outline-none focus:ring-2 focus:ring-zinc-600 focus:border-zinc-600"
            />
            {searchInput ? (
              <button
                type="button"
                onClick={() => clearSearch()}
                className="absolute right-2 top-1/2 -translate-y-1/2 p-1 rounded-md text-zinc-500 hover:text-zinc-300 hover:bg-zinc-800"
                aria-label="Clear search"
              >
                <X size={16} />
              </button>
            ) : null}
          </div>
          <button
            type="submit"
            className="mt-2 w-full text-xs font-medium text-zinc-400 hover:text-zinc-200 py-1"
          >
            {searching ? 'Searching…' : 'Press Enter to search'}
          </button>
        </form>

        <nav className="flex-1 overflow-y-auto min-h-0 p-2 space-y-0.5">
          {showSearchHits ? (
            <>
              <div className="px-2 py-1 text-xs font-medium text-zinc-500 uppercase tracking-wide">
                Search results
              </div>
              {searchResults.length === 0 && !searching ? (
                <p className="px-2 py-4 text-sm text-zinc-500">No matches.</p>
              ) : null}
              {searchResults.map((hit, i) => (
                <button
                  key={`${hit.document_id}-${i}`}
                  type="button"
                  onClick={() => selectSearchHit(hit.document_id)}
                  className={`w-full text-left rounded-lg px-3 py-2 text-sm transition-colors border border-transparent ${
                    selectedDocId === hit.document_id
                      ? 'bg-zinc-800 text-white border-zinc-700'
                      : 'text-zinc-300 hover:bg-zinc-800/60'
                  }`}
                >
                  <div className="font-medium truncate">{hit.path}</div>
                  <div className="text-xs text-zinc-500 line-clamp-2 mt-0.5">{hit.chunk_content}</div>
                  <div className="text-[10px] text-zinc-600 mt-1">
                    {hit.search_type} · {(hit.score * 100).toFixed(0)}%
                  </div>
                </button>
              ))}
            </>
          ) : (
            documents.map((doc) => (
              <button
                key={doc.id}
                type="button"
                onClick={() => void openDocument(doc.id)}
                className={`w-full text-left rounded-lg px-3 py-2 text-sm transition-colors ${
                  selectedDocId === doc.id
                    ? 'bg-zinc-800 text-white'
                    : 'text-zinc-400 hover:bg-zinc-800/50 hover:text-zinc-200'
                }`}
              >
                <div className="font-medium truncate">{doc.path}</div>
                {doc.content_preview ? (
                  <div className="text-xs text-zinc-500 truncate mt-0.5">{doc.content_preview}</div>
                ) : null}
              </button>
            ))
          )}
        </nav>
      </aside>

      <main className="flex-1 flex flex-col min-w-0 min-h-0 lg:h-screen">
        <header className="shrink-0 flex flex-wrap items-center gap-2 px-4 py-3 border-b border-zinc-800 bg-zinc-900/80 backdrop-blur-sm">
          <div className="flex-1 min-w-0">
            {createMode ? (
              <input
                type="text"
                value={newPath}
                onChange={(e) => setNewPath(e.target.value)}
                placeholder="path/to/doc.md"
                className="w-full max-w-xl bg-zinc-950 border border-zinc-800 rounded-lg px-3 py-2 text-sm font-mono text-zinc-200 focus:outline-none focus:ring-2 focus:ring-zinc-600"
              />
            ) : (
              <h2 className="text-sm font-medium text-zinc-200 truncate font-mono">
                {selectedDoc?.path ?? 'No document selected'}
              </h2>
            )}
          </div>
          <div className="flex items-center gap-2 shrink-0">
            {!createMode && selectedDoc && !isEditing ? (
              <>
                <button
                  type="button"
                  onClick={() => startEdit()}
                  className="inline-flex items-center gap-1.5 rounded-lg border border-zinc-700 bg-zinc-800 hover:bg-zinc-700 px-3 py-2 text-sm"
                >
                  <Edit3 size={16} />
                  Edit
                </button>
                <button
                  type="button"
                  onClick={() => void removeDocument()}
                  disabled={isLoading}
                  className="inline-flex items-center gap-1.5 rounded-lg border border-red-900/50 bg-red-950/40 hover:bg-red-950/70 text-red-300 px-3 py-2 text-sm disabled:opacity-50"
                >
                  <Trash2 size={16} />
                  Delete
                </button>
              </>
            ) : null}
            {isEditing ? (
              <>
                <button
                  type="button"
                  onClick={() => void saveDocument()}
                  disabled={isLoading}
                  className="inline-flex items-center gap-1.5 rounded-lg bg-emerald-700 hover:bg-emerald-600 text-white px-3 py-2 text-sm font-medium disabled:opacity-50"
                >
                  <Save size={16} />
                  Save
                </button>
                <button
                  type="button"
                  onClick={() => cancelEdit()}
                  className="inline-flex items-center gap-1.5 rounded-lg border border-zinc-700 bg-zinc-800 hover:bg-zinc-700 px-3 py-2 text-sm"
                >
                  <X size={16} />
                  Cancel
                </button>
              </>
            ) : null}
          </div>
        </header>

        {error ? (
          <div className="shrink-0 mx-4 mt-3 rounded-lg border border-red-900/50 bg-red-950/30 px-3 py-2 text-sm text-red-300">
            {error}
          </div>
        ) : null}

        <div className="flex-1 overflow-y-auto min-h-0 p-4">
          {isLoading && !isEditing ? (
            <div className="flex items-center justify-center h-48 text-zinc-500 text-sm">Loading…</div>
          ) : null}

          {!isLoading || isEditing ? (
            <>
              {isEditing ? (
                <textarea
                  value={draftContent}
                  onChange={(e) => setDraftContent(e.target.value)}
                  className="w-full min-h-[min(70vh,32rem)] h-full flex-1 bg-zinc-950 border border-zinc-800 rounded-lg p-4 text-sm font-mono text-zinc-200 placeholder:text-zinc-600 focus:outline-none focus:ring-2 focus:ring-zinc-600 resize-y"
                  placeholder="Write markdown or plain text…"
                  spellCheck={false}
                />
              ) : selectedDoc ? (
                <article className="max-w-3xl prose prose-invert prose-sm prose-zinc prose-pre:bg-zinc-900 prose-pre:border prose-pre:border-zinc-800">
                  <ReactMarkdown remarkPlugins={[remarkGfm]}>{selectedDoc.content}</ReactMarkdown>
                </article>
              ) : (
                <div className="flex flex-col items-center justify-center min-h-[12rem] text-center text-zinc-500 text-sm">
                  <FileText size={40} className="text-zinc-700 mb-3" />
                  <p>Select a document from the list, run a search, or create a new one.</p>
                </div>
              )}
            </>
          ) : null}
        </div>
      </main>
    </div>
  )
}
