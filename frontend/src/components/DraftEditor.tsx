import { Extension } from '@tiptap/core'
import type { Editor, JSONContent } from '@tiptap/react'
import { EditorContent, useEditor } from '@tiptap/react'
import Link from '@tiptap/extension-link'
import Placeholder from '@tiptap/extension-placeholder'
import StarterKit from '@tiptap/starter-kit'
import { Plugin } from '@tiptap/pm/state'
import {
  forwardRef,
  useCallback,
  useEffect,
  useImperativeHandle,
  useRef,
  useState,
  type ReactNode,
} from 'react'
import {
  createSnapshot,
  exportDocument,
  generateDraft,
  getDraft,
  listSnapshots,
  organizeSources,
  restoreSnapshot,
  rewriteBlock,
  saveDraft,
  type Draft,
  type DraftBlockInput,
  type ExportFormat,
  type OrganizeProposal,
  type OutlineSection,
  type SnapshotSummary,
  type Source,
} from '../api'
import { DiffDialog, HistoryDialog, OrganizeDialog } from './AIDialogs'

type Props = {
  documentId: string
  title: string
  sources: Source[]
  onRevealSource: (seqNo: number) => void
  onError: (message: string) => void
}

export type DraftEditorHandle = {
  insertSource: (seqNo: number, text: string) => void
}

type SelectionInfo = {
  pos: number
  origin: 'new' | 'source' | 'ai'
  sources: number[]
}

type SaveStatus = 'idle' | 'dirty' | 'saving' | 'saved' | 'error'

const BLOCK_TYPES = [
  'paragraph',
  'heading',
  'blockquote',
  'bulletList',
  'orderedList',
  'listItem',
  'codeBlock',
]

function newId(): string {
  if (typeof crypto !== 'undefined' && 'randomUUID' in crypto) {
    return crypto.randomUUID()
  }
  return `block-${Date.now()}-${Math.random().toString(16).slice(2)}`
}

const Provenance = Extension.create({
  name: 'provenance',
  addGlobalAttributes() {
    return [
      {
        types: BLOCK_TYPES,
        attributes: {
          blockId: {
            default: null,
            parseHTML: (element) => element.getAttribute('data-block-id'),
            renderHTML: (attributes) =>
              attributes.blockId ? { 'data-block-id': attributes.blockId } : {},
          },
          origin: {
            default: 'new',
            parseHTML: (element) => element.getAttribute('data-origin') ?? 'new',
            renderHTML: (attributes) => ({
              'data-origin': attributes.origin ?? 'new',
            }),
          },
          sources: {
            default: [],
            parseHTML: (element) => {
              const raw = element.getAttribute('data-sources') ?? ''
              return raw
                .split(',')
                .map((value) => Number(value))
                .filter((value) => Number.isFinite(value))
            },
            renderHTML: (attributes) => {
              const list = Array.isArray(attributes.sources)
                ? (attributes.sources as number[])
                : []
              if (list.length === 0) return {}
              return {
                'data-sources': list.join(','),
                'data-source-label': list.map((seq) => `[${seq}]`).join(''),
              }
            },
          },
        },
      },
    ]
  },
})

const EnsureBlockIds = Extension.create({
  name: 'ensureBlockIds',
  addProseMirrorPlugins() {
    return [
      new Plugin({
        appendTransaction: (transactions, _oldState, newState) => {
          if (!transactions.some((transaction) => transaction.docChanged)) {
            return null
          }
          const transaction = newState.tr
          let changed = false
          newState.doc.forEach((node, offset) => {
            if (!node.attrs.blockId) {
              transaction.setNodeMarkup(offset, undefined, {
                ...node.attrs,
                blockId: newId(),
              })
              changed = true
            }
          })
          return changed ? transaction : null
        },
      }),
    ]
  },
})

export const DraftEditor = forwardRef(function DraftEditor(
  { documentId, title, sources, onRevealSource, onError }: Props,
  ref,
) {
  const [status, setStatus] = useState<SaveStatus>('idle')
  const [wordCount, setWordCount] = useState(0)
  const [selection, setSelection] = useState<SelectionInfo | null>(null)
  const [copied, setCopied] = useState(false)
  const [appendSources, setAppendSources] = useState(false)
  const [organize, setOrganize] = useState<OrganizeProposal | null>(null)
  const [suggestion, setSuggestion] = useState<{
    original: string
    suggested: string
    pos: number
  } | null>(null)
  const [snapshots, setSnapshots] = useState<SnapshotSummary[] | null>(null)
  const [aiBusy, setAiBusy] = useState(false)
  const [notice, setNotice] = useState<string | null>(null)
  const abortRef = useRef<AbortController | null>(null)
  const loadedRef = useRef(false)
  const savingRef = useRef(false)
  const pendingRef = useRef(false)
  const timerRef = useRef<number | null>(null)
  const saveRef = useRef<((editor: Editor) => Promise<void>) | null>(null)

  const save = useCallback(
    async (editor: Editor) => {
      if (!loadedRef.current) return
      if (savingRef.current) {
        pendingRef.current = true
        return
      }
      savingRef.current = true
      setStatus('saving')
      try {
        await saveDraft(documentId, serialize(editor))
        setStatus('saved')
      } catch (error) {
        setStatus('error')
        onError(error instanceof Error ? error.message : String(error))
      } finally {
        savingRef.current = false
        if (pendingRef.current) {
          pendingRef.current = false
          void saveRef.current?.(editor)
        }
      }
    },
    [documentId, onError],
  )

  useEffect(() => {
    saveRef.current = save
  }, [save])

  const scheduleSave = useCallback(
    (editor: Editor) => {
      if (!loadedRef.current) return
      setStatus('dirty')
      if (timerRef.current) window.clearTimeout(timerRef.current)
      timerRef.current = window.setTimeout(() => {
        timerRef.current = null
        void save(editor)
      }, 900)
    },
    [save],
  )

  const editor = useEditor({
    extensions: [
      StarterKit,
      Link.configure({ openOnClick: false, autolink: true }),
      Placeholder.configure({
        placeholder: 'Start writing, or insert a source from the sources panel…',
      }),
      Provenance,
      EnsureBlockIds,
    ],
    content: { type: 'doc', content: [{ type: 'paragraph' }] },
    editorProps: {
      attributes: { class: 'prose-editor', 'aria-label': 'Draft editor' },
    },
    onUpdate: ({ editor: current }) => {
      setWordCount(countWords(current.getText()))
      scheduleSave(current)
    },
    onSelectionUpdate: ({ editor: current }) => {
      setSelection(readSelection(current))
    },
  })

  useEffect(() => {
    if (!editor) return
    let cancelled = false
    loadedRef.current = false

    getDraft(documentId)
      .then((draft) => {
        if (cancelled) return
        const content: JSONContent =
          draft.blocks.length > 0
            ? {
                type: 'doc',
                content: draft.blocks.map(
                  (block) => block.content as JSONContent,
                ),
              }
            : { type: 'doc', content: [{ type: 'paragraph' }] }

        editor.commands.setContent(content, false)
        loadedRef.current = true
        setWordCount(countWords(editor.getText()))
        setSelection(readSelection(editor))
        setStatus(draft.blocks.length > 0 ? 'saved' : 'idle')
      })
      .catch((error: unknown) => {
        if (!cancelled) {
          onError(error instanceof Error ? error.message : String(error))
        }
      })

    return () => {
      cancelled = true
    }
  }, [documentId, editor, onError])

  useEffect(() => {
    return () => {
      if (timerRef.current) window.clearTimeout(timerRef.current)
      if (editor && loadedRef.current) {
        try {
          void saveDraft(documentId, serialize(editor)).catch(() => {})
        } catch {
          // The editor may already be torn down; ignore.
        }
      }
    }
  }, [documentId, editor])

  useImperativeHandle(
    ref,
    () => ({
      insertSource(seqNo: number, text: string) {
        if (!editor) return
        const paragraphs = text
          .split(/\n{2,}/)
          .map((part) => part.trim())
          .filter(Boolean)

        const nodes = paragraphs.map((part) => ({
          type: 'paragraph',
          attrs: { origin: 'source', sources: [seqNo] },
          content: part
            ? [{ type: 'text', text: part.replace(/\s*\n\s*/g, ' ') }]
            : [],
        }))

        editor
          .chain()
          .focus('end')
          .insertContent(
            nodes.length > 0
              ? nodes
              : {
                  type: 'paragraph',
                  attrs: { origin: 'source', sources: [seqNo] },
                },
          )
          .run()
      },
    }),
    [editor],
  )

  function applyProvenance(origin: SelectionInfo['origin'], linked: number[]) {
    if (!editor || !selection) return
    const node = editor.state.doc.nodeAt(selection.pos)
    if (!node) return

    const transaction = editor.state.tr.setNodeMarkup(
      selection.pos,
      undefined,
      { ...node.attrs, origin, sources: linked },
    )
    editor.view.dispatch(transaction)
    setSelection({ ...selection, origin, sources: linked })
  }

  function toggleSource(seqNo: number) {
    if (!selection) return
    const linked = selection.sources.includes(seqNo)
    const next = linked
      ? selection.sources.filter((value) => value !== seqNo)
      : [...selection.sources, seqNo].sort((a, b) => a - b)
    applyProvenance(next.length > 0 ? 'source' : 'new', next)
  }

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
      const blob = await exportDocument(documentId, format, appendSources)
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

  useEffect(() => {
    return () => {
      abortRef.current?.abort()
    }
  }, [])

  async function flushDraft(): Promise<boolean> {
    if (!editor || !loadedRef.current) return true
    if (timerRef.current) {
      window.clearTimeout(timerRef.current)
      timerRef.current = null
    }
    try {
      await saveDraft(documentId, serialize(editor))
      return true
    } catch (error) {
      onError(error instanceof Error ? error.message : String(error))
      return false
    }
  }

  function applyDraft(draft: Draft) {
    if (!editor) return
    const content: JSONContent =
      draft.blocks.length > 0
        ? {
            type: 'doc',
            content: draft.blocks.map((block) => block.content as JSONContent),
          }
        : { type: 'doc', content: [{ type: 'paragraph' }] }

    editor.commands.setContent(content, false)
    setWordCount(countWords(editor.getText()))
    setSelection(readSelection(editor))
    setStatus('saved')
  }

  function startRequest(): AbortController {
    abortRef.current?.abort()
    const controller = new AbortController()
    abortRef.current = controller
    setAiBusy(true)
    setNotice(null)
    return controller
  }

  function finishRequest() {
    setAiBusy(false)
    abortRef.current = null
  }

  function cancelAi() {
    abortRef.current?.abort()
    abortRef.current = null
    setAiBusy(false)
  }

  function isAbortError(error: unknown): boolean {
    return (
      error instanceof DOMException
        ? error.name === 'AbortError'
        : error instanceof Error && error.name === 'AbortError'
    )
  }

  async function runOrganize() {
    const controller = startRequest()
    try {
      setOrganize(await organizeSources(documentId, controller.signal))
    } catch (error) {
      if (!isAbortError(error)) {
        onError(error instanceof Error ? error.message : String(error))
      }
    } finally {
      finishRequest()
    }
  }

  async function runGenerate(outline?: OutlineSection[]) {
    if (!editor) return
    if (
      editor.getText().trim() &&
      !window.confirm(
        'Replace the current draft with a new AI draft? A snapshot is saved first.',
      )
    ) {
      return
    }

    if (!(await flushDraft())) return

    const controller = startRequest()
    try {
      const result = await generateDraft(documentId, outline, controller.signal)
      applyDraft(result.draft)
      setOrganize(null)
      setNotice(
        result.warnings.length > 0
          ? result.warnings.join(' ')
          : 'Draft generated from your sources.',
      )
    } catch (error) {
      if (!isAbortError(error)) {
        onError(error instanceof Error ? error.message : String(error))
      }
    } finally {
      finishRequest()
    }
  }

  function currentBlockForRewrite(): {
    pos: number
    size: number
    text: string
    id: string
  } | null {
    if (!editor) return null
    ensureBlockIds(editor)

    const { from } = editor.state.selection
    const resolved = editor.state.doc.resolve(from)
    if (resolved.depth < 1) return null

    const pos = resolved.before(1)
    const node = editor.state.doc.nodeAt(pos)
    if (!node) return null

    if (!['paragraph', 'heading', 'codeBlock'].includes(node.type.name)) {
      onError('Select a paragraph, heading, or code block to rewrite.')
      return null
    }

    const blockId = node.attrs.blockId as string | undefined
    if (!blockId) {
      onError('This block is not ready yet; try again in a moment.')
      return null
    }

    return { pos, size: node.nodeSize, text: node.textContent, id: blockId }
  }

  async function runRewrite(mode: 'grammar' | 'style') {
    if (!editor) return
    const target = currentBlockForRewrite()
    if (!target) return

    let instruction: string | undefined
    if (mode === 'style') {
      const answer = window.prompt(
        'How should this block change?',
        'More concise and clear, preserving my voice',
      )
      if (answer === null) return
      instruction = answer.trim() || undefined
    }

    const controller = startRequest()
    try {
      const result = await rewriteBlock(
        documentId,
        {
          block_id: target.id,
          text: target.text,
          mode,
          instruction,
        },
        controller.signal,
      )

      if (result.rewritten.trim() === target.text.trim()) {
        setNotice('No changes were suggested.')
        return
      }

      setSuggestion({
        original: target.text,
        suggested: result.rewritten,
        pos: target.pos,
      })
    } catch (error) {
      if (!isAbortError(error)) {
        onError(error instanceof Error ? error.message : String(error))
      }
    } finally {
      finishRequest()
    }
  }

  async function acceptRewrite() {
    if (!editor || !suggestion) return
    if (!(await flushDraft())) return

    setAiBusy(true)
    try {
      await createSnapshot(documentId, 'before AI rewrite')
      const node = editor.state.doc.nodeAt(suggestion.pos)
      if (!node || node.textContent !== suggestion.original) {
        throw new Error('The block changed while the suggestion was open. Try again.')
      }

      const content = suggestion.suggested
        ? editor.schema.text(suggestion.suggested)
        : null
      const replacement = node.type.create({ ...node.attrs }, content)
      editor.view.dispatch(
        editor.state.tr.replaceWith(
          suggestion.pos,
          suggestion.pos + node.nodeSize,
          replacement,
        ),
      )
      setSuggestion(null)
      setNotice('Rewrite applied. The previous draft was snapshotted.')
    } catch (error) {
      onError(error instanceof Error ? error.message : String(error))
    } finally {
      setAiBusy(false)
    }
  }

  async function openHistory() {
    setAiBusy(true)
    try {
      setSnapshots(await listSnapshots(documentId))
    } catch (error) {
      onError(error instanceof Error ? error.message : String(error))
    } finally {
      setAiBusy(false)
    }
  }

  async function handleRestore(snapshotId: string) {
    if (
      !window.confirm(
        'Restore this snapshot? The current draft is snapshotted first.',
      )
    ) {
      return
    }
    if (!(await flushDraft())) return

    setAiBusy(true)
    try {
      const draft = await restoreSnapshot(documentId, snapshotId)
      applyDraft(draft)
      setSnapshots(null)
      setNotice('Snapshot restored.')
    } catch (error) {
      onError(error instanceof Error ? error.message : String(error))
    } finally {
      setAiBusy(false)
    }
  }

  const unresolved = selection
    ? selection.sources.filter(
        (seqNo) => !sources.some((source) => source.seq_no === seqNo),
      )
    : []

  return (
    <section className="editor-shell" aria-label="Draft">
      {notice ? (
        <div className="ai-notice" role="status">
          <span>{notice}</span>
          <button type="button" className="link small" onClick={() => setNotice(null)}>
            Dismiss
          </button>
        </div>
      ) : null}

      <div className="ai-bar">
        <span className="ai-label">AI</span>
        <button
          type="button"
          className="link small"
          disabled={aiBusy}
          onClick={() => void runOrganize()}
        >
          Organize notes
        </button>
        <button
          type="button"
          className="link small"
          disabled={aiBusy}
          onClick={() => void runGenerate()}
        >
          Generate draft
        </button>
        <button
          type="button"
          className="link small"
          disabled={aiBusy}
          onClick={() => void runRewrite('grammar')}
        >
          Fix grammar
        </button>
        <button
          type="button"
          className="link small"
          disabled={aiBusy}
          onClick={() => void runRewrite('style')}
        >
          Style…
        </button>
        <span className="toolbar-spacer" />
        <button
          type="button"
          className="link small"
          disabled={aiBusy}
          onClick={() => void openHistory()}
        >
          History
        </button>
        {aiBusy ? (
          <button type="button" className="link small" onClick={cancelAi}>
            Cancel
          </button>
        ) : null}
      </div>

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
        <ToolbarButton
          title="Undo"
          onClick={() => editor?.chain().focus().undo().run()}
        >
          ↶
        </ToolbarButton>
        <ToolbarButton
          title="Redo"
          onClick={() => editor?.chain().focus().redo().run()}
        >
          ↷
        </ToolbarButton>
        <button type="button" className="link small" onClick={() => void handleCopy()}>
          {copied ? 'Copied' : 'Copy text'}
        </button>
        <label className="toolbar-check small" title="Append a list of sources">
          <input
            type="checkbox"
            checked={appendSources}
            onChange={(event) => setAppendSources(event.target.checked)}
          />
          sources
        </label>
        <button
          type="button"
          className="link small"
          onClick={() => void handleExport('markdown')}
        >
          .md
        </button>
        <button
          type="button"
          className="link small"
          onClick={() => void handleExport('docx')}
        >
          .docx
        </button>
        <button
          type="button"
          className="link small"
          onClick={() => void handleExport('pdf')}
        >
          .pdf
        </button>
      </div>

      <div className="editor-body">
        <EditorContent editor={editor} />
      </div>

      <div className="editor-status">
        <span className={`save-state ${status}`} aria-live="polite">
          {status === 'saving'
            ? 'Saving…'
            : status === 'dirty'
              ? 'Unsaved changes'
              : status === 'error'
                ? 'Save failed'
                : 'Saved'}
        </span>
        <span className="muted small">
          {wordCount} word{wordCount === 1 ? '' : 's'}
        </span>
      </div>

      <div className="provenance-bar">
        {selection ? (
          <>
            <span className="muted small">Selected block</span>
            <span className={`badge ${selection.origin}`}>{selection.origin}</span>

            <span className="muted small">Sources:</span>
            <div className="chips">
              {sources.map((source) => {
                const linked = selection.sources.includes(source.seq_no)
                return (
                  <button
                    type="button"
                    key={source.id}
                    className={`chip ${linked ? 'active' : ''}`}
                    onClick={() => toggleSource(source.seq_no)}
                    title={`Toggle source ${source.seq_no}: ${source.original_name}`}
                  >
                    {source.seq_no}
                  </button>
                )
              })}
              {unresolved.map((seqNo) => (
                <span key={seqNo} className="chip unresolved" title="Source deleted">
                  [{seqNo}]
                </span>
              ))}
              {sources.length === 0 ? (
                <span className="muted small">no sources yet</span>
              ) : null}
            </div>

            {selection.origin !== 'new' ? (
              <button
                type="button"
                className="link small"
                onClick={() => applyProvenance('new', [])}
              >
                Mark as new
              </button>
            ) : null}

            {selection.sources.map((seqNo) => (
              <button
                type="button"
                key={seqNo}
                className="link small"
                onClick={() => onRevealSource(seqNo)}
              >
                Show [{seqNo}]
              </button>
            ))}
          </>
        ) : (
          <span className="muted small">
            Place the cursor in a block to see and edit its sources.
          </span>
        )}
      </div>

      {organize ? (
        <OrganizeDialog
          proposal={organize}
          busy={aiBusy}
          onGenerate={(sections) => void runGenerate(sections)}
          onClose={() => setOrganize(null)}
        />
      ) : null}

      {suggestion ? (
        <DiffDialog
          original={suggestion.original}
          suggested={suggestion.suggested}
          busy={aiBusy}
          onAccept={() => void acceptRewrite()}
          onReject={() => setSuggestion(null)}
        />
      ) : null}

      {snapshots ? (
        <HistoryDialog
          snapshots={snapshots}
          busy={aiBusy}
          onRestore={(snapshotId) => void handleRestore(snapshotId)}
          onClose={() => setSnapshots(null)}
        />
      ) : null}
    </section>
  )
})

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

function countWords(text: string): number {
  const trimmed = text.trim()
  return trimmed ? trimmed.split(/\s+/).length : 0
}

function readSelection(editor: Editor): SelectionInfo | null {
  const { from } = editor.state.selection
  const resolved = editor.state.doc.resolve(from)
  if (resolved.depth < 1) return null

  const pos = resolved.before(1)
  const node = editor.state.doc.nodeAt(pos)
  if (!node) return null

  const origin =
    node.attrs.origin === 'source' || node.attrs.origin === 'ai'
      ? node.attrs.origin
      : 'new'

  return {
    pos,
    origin,
    sources: Array.isArray(node.attrs.sources)
      ? (node.attrs.sources as number[])
      : [],
  }
}

function serialize(editor: Editor): DraftBlockInput[] {
  ensureBlockIds(editor)
  const document = editor.getJSON()

  return (document.content ?? []).map((node) => {
    const attrs = { ...(node.attrs ?? {}) }
    if (!attrs.blockId) attrs.blockId = newId()

    const origin =
      attrs.origin === 'source' || attrs.origin === 'ai' ? attrs.origin : 'new'
    const sources = Array.isArray(attrs.sources)
      ? (attrs.sources as number[]).map(Number).filter(Number.isFinite)
      : []

    return {
      id: attrs.blockId as string,
      block_type: node.type ?? 'paragraph',
      content: { ...node, attrs } as Record<string, unknown>,
      origin,
      sources,
    }
  })
}

function ensureBlockIds(editor: Editor) {
  const { doc } = editor.state
  const transaction = editor.state.tr
  const seen = new Set<string>()
  let changed = false

  doc.forEach((node, offset) => {
    let blockId = node.attrs.blockId as string | null
    if (!blockId || seen.has(blockId)) {
      blockId = newId()
      transaction.setNodeMarkup(offset, undefined, {
        ...node.attrs,
        blockId,
      })
      changed = true
    }
    seen.add(blockId)
  })

  if (changed) editor.view.dispatch(transaction)
}
