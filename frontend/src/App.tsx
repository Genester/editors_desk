import { useCallback, useEffect, useRef, useState } from 'react'
import './App.css'
import {
  createDocument,
  deleteDocument,
  getDocument,
  getHealth,
  listDocuments,
  renameDocument,
  type DocumentDetail,
  type DocumentSummary,
  type Health,
} from './api'
import { DocumentView } from './components/DocumentView'
import { LogoMark } from './components/Logo'
import { SettingsDialog } from './components/SettingsDialog'

const SIDEBAR_STORAGE_KEY = 'editors-desk-sidebar-collapsed'

function getInitialSidebarCollapsed(): boolean {
  try {
    return localStorage.getItem(SIDEBAR_STORAGE_KEY) === 'true'
  } catch {
    return false
  }
}

function App() {
  const [sidebarCollapsed, setSidebarCollapsed] = useState(getInitialSidebarCollapsed)
  const [documents, setDocuments] = useState<DocumentSummary[]>([])
  const [selectedId, setSelectedId] = useState<string | null>(null)
  const [detail, setDetail] = useState<DocumentDetail | null>(null)
  const [health, setHealth] = useState<Health | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [loading, setLoading] = useState(true)
  const [settingsOpen, setSettingsOpen] = useState(false)
  const selectedIdRef = useRef<string | null>(null)

  const handleError = useCallback((message: string) => setError(message), [])

  function toggleSidebar() {
    setSidebarCollapsed((current) => {
      const next = !current
      try {
        localStorage.setItem(SIDEBAR_STORAGE_KEY, String(next))
      } catch {
        // Storage may be unavailable; keep the toggle working for this session.
      }
      return next
    })
  }

  const loadDocuments = useCallback(async () => {
    try {
      const next = await listDocuments()
      setDocuments(next)
      setSelectedId((current) => current ?? next[0]?.id ?? null)
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err))
    } finally {
      setLoading(false)
    }
  }, [])

  const loadDetail = useCallback(async (id: string) => {
    try {
      const next = await getDocument(id)
      // A slow reply must not replace the document opened since.
      if (selectedIdRef.current === id) setDetail(next)
    } catch (err) {
      if (selectedIdRef.current === id) setError(err instanceof Error ? err.message : String(err))
    }
  }, [])

  useEffect(() => {
    void loadDocuments()
    getHealth()
      .then(setHealth)
      .catch(() => setHealth(null))
  }, [loadDocuments])

  useEffect(() => {
    selectedIdRef.current = selectedId
    if (selectedId) {
      setDetail(null)
      void loadDetail(selectedId)
    } else {
      setDetail(null)
    }
  }, [selectedId, loadDetail])

  const hasProcessingSources = detail?.sources.some((source) => source.status === 'processing')

  useEffect(() => {
    if (!selectedId || !hasProcessingSources) return
    const timer = window.setInterval(() => {
      void loadDetail(selectedId)
    }, 1500)
    return () => window.clearInterval(timer)
  }, [selectedId, hasProcessingSources, loadDetail])

  async function handleCreate() {
    try {
      const document = await createDocument()
      setDocuments((current) => [document, ...current])
      setSelectedId(document.id)
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err))
    }
  }

  async function handleRename(id: string, title: string) {
    const trimmed = title.trim()
    if (!trimmed) return
    try {
      const updated = await renameDocument(id, trimmed)
      setDocuments((current) =>
        current.map((document) => (document.id === id ? { ...document, ...updated } : document)),
      )
      setDetail((current) =>
        current && current.document.id === id
          ? { ...current, document: { ...current.document, ...updated } }
          : current,
      )
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err))
    }
  }

  async function handleDeleteDocument(id: string) {
    if (!window.confirm('Delete this document and all of its sources? This cannot be undone.')) {
      return
    }
    try {
      await deleteDocument(id)
      const remaining = documents.filter((document) => document.id !== id)
      setDocuments(remaining)
      if (selectedId === id) {
        setSelectedId(remaining[0]?.id ?? null)
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err))
    }
  }

  return (
    <div className={`app ${sidebarCollapsed ? 'sidebar-collapsed' : ''}`}>
      <a className="skip-link" href="#main">
        Skip to content
      </a>
      <aside className={`sidebar ${sidebarCollapsed ? 'collapsed' : ''}`}>
        <div className="sidebar-header">
          <div className="brand">
            <LogoMark className="brand-logo" />
            <div className="brand-copy">
              <h1>Editors' Desk</h1>
              <p>Notes in. Voice intact. Sources traceable.</p>
            </div>
          </div>
          <button
            type="button"
            className="sidebar-toggle"
            onClick={toggleSidebar}
            aria-label={sidebarCollapsed ? 'Expand sidebar' : 'Collapse sidebar'}
            aria-expanded={!sidebarCollapsed}
            title={sidebarCollapsed ? 'Expand sidebar' : 'Collapse sidebar'}
          >
            <span aria-hidden="true">{sidebarCollapsed ? '›' : '‹'}</span>
          </button>
        </div>

        <button type="button" className="primary" onClick={handleCreate}>
          New document
        </button>

        <nav aria-label="Documents" className="document-list">
          {loading ? (
            <p className="muted">Loading…</p>
          ) : documents.length === 0 ? (
            <p className="muted">No documents yet.</p>
          ) : (
            documents.map((document) => (
              <button
                type="button"
                key={document.id}
                className={`document-item ${document.id === selectedId ? 'active' : ''}`}
                onClick={() => setSelectedId(document.id)}
              >
                <span className="document-title">{document.title}</span>
                <span className="muted small">
                  {document.source_count} source{document.source_count === 1 ? '' : 's'}
                </span>
              </button>
            ))
          )}
        </nav>

        <footer className="status">
          <div>
            {health ? (
              <span className={health.status === 'ok' ? 'ok' : 'error'}>
                backend {health.status} · v{health.version}
              </span>
            ) : (
              <span className="error">backend unreachable</span>
            )}
          </div>
          <button type="button" className="link small" onClick={() => setSettingsOpen(true)}>
            Settings
          </button>
        </footer>
      </aside>

      <main id="main" className="main">
        {error ? (
          <div className="banner error" role="alert">
            <span>{error}</span>
            <button type="button" className="link" onClick={() => setError(null)}>
              Dismiss
            </button>
          </div>
        ) : null}

        {!selectedId ? (
          <div className="empty">
            <h2>Start with your notes</h2>
            <p>Create a document, then drop in text, Markdown, DOCX, or PDF files.</p>
            <button type="button" className="primary" onClick={handleCreate}>
              Create your first document
            </button>
          </div>
        ) : !detail ? (
          <p className="muted">Opening document…</p>
        ) : (
          <DocumentView
            detail={detail}
            maxFileBytes={health?.max_file_bytes}
            onRename={handleRename}
            onDeleteDocument={handleDeleteDocument}
            onRefresh={() => {
              if (selectedId) void loadDetail(selectedId)
              void loadDocuments()
            }}
            onError={handleError}
            onOpenSettings={() => setSettingsOpen(true)}
          />
        )}
      </main>

      {settingsOpen ? (
        <SettingsDialog onClose={() => setSettingsOpen(false)} onError={handleError} />
      ) : null}
    </div>
  )
}

export default App
