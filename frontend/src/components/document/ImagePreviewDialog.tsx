import { useEffect } from 'react'
import type { Source } from '../../api'

export function ImagePreviewDialog({ source, onClose }: { source: Source; onClose: () => void }) {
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
