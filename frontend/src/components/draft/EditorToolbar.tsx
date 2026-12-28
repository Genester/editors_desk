import type { Editor } from '@tiptap/react'
import { useEffect, useRef, useState, type ReactNode } from 'react'
import { exportDocument, type ExportFormat } from '../../api'

const EXPORT_OPTIONS: { format: ExportFormat; label: string }[] = [
  { format: 'markdown', label: 'Markdown (.md)' },
  { format: 'docx', label: 'Word (.docx)' },
  { format: 'pdf', label: 'PDF (.pdf)' },
]

type Props = {
  editor: Editor | null
  documentId: string
  title: string
  onError: (message: string) => void
}

export function EditorToolbar({ editor, documentId, title, onError }: Props) {
  const [copied, setCopied] = useState(false)
  const [exportOpen, setExportOpen] = useState(false)
  const [exportPosition, setExportPosition] = useState<{
    top: number
    left: number
  } | null>(null)
  const exportMenuRef = useRef<HTMLDivElement>(null)
  const exportButtonRef = useRef<HTMLButtonElement>(null)

  function setLink() {
    if (!editor) return
    const previous = editor.getAttributes('link').href as string | undefined
    const url = window.prompt('Link URL', previous ?? 'https://')
    if (url === null) return
    if (url === '') {
      editor.chain().focus().extendMarkRange('link').unsetLink().run()
      return
    }
    editor.chain().focus().extendMarkRange('link').setLink({ href: url }).run()
  }

  async function handleExport(format: ExportFormat) {
    try {
      const blob = await exportDocument(documentId, format, false)
      const url = URL.createObjectURL(blob)
      const link = document.createElement('a')
      link.href = url
      const extension = format === 'markdown' ? 'md' : format
      link.download = `${title.trim() || 'document'}.${extension}`
      document.body.appendChild(link)
      link.click()
      link.remove()
      URL.revokeObjectURL(url)
    } catch (error) {
      onError(error instanceof Error ? error.message : String(error))
    }
  }

  function toggleExportMenu() {
    if (exportOpen) {
      setExportOpen(false)
      return
    }
    const rect = exportButtonRef.current?.getBoundingClientRect()
    if (rect) {
      setExportPosition({
        top: rect.bottom + 6,
        left: Math.max(8, Math.min(rect.left, window.innerWidth - 180)),
      })
    }
    setExportOpen(true)
  }

  useEffect(() => {
    if (!exportOpen) return
    function handlePointer(event: MouseEvent) {
      if (exportMenuRef.current && !exportMenuRef.current.contains(event.target as Node)) {
        setExportOpen(false)
      }
    }
    function handleKey(event: KeyboardEvent) {
      if (event.key === 'Escape') setExportOpen(false)
    }
    window.addEventListener('mousedown', handlePointer)
    window.addEventListener('keydown', handleKey)
    return () => {
      window.removeEventListener('mousedown', handlePointer)
      window.removeEventListener('keydown', handleKey)
    }
  }, [exportOpen])

  async function handleCopy() {
    if (!editor) return
    try {
      await navigator.clipboard.writeText(editor.getText())
      setCopied(true)
      window.setTimeout(() => setCopied(false), 1500)
    } catch (error) {
      onError(error instanceof Error ? error.message : String(error))
    }
  }

  return (
    <div className="editor-toolbar" role="toolbar" aria-label="Formatting">
      <ToolbarButton
        title="Bold"
        active={editor?.isActive('bold')}
        onClick={() => editor?.chain().focus().toggleBold().run()}
      >
        <strong>B</strong>
      </ToolbarButton>
      <ToolbarButton
        title="Italic"
        active={editor?.isActive('italic')}
        onClick={() => editor?.chain().focus().toggleItalic().run()}
      >
        <em>I</em>
      </ToolbarButton>
      <ToolbarButton
        title="Heading 2"
        active={editor?.isActive('heading', { level: 2 })}
        onClick={() => editor?.chain().focus().toggleHeading({ level: 2 }).run()}
      >
        H2
      </ToolbarButton>
      <ToolbarButton
        title="Heading 3"
        active={editor?.isActive('heading', { level: 3 })}
        onClick={() => editor?.chain().focus().toggleHeading({ level: 3 }).run()}
      >
        H3
      </ToolbarButton>
      <ToolbarButton
        title="Bullet list"
        active={editor?.isActive('bulletList')}
        onClick={() => editor?.chain().focus().toggleBulletList().run()}
      >
        •
      </ToolbarButton>
      <ToolbarButton
        title="Numbered list"
        active={editor?.isActive('orderedList')}
        onClick={() => editor?.chain().focus().toggleOrderedList().run()}
      >
        1.
      </ToolbarButton>
      <ToolbarButton
        title="Quote"
        active={editor?.isActive('blockquote')}
        onClick={() => editor?.chain().focus().toggleBlockquote().run()}
      >
        ❝
      </ToolbarButton>
      <ToolbarButton
        title="Code block"
        active={editor?.isActive('codeBlock')}
        onClick={() => editor?.chain().focus().toggleCodeBlock().run()}
      >
        {'</>'}
      </ToolbarButton>
      <ToolbarButton title="Link" onClick={setLink}>
        ↗
      </ToolbarButton>
      <span className="toolbar-spacer" />
      <ToolbarButton title="Undo" onClick={() => editor?.chain().focus().undo().run()}>
        ↶
      </ToolbarButton>
      <ToolbarButton title="Redo" onClick={() => editor?.chain().focus().redo().run()}>
        ↷
      </ToolbarButton>
      <button type="button" className="link small" onClick={() => void handleCopy()}>
        {copied ? 'Copied' : 'Copy text'}
      </button>
      <div className="export-menu-wrap" ref={exportMenuRef}>
        <button
          ref={exportButtonRef}
          type="button"
          className="toolbar-button export-toggle"
          aria-haspopup="menu"
          aria-expanded={exportOpen}
          onClick={toggleExportMenu}
        >
          Export <span aria-hidden="true">▾</span>
        </button>
        {exportOpen && exportPosition ? (
          <div
            className="export-menu"
            style={{ top: exportPosition.top, left: exportPosition.left }}
            role="menu"
            aria-label="Export format"
          >
            {EXPORT_OPTIONS.map((option) => (
              <button
                key={option.format}
                type="button"
                role="menuitem"
                className="export-menu-item"
                onClick={() => {
                  setExportOpen(false)
                  void handleExport(option.format)
                }}
              >
                {option.label}
              </button>
            ))}
          </div>
        ) : null}
      </div>
    </div>
  )
}

function ToolbarButton({
  title,
  active,
  onClick,
  children,
}: {
  title: string
  active?: boolean
  onClick: () => void
  children: ReactNode
}) {
  return (
    <button
      type="button"
      title={title}
      aria-label={title}
      className={`toolbar-button ${active ? 'active' : ''}`}
      onMouseDown={(event) => event.preventDefault()}
      onClick={onClick}
    >
      {children}
    </button>
  )
}
