import { create } from 'zustand'
import type { MemoryDocument, SearchResult } from '../api/memory'

interface MemoryState {
  documents: MemoryDocument[]
  selectedDocId: string | null
  selectedDoc: MemoryDocument | null
  searchResults: SearchResult[]
  isLoading: boolean
  setDocuments: (docs: MemoryDocument[]) => void
  setSelectedDoc: (id: string | null) => void
  setSelectedDocFull: (doc: MemoryDocument | null) => void
  setSearchResults: (results: SearchResult[]) => void
  setLoading: (v: boolean) => void
}

export const useMemoryStore = create<MemoryState>((set) => ({
  documents: [],
  selectedDocId: null,
  selectedDoc: null,
  searchResults: [],
  isLoading: false,
  setDocuments: (documents) => set({ documents }),
  setSelectedDoc: (id) => set({ selectedDocId: id, selectedDoc: null }),
  setSelectedDocFull: (doc) =>
    set({
      selectedDoc: doc,
      selectedDocId: doc?.id ?? null,
    }),
  setSearchResults: (searchResults) => set({ searchResults }),
  setLoading: (isLoading) => set({ isLoading }),
}))
