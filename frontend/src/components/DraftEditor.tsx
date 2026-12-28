import { Extension } from '@tiptap/core'
import type { Editor, JSONContent } from '@tiptap/react'
import { EditorContent, useEditor } from '@tiptap/react'
import Link from '@tiptap/extension-link'
import Placeholder from '@tiptap/extension-placeholder'
import StarterKit from '@tiptap/starter-kit'
import type { Node as ProseMirrorNode } from '@tiptap/pm/model'
import { Plugin, TextSelection } from '@tiptap/pm/state'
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
import { applyRewrite } from '../lib/applyRewrite'
import { DiffDialog, HistoryDialog, OrganizeDialog } from './AIDialogs'

export type OutlineItem = {
  id: string
  level: number
  text: string
}

type Props = {
  documentId: string
  title: string
  sources: Source[]
  onRevealSource: (seqNo: number) => void
  onError: (message: string) => void
  onOutlineChange?: (items: OutlineItem[]) => void
}

export type DraftEditorHandle = {
  insertSource: (seqNo: number, text: string) => void
  scrollToBlock: (blockId: string) => void
  moveSection: (draggedBlockId: string, targetBlockId: string, position: 'before' | 'after') => void
  getArticleText: () => string
}

type SourceMatch = {
  seq_no: number
  confidence: number | null
}

type SelectionInfo = {
  pos: number
  origin: 'new' | 'source' | 'ai'
  sources: number[]
  sourceMatches: SourceMatch[]
}

type RewriteUnit = {
  pos: number
  text: string
  blockId: string
}

type RewriteChange = {
  pos: number
  original: string
  suggested: string
}

type RewriteSuggestion = {
  original: string
  suggested: string
  changes: RewriteChange[]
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

const EXPORT_OPTIONS: { format: ExportFormat; label: string }[] = [
  { format: 'markdown', label: 'Markdown (.md)' },
  { format: 'docx', label: 'Word (.docx)' },
  { format: 'pdf', label: 'PDF (.pdf)' },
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
              const list = Array.isArray(attributes.sources) ? (attributes.sources as number[]) : []
              if (list.length === 0) return {}
              const matches = readSourceMatches(attributes.sourceMatches)
              const confidenceBySeq = new Map(
                matches.map((match) => [match.seq_no, match.confidence]),
              )
              const label = list
                .map((seq) => {
                  const confidence = confidenceBySeq.get(seq)
                  return confidence != null ? `[${seq}] ${Math.round(confidence)}%` : `[${seq}]`
                })
                .join(' ')
              return {
                'data-sources': list.join(','),
                'data-source-label': label,
              }
            },
          },
          sourceMatches: {
            default: [],
            parseHTML: (element) => {
              const raw = element.getAttribute('data-source-matches')
              if (!raw) return []
              try {
                return readSourceMatches(JSON.parse(raw))
              } catch {
                return []
              }
            },
            renderHTML: (attributes) => {
              const matches = readSourceMatches(attributes.sourceMatches)
              if (matches.length === 0) return {}
              return { 'data-source-matches': JSON.stringify(matches) }
            },
          },
          provenanceLocked: {
            default: false,
            parseHTML: (element) => element.getAttribute('data-provenance-locked') === 'true',
            renderHTML: (attributes) =>
              attributes.provenanceLocked ? { 'data-provenance-locked': 'true' } : {},
          },
          attributionFooter: {
            default: false,
            parseHTML: (element) => element.getAttribute('data-attribution-footer') === 'true',
            renderHTML: (attributes) =>
              attributes.attributionFooter ? { 'data-attribution-footer': 'true' } : {},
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
  { documentId, title, sources, onRevealSource, onError, onOutlineChange }: Props,
  ref,
) {
  const [status, setStatus] = useState<SaveStatus>('idle')
  const [loadFailed, setLoadFailed] = useState(false)
  const [loadAttempt, setLoadAttempt] = useState(0)
  const [wordCount, setWordCount] = useState(0)
  const [selection, setSelection] = useState<SelectionInfo | null>(null)
  const [copied, setCopied] = useState(false)
  const [exportOpen, setExportOpen] = useState(false)
  const [exportPosition, setExportPosition] = useState<{
    top: number
    left: number
  } | null>(null)
  const [organize, setOrganize] = useState<OrganizeProposal | null>(null)
  const [suggestion, setSuggestion] = useState<RewriteSuggestion | null>(null)
  const [snapshots, setSnapshots] = useState<SnapshotSummary[] | null>(null)
  const [aiBusy, setAiBusy] = useState(false)
  const [notice, setNotice] = useState<string | null>(null)
  const abortRef = useRef<AbortController | null>(null)
  const loadedRef = useRef(false)
  const savingRef = useRef(false)
  const pendingRef = useRef(false)
  const timerRef = useRef<number | null>(null)
  const saveRef = useRef<((editor: Editor) => Promise<void>) | null>(null)
  const exportMenuRef = useRef<HTMLDivElement>(null)
  const exportButtonRef = useRef<HTMLButtonElement>(null)
  const onOutlineChangeRef = useRef(onOutlineChange)

  useEffect(() => {
    onOutlineChangeRef.current = onOutlineChange
  }, [onOutlineChange])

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
        const sent = serialize(editor)
        const saved = await saveDraft(documentId, sent)
        applyServerProvenance(editor, saved, sent)
        setSelection(readSelection(editor))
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
    // Read-only until the draft has loaded; anything typed earlier would be lost.
    editable: false,
    editorProps: {
      attributes: { class: 'prose-editor', 'aria-label': 'Draft editor' },
    },
    onUpdate: ({ editor: current, transaction }) => {
      setWordCount(countWords(current.getText()))
      if (transaction.getMeta('provenanceSync')) return
      onOutlineChangeRef.current?.(readOutline(current))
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
        const content = draftToContent(draft)

        editor.commands.setContent(content, { emitUpdate: false })
        loadedRef.current = true
        editor.setEditable(true, false)
        setLoadFailed(false)
        setWordCount(countWords(editor.getText()))
        setSelection(readSelection(editor))
        onOutlineChangeRef.current?.(readOutline(editor))
        setStatus(draft.blocks.length > 0 ? 'saved' : 'idle')
      })
      .catch((error: unknown) => {
        if (!cancelled) {
          setLoadFailed(true)
          onError(error instanceof Error ? error.message : String(error))
        }
      })

    return () => {
      cancelled = true
    }
  }, [documentId, editor, onError, loadAttempt])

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
        if (!loadedRef.current) {
          onError('The draft has not loaded yet, so the source was not inserted.')
          return
        }
        const paragraphs = sourceParagraphs(text)

        const nodes = paragraphs.map((part) => ({
          type: 'paragraph',
          attrs: {
            origin: 'source',
            sources: [seqNo],
            sourceMatches: [],
            provenanceLocked: true,
          },
          content: part ? [{ type: 'text', text: part }] : [],
        }))

        editor
          .chain()
          .focus('end')
          .insertContent(
            nodes.length > 0
              ? nodes
              : {
                  type: 'paragraph',
                  attrs: {
                    origin: 'source',
                    sources: [seqNo],
                    sourceMatches: [],
                    provenanceLocked: true,
                  },
                },
          )
          .run()
      },
      scrollToBlock(blockId: string) {
        if (!editor) return
        let targetPos: number | null = null
        editor.state.doc.forEach((node, offset) => {
          if (node.attrs.blockId === blockId) targetPos = offset
        })
        if (targetPos === null) return

        const dom = editor.view.nodeDOM(targetPos)
        if (dom instanceof HTMLElement) {
          dom.scrollIntoView({ behavior: 'smooth', block: 'center' })
        }
        const selection = TextSelection.near(editor.state.doc.resolve(targetPos + 1))
        editor.view.dispatch(editor.state.tr.setSelection(selection))
        editor.commands.focus()
      },
      moveSection(draggedBlockId: string, targetBlockId: string, position: 'before' | 'after') {
        if (!editor) return
        moveSection(editor, draggedBlockId, targetBlockId, position)
      },
      getArticleText() {
        return editor?.getText() ?? ''
      },
    }),
    [editor, onError],
  )

  function applyProvenance(origin: SelectionInfo['origin'], linked: number[]) {
    if (!editor || !selection) return
    const node = editor.state.doc.nodeAt(selection.pos)
    if (!node) return

    const sourceMatches = selection.sourceMatches.filter((match) => linked.includes(match.seq_no))
    const transaction = editor.state.tr.setNodeMarkup(selection.pos, undefined, {
      ...node.attrs,
      origin,
      sources: linked,
      sourceMatches,
      provenanceLocked: true,
    })
    editor.view.dispatch(transaction)
    setSelection({ ...selection, origin, sources: linked, sourceMatches })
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
    const content = draftToContent(draft)

    editor.commands.setContent(content, { emitUpdate: false })
    setWordCount(countWords(editor.getText()))
    setSelection(readSelection(editor))
    onOutlineChangeRef.current?.(readOutline(editor))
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
    return error instanceof DOMException
      ? error.name === 'AbortError'
      : error instanceof Error && error.name === 'AbortError'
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
      !window.confirm('Replace the current draft with a new AI draft? A snapshot is saved first.')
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

  function documentRewriteUnits(): RewriteUnit[] {
    if (!editor) return []
    ensureBlockIds(editor)

    const units: RewriteUnit[] = []
    const collect = (node: ProseMirrorNode, pos: number, blockId: string) => {
      if (node.isTextblock) {
        if (!['paragraph', 'heading', 'codeBlock'].includes(node.type.name)) return
        const text = node.textContent
        if (!text.trim()) return
        units.push({ pos, text, blockId })
        return
      }
      node.forEach((child, offset) => {
        collect(child, pos + 1 + offset, blockId)
      })
    }

    editor.state.doc.forEach((node, offset) => {
      const blockId = node.attrs.blockId as string | undefined
      if (!blockId) return
      collect(node, offset, blockId)
    })
    return units
  }

  async function rewriteUnits(
    units: RewriteUnit[],
    mode: 'grammar' | 'style',
    instruction: string | undefined,
    signal: AbortSignal,
  ): Promise<RewriteChange[]> {
    const results: { unit: RewriteUnit; rewritten: string }[] = new Array(units.length)
    let next = 0
    let failure: unknown = null

    async function worker() {
      while (!failure) {
        if (signal.aborted) {
          throw new DOMException('The request was aborted.', 'AbortError')
        }
        const index = next
        next += 1
        if (index >= units.length) return
        const unit = units[index]
        try {
          const result = await rewriteBlock(
            documentId,
            {
              block_id: unit.blockId,
              text: unit.text,
              mode,
              instruction,
            },
            signal,
          )
          results[index] = { unit, rewritten: result.rewritten }
        } catch (error) {
          failure = error
          return
        }
      }
    }

    const workerCount = Math.min(4, units.length)
    await Promise.all(Array.from({ length: workerCount }, () => worker()))
    if (failure) throw failure

    return results
      .filter(({ unit, rewritten }) => rewritten.trim() !== unit.text.trim())
      .map(({ unit, rewritten }) => ({
        pos: unit.pos,
        original: unit.text,
        suggested: rewritten,
      }))
  }

  async function runRewrite(mode: 'grammar' | 'style') {
    if (!editor) return

    let units: RewriteUnit[]
    let instruction: string | undefined

    if (mode === 'grammar') {
      units = documentRewriteUnits()
      if (units.length === 0) {
        setNotice('There is no text to check.')
        return
      }
    } else {
      const target = currentBlockForRewrite()
      if (!target) return
      units = [{ pos: target.pos, text: target.text, blockId: target.id }]

      const answer = window.prompt(
        'How should this block change?',
        'More concise and clear, preserving my voice',
      )
      if (answer === null) return
      instruction = answer.trim() || undefined
    }

    if (!(await flushDraft())) return

    const controller = startRequest()
    try {
      const changes = await rewriteUnits(units, mode, instruction, controller.signal)

      if (changes.length === 0) {
        setNotice('No changes were suggested.')
        return
      }

      setSuggestion({
        original: changes.map((change) => change.original).join('\n\n'),
        suggested: changes.map((change) => change.suggested).join('\n\n'),
        changes,
      })
    } catch (error) {
      if (!isAbortError(error)) {
        controller.abort()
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
      const changes = [...suggestion.changes].sort((a, b) => b.pos - a.pos)
      for (const change of changes) {
        const node = editor.state.doc.nodeAt(change.pos)
        if (!node || node.textContent !== change.original) {
          throw new Error('The block changed while the suggestion was open. Try again.')
        }
      }

      const transaction = editor.state.tr
      for (const change of changes) {
        const node = editor.state.doc.nodeAt(change.pos)
        if (!node) {
          throw new Error('The block changed while the suggestion was open. Try again.')
        }
        applyRewrite(transaction, change.pos, change.suggested)
      }
      editor.view.dispatch(transaction)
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
    if (!window.confirm('Restore this snapshot? The current draft is snapshotted first.')) {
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
    ? selection.sources.filter((seqNo) => !sources.some((source) => source.seq_no === seqNo))
    : []

  if (loadFailed) {
    return (
      <section className="editor-shell" aria-label="Draft">
        <div className="ai-notice" role="alert">
          <span>
            This draft could not be loaded. Editing is off so that nothing you write is lost.
          </span>
          <button
            type="button"
            className="link small"
            onClick={() => setLoadAttempt((attempt) => attempt + 1)}
          >
            Try again
          </button>
        </div>
      </section>
    )
  }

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
                const confidence = linked
                  ? selection.sourceMatches.find((match) => match.seq_no === source.seq_no)
                      ?.confidence
                  : null
                return (
                  <button
                    type="button"
                    key={source.id}
                    className={`chip ${linked ? 'active' : ''}`}
                    onClick={() => toggleSource(source.seq_no)}
                    title={`Toggle source ${source.seq_no}: ${source.original_name}${
                      confidence != null ? ` (${Math.round(confidence)}% word match)` : ''
                    }`}
                  >
                    {source.seq_no}
                    {confidence != null ? (
                      <>
                        {' '}
                        <span className="chip-confidence">{Math.round(confidence)}%</span>
                      </>
                    ) : null}
                  </button>
                )
              })}
              {unresolved.map((seqNo) => (
                <span key={seqNo} className="chip unresolved" title="Source deleted">
                  [{seqNo}]
                </span>
              ))}
              {sources.length === 0 ? <span className="muted small">no sources yet</span> : null}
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

function sourceParagraphs(text: string): string[] {
  return text
    .replace(/\r\n?/g, '\n')
    .split(/\n{2,}/)
    .map((part) =>
      part
        .trim()
        .replace(/\s*\n\s*/g, (match, offset: number, whole: string) => {
          const next = whole.charAt(offset + match.length)
          return /^[.,;:!?)\]}%]/.test(next) ? '' : ' '
        })
        .replace(/[ \t]+([.,;:!?])/g, '$1')
        .trim(),
    )
    .filter(Boolean)
}

function readOutline(editor: Editor): OutlineItem[] {
  const items: OutlineItem[] = []
  editor.state.doc.forEach((node) => {
    if (node.type.name !== 'heading') return
    const id = node.attrs.blockId as string | null
    const text = node.textContent.trim()
    if (!id || !text) return
    const level = Number(node.attrs.level)
    items.push({
      id,
      level: Number.isFinite(level) ? Math.min(6, Math.max(1, level)) : 1,
      text,
    })
  })
  return items
}

type TopLevelBlock = {
  node: ProseMirrorNode
  offset: number
  headingLevel: number | null
}

function headingLevel(node: TopLevelBlock['node']): number | null {
  if (node.type.name !== 'heading') return null
  const level = Number(node.attrs.level)
  return Number.isFinite(level) ? Math.min(6, Math.max(1, level)) : 1
}

function moveSection(
  editor: Editor,
  draggedBlockId: string,
  targetBlockId: string,
  position: 'before' | 'after',
) {
  if (draggedBlockId === targetBlockId) return

  const blocks: TopLevelBlock[] = []
  editor.state.doc.forEach((node, offset) => {
    blocks.push({ node, offset, headingLevel: headingLevel(node) })
  })

  const draggedIndex = blocks.findIndex(
    (block) => block.headingLevel !== null && block.node.attrs.blockId === draggedBlockId,
  )
  const targetIndex = blocks.findIndex(
    (block) => block.headingLevel !== null && block.node.attrs.blockId === targetBlockId,
  )
  if (draggedIndex === -1 || targetIndex === -1) return

  const draggedLevel = blocks[draggedIndex].headingLevel!
  let draggedEnd = draggedIndex + 1
  while (
    draggedEnd < blocks.length &&
    (blocks[draggedEnd].headingLevel === null || blocks[draggedEnd].headingLevel! > draggedLevel)
  ) {
    draggedEnd += 1
  }

  if (targetIndex >= draggedIndex && targetIndex < draggedEnd) return

  const targetLevel = blocks[targetIndex].headingLevel!
  let targetEnd = targetIndex + 1
  while (
    targetEnd < blocks.length &&
    (blocks[targetEnd].headingLevel === null || blocks[targetEnd].headingLevel! > targetLevel)
  ) {
    targetEnd += 1
  }

  const docSize = editor.state.doc.content.size
  const startPos = blocks[draggedIndex].offset
  const endPos = draggedEnd < blocks.length ? blocks[draggedEnd].offset : docSize
  const boundaryIndex = position === 'before' ? targetIndex : targetEnd
  const boundaryPos = boundaryIndex < blocks.length ? blocks[boundaryIndex].offset : docSize
  const sectionSize = endPos - startPos
  const insertionPos = boundaryPos >= endPos ? boundaryPos - sectionSize : boundaryPos

  if (insertionPos === startPos) return

  const slice = editor.state.doc.slice(startPos, endPos)
  const transaction = editor.state.tr
  transaction.delete(startPos, endPos)
  transaction.insert(insertionPos, slice.content)
  editor.view.dispatch(transaction)
}

function readSourceMatches(value: unknown): SourceMatch[] {
  if (!Array.isArray(value)) return []
  const matches: SourceMatch[] = []
  for (const entry of value) {
    if (!entry || typeof entry !== 'object') continue
    const record = entry as Record<string, unknown>
    const seqNo = Number(record.seq_no)
    if (!Number.isFinite(seqNo)) continue
    const rawConfidence = record.confidence
    const confidence =
      typeof rawConfidence === 'number' && Number.isFinite(rawConfidence) ? rawConfidence : null
    matches.push({ seq_no: seqNo, confidence })
  }
  return matches
}

function sourceMatchesFromBlock(block: Draft['blocks'][number]): SourceMatch[] {
  return block.sources.map((source) => ({
    seq_no: source.seq_no,
    confidence: source.confidence ?? null,
  }))
}

function draftToContent(draft: Draft): JSONContent {
  if (draft.blocks.length === 0) {
    return { type: 'doc', content: [{ type: 'paragraph' }] }
  }

  return {
    type: 'doc',
    content: draft.blocks.map((block) => {
      const content = block.content as JSONContent
      return {
        ...content,
        attrs: {
          ...(content.attrs ?? {}),
          blockId: block.id,
          origin: block.origin,
          sources: block.sources.map((source) => source.seq_no),
          sourceMatches: sourceMatchesFromBlock(block),
          provenanceLocked: Boolean(block.provenance_locked),
        },
      }
    }),
  }
}

function applyServerProvenance(editor: Editor, draft: Draft, sent: DraftBlockInput[]) {
  const byId = new Map(draft.blocks.map((block) => [block.id, block]))
  const sentById = new Map(sent.map((block) => [block.id, block]))
  const transaction = editor.state.tr
  let changed = false
  const footerUpdates: {
    offset: number
    node: ProseMirrorNode
    attrs: Record<string, unknown>
    text: string
  }[] = []

  editor.state.doc.forEach((node, offset) => {
    const block = byId.get(node.attrs.blockId as string)
    if (!block) return

    const sources = block.sources.map((source) => source.seq_no)
    const sourceMatches = sourceMatchesFromBlock(block)
    const provenanceLocked = Boolean(block.provenance_locked)
    const currentSources = Array.isArray(node.attrs.sources) ? (node.attrs.sources as number[]) : []
    const currentMatches = readSourceMatches(node.attrs.sourceMatches)

    // Changed while the save was running: this reply is out of date, and the
    // next save will carry the newer choice.
    const sentBlock = sentById.get(block.id)
    if (
      !sentBlock ||
      sentBlock.origin !== node.attrs.origin ||
      Boolean(sentBlock.provenance_locked) !== Boolean(node.attrs.provenanceLocked) ||
      JSON.stringify(sentBlock.sources) !== JSON.stringify(currentSources)
    ) {
      return
    }

    const attrs = {
      ...node.attrs,
      origin: block.origin,
      sources,
      sourceMatches,
      provenanceLocked,
    }

    const blockAttrs = (block.content as { attrs?: Record<string, unknown> }).attrs
    if (blockAttrs?.attributionFooter === true) {
      const text = extractNodeText(block.content)
      if (text && node.textContent !== text) {
        footerUpdates.push({ offset, node, attrs, text })
        changed = true
        return
      }
    }

    if (
      node.attrs.origin === block.origin &&
      JSON.stringify(currentSources) === JSON.stringify(sources) &&
      JSON.stringify(currentMatches) === JSON.stringify(sourceMatches) &&
      Boolean(node.attrs.provenanceLocked) === provenanceLocked
    ) {
      return
    }

    transaction.setNodeMarkup(offset, undefined, attrs)
    changed = true
  })

  for (const update of footerUpdates.sort((a, b) => b.offset - a.offset)) {
    const content = update.text ? editor.schema.text(update.text) : null
    const replacement = update.node.type.create(update.attrs, content)
    transaction.replaceWith(update.offset, update.offset + update.node.nodeSize, replacement)
  }

  if (!changed) return
  transaction.setMeta('provenanceSync', true)
  editor.view.dispatch(transaction)
}

function extractNodeText(value: unknown): string {
  if (!value || typeof value !== 'object') return ''
  const node = value as {
    type?: string
    text?: string
    content?: unknown
  }
  if (node.type === 'text' && typeof node.text === 'string') return node.text
  if (Array.isArray(node.content)) {
    return node.content.map(extractNodeText).join('')
  }
  return ''
}

function readSelection(editor: Editor): SelectionInfo | null {
  const { from } = editor.state.selection
  const resolved = editor.state.doc.resolve(from)
  if (resolved.depth < 1) return null

  const pos = resolved.before(1)
  const node = editor.state.doc.nodeAt(pos)
  if (!node) return null

  const origin =
    node.attrs.origin === 'source' || node.attrs.origin === 'ai' ? node.attrs.origin : 'new'

  return {
    pos,
    origin,
    sources: Array.isArray(node.attrs.sources) ? (node.attrs.sources as number[]) : [],
    sourceMatches: readSourceMatches(node.attrs.sourceMatches),
  }
}

function serialize(editor: Editor): DraftBlockInput[] {
  ensureBlockIds(editor)
  const document = editor.getJSON()

  return (document.content ?? []).map((node) => {
    const attrs = { ...(node.attrs ?? {}) }
    if (!attrs.blockId) attrs.blockId = newId()

    const origin = attrs.origin === 'source' || attrs.origin === 'ai' ? attrs.origin : 'new'
    const sources = Array.isArray(attrs.sources)
      ? (attrs.sources as number[]).map(Number).filter(Number.isFinite)
      : []

    return {
      id: attrs.blockId as string,
      block_type: node.type ?? 'paragraph',
      content: { ...node, attrs } as Record<string, unknown>,
      origin,
      sources,
      provenance_locked: Boolean(attrs.provenanceLocked),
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
