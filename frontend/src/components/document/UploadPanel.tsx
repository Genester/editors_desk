import { useRef, useState } from 'react'
import { formatBytes } from './format'

const ACCEPTED = '.txt,.md,.markdown,.docx,.pdf,.png,.jpg,.jpeg,.webp,.mp3,.m4a,.wav,.ogg,.flac'

type Props = {
  uploading: boolean
  /** Unknown until the backend has answered. */
  maxFileBytes?: number
  onFiles: (files: FileList) => void
}

export function UploadPanel({ uploading, maxFileBytes, onFiles }: Props) {
  const [dragging, setDragging] = useState(false)
  const inputRef = useRef<HTMLInputElement>(null)
  const limit = maxFileBytes ? ` · up to ${formatBytes(maxFileBytes).replace('.0 ', ' ')} each` : ''

  return (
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
          onFiles(event.dataTransfer.files)
        }}
      >
        <input
          ref={inputRef}
          type="file"
          accept={ACCEPTED}
          multiple
          className="visually-hidden"
          onChange={(event) => {
            if (event.target.files) onFiles(event.target.files)
            event.target.value = ''
          }}
        />
        <p>
          <strong>{uploading ? 'Uploading…' : 'Drop notes here'}</strong> or{' '}
          <button type="button" className="link" onClick={() => inputRef.current?.click()}>
            choose files
          </button>
        </p>
        <p className="muted small">Text, Markdown, DOCX, PDF, images, and audio{limit}.</p>
      </section>
    </section>
  )
}
