import { useEffect, useState } from 'react'
import { deleteSource, getExtraction, retrySource, type Extraction, type Source } from '../../api'
import { SourceIcon } from '../SourceIcon'
import { formatBytes, formatDuration } from './format'
import { ImagePreviewDialog } from './ImagePreviewDialog'

type SourceItemProps = {
  source: Source
  expanded: boolean
  onToggle: () => void
  onRefresh: () => void
  onError: (message: string) => void
  onOpenSettings: () => void
  onInsert: (source: Source, text: string) => void
}

export function SourceItem({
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

function StatusBadge({ status }: { status: Source['status'] }) {
  const label = status === 'ready' ? 'ready' : status === 'processing' ? 'processing' : 'failed'
  return <span className={`badge ${status}`}>{label}</span>
}
