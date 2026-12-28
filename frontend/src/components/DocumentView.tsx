import { useEffect, useRef, useState, type DragEvent } from 'react'
import {
  deleteSource,
  getExtraction,
  retrySource,
  uploadSource,
  type DocumentDetail,
  type Extraction,
  type Source,
} from '../api'
import { DraftEditor, type DraftEditorHandle, type OutlineItem } from './DraftEditor'
import { QuestionsPane } from './QuestionsPane'
import { SourceIcon } from './SourceIcon'

type Props = {
  detail: DocumentDetail
  onRename: (id: string, title: string) => Promise<void>
  onDeleteDocument: (id: string) => Promise<void>
  onRefresh: () => void
  onError: (message: string) => void
  onOpenSettings: () => void
}

const ACCEPTED = '.txt,.md,.markdown,.docx,.pdf,.png,.jpg,.jpeg,.webp,.mp3,.m4a,.wav,.ogg,.flac'

export function DocumentView({
  detail,
  onRename,
  onDeleteDocument,
  onRefresh,
  onError,
  onOpenSettings,
}: Props) {
  const [title, setTitle] = useState(detail.document.title)
  const [uploading, setUploading] = useState(false)
  const [dragging, setDragging] = useState(false)
  const [expandedId, setExpandedId] = useState<string | null>(null)
  const [sidebarPane, setSidebarPane] = useState<'sources' | 'outline' | 'questions'>('sources')
  const [outline, setOutline] = useState<OutlineItem[]>([])
  const [draggedOutlineId, setDraggedOutlineId] = useState<string | null>(null)
  const [outlineDropTarget, setOutlineDropTarget] = useState<{
    id: string
    position: 'before' | 'after'
  } | null>(null)
  const inputRef = useRef<HTMLInputElement>(null)
  const editorRef = useRef<DraftEditorHandle>(null)

  useEffect(() => {
    setTitle(detail.document.title)
  }, [detail.document.title])

  useEffect(() => {
    if (expandedId && !detail.sources.some((source) => source.id === expandedId)) {
      setExpandedId(null)
    }
  }, [detail.sources, expandedId])

  async function handleFiles(files: FileList | File[]) {
    const list = Array.from(files)
    if (list.length === 0) return

    let uploaded = 0
    setUploading(true)
    try {
      for (const file of list) {
        await uploadSource(detail.document.id, file)
        uploaded += 1
      }
    } catch (error) {
      onError(error instanceof Error ? error.message : String(error))
    } finally {
      setUploading(false)
      // Show what did upload even when a later file failed.
      if (uploaded > 0) onRefresh()
    }
  }

  function handleRevealSource(seqNo: number) {
    const source = detail.sources.find((item) => item.seq_no === seqNo)
    if (!source) return
    setSidebarPane('sources')
    setExpandedId(source.id)
    window.setTimeout(() => {
      document
        .getElementById(`source-${source.id}`)
        ?.scrollIntoView({ behavior: 'smooth', block: 'center' })
    }, 50)
  }

  function handleOutlineClick(item: OutlineItem) {
    editorRef.current?.scrollToBlock(item.id)
  }

  function canDropOutlineItem(targetId: string): boolean {
    if (!draggedOutlineId || draggedOutlineId === targetId) return false
    const draggedIndex = outline.findIndex((item) => item.id === draggedOutlineId)
    if (draggedIndex === -1) return false
    const draggedLevel = outline[draggedIndex].level
    for (let index = draggedIndex + 1; index < outline.length; index += 1) {
      if (outline[index].level <= draggedLevel) break
      if (outline[index].id === targetId) return false
    }
    return true
  }

  function outlineDropPosition(event: DragEvent<HTMLLIElement>): 'before' | 'after' {
    const rect = event.currentTarget.getBoundingClientRect()
    return event.clientY < rect.top + rect.height / 2 ? 'before' : 'after'
  }

  function handleOutlineDrop(item: OutlineItem, event: DragEvent<HTMLLIElement>) {
    event.preventDefault()
    const sourceId = draggedOutlineId ?? event.dataTransfer.getData('text/plain')
    const position = outlineDropPosition(event)
    setDraggedOutlineId(null)
    setOutlineDropTarget(null)
    if (!sourceId || sourceId === item.id) return
    if (!canDropOutlineItem(item.id)) return
    editorRef.current?.moveSection(sourceId, item.id, position)
  }

  function handleInsertSource(source: Source, text: string) {
    editorRef.current?.insertSource(source.seq_no, text)
  }

  function commitTitle() {
    if (title.trim() && title.trim() !== detail.document.title) {
      void onRename(detail.document.id, title)
    } else {
      setTitle(detail.document.title)
    }
  }

  return (
    <div className="workspace">
      <article className="document-view">
        <header className="document-header">
          <input
            className="title-input"
            value={title}
            aria-label="Document title"
            onChange={(event) => setTitle(event.target.value)}
            onBlur={commitTitle}
            onKeyDown={(event) => {
              if (event.key === 'Enter') event.currentTarget.blur()
            }}
          />
          <button
            type="button"
            className="danger ghost"
            onClick={() => void onDeleteDocument(detail.document.id)}
          >
            Delete document
          </button>
        </header>

        <DraftEditor
          key={detail.document.id}
          ref={editorRef}
          documentId={detail.document.id}
          title={detail.document.title}
          sources={detail.sources}
          onRevealSource={handleRevealSource}
          onError={onError}
          onOutlineChange={setOutline}
        />
      </article>

      <aside className="source-sidebar" aria-label="Sources, outline, and questions">
        <div className="sidebar-tabs" role="tablist" aria-label="Right sidebar">
          <button
            type="button"
            role="tab"
            aria-selected={sidebarPane === 'sources'}
            className={`sidebar-tab ${sidebarPane === 'sources' ? 'active' : ''}`}
            onClick={() => setSidebarPane('sources')}
          >
            Sources <span className="muted">({detail.sources.length})</span>
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={sidebarPane === 'outline'}
            className={`sidebar-tab ${sidebarPane === 'outline' ? 'active' : ''}`}
            onClick={() => setSidebarPane('outline')}
          >
            Outline <span className="muted">({outline.length})</span>
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={sidebarPane === 'questions'}
            className={`sidebar-tab ${sidebarPane === 'questions' ? 'active' : ''}`}
            onClick={() => setSidebarPane('questions')}
          >
            Questions
          </button>
        </div>

        {sidebarPane === 'sources' ? (
          <>
            <section aria-label="Upload files">
              <h2 className="section-heading">Upload files</h2>
              <section
                className={`dropzone ${dragging ? 'dragging' : ''} ${uploading ? 'busy' : ''}`}
                onDragOver={(event) => {
                  event.preventDefault()
                  setDragging(true)
                }}
                onDragLeave={() => setDragging(false)}
                onDrop={(event) => {
                  event.preventDefault()
                  setDragging(false)
                  void handleFiles(event.dataTransfer.files)
                }}
              >
                <input
                  ref={inputRef}
                  type="file"
                  accept={ACCEPTED}
                  multiple
                  className="visually-hidden"
                  onChange={(event) => {
                    if (event.target.files) void handleFiles(event.target.files)
                    event.target.value = ''
                  }}
                />
                <p>
                  <strong>{uploading ? 'Uploading…' : 'Drop notes here'}</strong> or{' '}
                  <button type="button" className="link" onClick={() => inputRef.current?.click()}>
                    choose files
                  </button>
                </p>
                <p className="muted small">
                  Text, Markdown, DOCX, PDF, images, and audio · up to 20 MB each.
                </p>
              </section>
            </section>

            <section aria-labelledby="sources-heading">
              <h2 id="sources-heading" className="section-heading">
                Sources <span className="muted">({detail.sources.length})</span>
              </h2>

              {detail.sources.length === 0 ? (
                <p className="muted small">
                  No sources yet. Each upload gets a number and stays linked to the draft.
                </p>
              ) : (
                <ul className="source-list">
                  {detail.sources.map((source) => (
                    <SourceItem
                      key={source.id}
                      source={source}
                      expanded={source.id === expandedId}
                      onToggle={() =>
                        setExpandedId((current) => (current === source.id ? null : source.id))
                      }
                      onRefresh={onRefresh}
                      onError={onError}
                      onOpenSettings={onOpenSettings}
                      onInsert={handleInsertSource}
                    />
                  ))}
                </ul>
              )}
            </section>
          </>
        ) : sidebarPane === 'outline' ? (
          <section aria-labelledby="outline-heading">
            <h2 id="outline-heading" className="section-heading">
              Outline
            </h2>
            {outline.length === 0 ? (
              <p className="muted small">
                No headings yet. Add headings in the draft to see them here.
              </p>
            ) : (
              <nav aria-label="Document outline">
                <ul className="document-outline">
                  {outline.map((item) => {
                    const isDragging = draggedOutlineId === item.id
                    const dropPosition =
                      outlineDropTarget?.id === item.id ? outlineDropTarget.position : null
                    return (
                      <li
                        key={item.id}
                        className={`outline-item outline-level-${item.level} ${
                          isDragging ? 'dragging' : ''
                        } ${dropPosition ? `drop-${dropPosition}` : ''}`}
                        draggable
                        onDragStart={(event) => {
                          setDraggedOutlineId(item.id)
                          setOutlineDropTarget(null)
                          event.dataTransfer.effectAllowed = 'move'
                          event.dataTransfer.setData('text/plain', item.id)
                        }}
                        onDragEnd={() => {
                          setDraggedOutlineId(null)
                          setOutlineDropTarget(null)
                        }}
                        onDragOver={(event) => {
                          if (!canDropOutlineItem(item.id)) return
                          event.preventDefault()
                          event.dataTransfer.dropEffect = 'move'
                          const position = outlineDropPosition(event)
                          setOutlineDropTarget((current) =>
                            current?.id === item.id && current.position === position
                              ? current
                              : { id: item.id, position },
                          )
                        }}
                        onDragLeave={(event) => {
                          if (
                            event.relatedTarget instanceof Node &&
                            event.currentTarget.contains(event.relatedTarget)
                          ) {
                            return
                          }
                          setOutlineDropTarget((current) =>
                            current?.id === item.id ? null : current,
                          )
                        }}
                        onDrop={(event) => handleOutlineDrop(item, event)}
                      >
                        <span
                          className="outline-drag-handle"
                          aria-hidden="true"
                          title="Drag to reorder"
                        >
                          ⠿
                        </span>
                        <button
                          type="button"
                          className="outline-link"
                          onClick={() => handleOutlineClick(item)}
                          title={`Go to ${item.text}`}
                        >
                          {item.text}
                        </button>
                      </li>
                    )
                  })}
                </ul>
              </nav>
            )}
          </section>
        ) : (
          <QuestionsPane
            key={detail.document.id}
            documentId={detail.document.id}
            getArticleText={() => editorRef.current?.getArticleText() ?? ''}
            onError={onError}
          />
        )}
      </aside>
    </div>
  )
}

type SourceItemProps = {
  source: Source
  expanded: boolean
  onToggle: () => void
  onRefresh: () => void
  onError: (message: string) => void
  onOpenSettings: () => void
  onInsert: (source: Source, text: string) => void
}

function SourceItem({
  source,
  expanded,
  onToggle,
  onRefresh,
  onError,
  onOpenSettings,
  onInsert,
}: SourceItemProps) {
  const [extraction, setExtraction] = useState<Extraction | null>(null)
  const [loading, setLoading] = useState(false)
  const [busy, setBusy] = useState(false)
  const [imageOpen, setImageOpen] = useState(false)

  useEffect(() => {
    if (!expanded || source.status !== 'ready' || extraction) return
    let cancelled = false
    setLoading(true)
    getExtraction(source.id)
      .then((result) => {
        if (!cancelled) setExtraction(result)
      })
      .catch((error: unknown) => {
        if (!cancelled) onError(error instanceof Error ? error.message : String(error))
      })
      .finally(() => {
        if (!cancelled) setLoading(false)
      })
    return () => {
      cancelled = true
    }
  }, [expanded, source.status, source.id, extraction, onError])

  async function handleRetry() {
    setBusy(true)
    try {
      await retrySource(source.id)
      onRefresh()
    } catch (error) {
      onError(error instanceof Error ? error.message : String(error))
    } finally {
      setBusy(false)
    }
  }

  async function handleInsert() {
    setBusy(true)
    try {
      const text = extraction?.text ?? (await getExtraction(source.id)).text
      onInsert(source, text)
    } catch (error) {
      onError(error instanceof Error ? error.message : String(error))
    } finally {
      setBusy(false)
    }
  }

  async function handleDelete() {
    if (!window.confirm(`Delete source ${source.seq_no} (${source.original_name})?`)) return
    setBusy(true)
    try {
      await deleteSource(source.id)
      onRefresh()
    } catch (error) {
      onError(error instanceof Error ? error.message : String(error))
    } finally {
      setBusy(false)
    }
  }

  return (
    <li id={`source-${source.id}`} className={`source-card ${expanded ? 'expanded' : ''}`}>
      <div className="source-row">
        <button type="button" className="source-toggle" onClick={onToggle} aria-expanded={expanded}>
          <span className="source-number">[{source.seq_no}]</span>
          <SourceIcon kind={source.kind} name={source.original_name} />
          <span className="source-name">{source.original_name}</span>
          <span className="muted small">
            {source.kind} · {formatBytes(source.size_bytes)}
            {source.duration_ms ? ` · ${formatDuration(source.duration_ms)}` : ''}
          </span>
          <StatusBadge status={source.status} />
        </button>

        <div className="source-actions">
          {source.kind === 'image' ? (
            <button type="button" className="link small" onClick={() => setImageOpen(true)}>
              Original
            </button>
          ) : (
            <a
              className="link small"
              href={`/api/sources/${source.id}/file`}
              target="_blank"
              rel="noreferrer"
            >
              Original
            </a>
          )}
          {source.status === 'ready' ? (
            <button
              type="button"
              className="link small"
              disabled={busy}
              onClick={() => void handleInsert()}
            >
              Insert
            </button>
          ) : null}
          {source.status === 'failed' ? (
            <button
              type="button"
              className="link small"
              disabled={busy}
              onClick={() => void handleRetry()}
            >
              Retry
            </button>
          ) : null}
          <button
            type="button"
            className="link small danger"
            disabled={busy}
            onClick={() => void handleDelete()}
          >
            Delete
          </button>
        </div>
      </div>

      {source.error ? (
        <div className="source-error">
          <p className="error small">{source.error}</p>
          {source.status === 'failed' ? (
            <button type="button" className="link small" onClick={onOpenSettings}>
              Open settings
            </button>
          ) : null}
        </div>
      ) : null}

      {expanded ? (
        <div className="source-detail">
          {source.kind === 'image' ? (
            <button
              type="button"
              className="media-preview-button"
              onClick={() => setImageOpen(true)}
              title="Open image in dialog"
            >
              <img
                className="media-preview"
                src={`/api/sources/${source.id}/file`}
                alt={`Source ${source.seq_no}: ${source.original_name}`}
              />
            </button>
          ) : null}
          {source.kind === 'audio' ? (
            <audio
              className="media-preview"
              controls
              src={`/api/sources/${source.id}/file`}
              aria-label={`Play source ${source.seq_no}: ${source.original_name}`}
            />
          ) : null}
          {source.status === 'processing' ? (
            <p className="muted">Extracting text…</p>
          ) : loading ? (
            <p className="muted">Loading text…</p>
          ) : extraction ? (
            <>
              <p className="muted small">
                Extracted via {extraction.method} · {extraction.text.length} characters
              </p>
              <pre className="extracted">{extraction.text}</pre>
            </>
          ) : source.status === 'ready' ? (
            <p className="muted">No extracted text available.</p>
          ) : null}
        </div>
      ) : null}

      {imageOpen ? (
        <ImagePreviewDialog source={source} onClose={() => setImageOpen(false)} />
      ) : null}
    </li>
  )
}

function ImagePreviewDialog({ source, onClose }: { source: Source; onClose: () => void }) {
  useEffect(() => {
    function handleKey(event: KeyboardEvent) {
      if (event.key === 'Escape') onClose()
    }
    window.addEventListener('keydown', handleKey)
    return () => window.removeEventListener('keydown', handleKey)
  }, [onClose])

  const titleId = `image-preview-title-${source.id}`
  return (
    <div
      className="dialog-backdrop"
      role="presentation"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onClose()
      }}
    >
      <div
        className="dialog image-dialog"
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
      >
        <header className="dialog-header">
          <h2 id={titleId}>{source.original_name}</h2>
          <button type="button" className="link" onClick={onClose} autoFocus>
            Close
          </button>
        </header>
        <img
          className="image-dialog-preview"
          src={`/api/sources/${source.id}/file`}
          alt={`Source ${source.seq_no}: ${source.original_name}`}
        />
      </div>
    </div>
  )
}

function StatusBadge({ status }: { status: Source['status'] }) {
  const label = status === 'ready' ? 'ready' : status === 'processing' ? 'processing' : 'failed'
  return <span className={`badge ${status}`}>{label}</span>
}

function formatDuration(milliseconds: number): string {
  const totalSeconds = Math.round(milliseconds / 1000)
  const minutes = Math.floor(totalSeconds / 60)
  const seconds = totalSeconds % 60
  return `${minutes}:${seconds.toString().padStart(2, '0')}`
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`
}
