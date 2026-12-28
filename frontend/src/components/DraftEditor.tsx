import type { Editor } from '@tiptap/react'
import { EditorContent, useEditor } from '@tiptap/react'
import Link from '@tiptap/extension-link'
import Placeholder from '@tiptap/extension-placeholder'
import StarterKit from '@tiptap/starter-kit'
import { TextSelection } from '@tiptap/pm/state'
import { forwardRef, useCallback, useEffect, useImperativeHandle, useRef, useState } from 'react'
import { getDraft, saveDraft, type Draft, type Source } from '../api'
import { DiffDialog, HistoryDialog, OrganizeDialog } from './AIDialogs'
import { AiBar } from './draft/AiBar'
import {
  applyServerProvenance,
  countWords,
  draftToContent,
  readSelection,
  serialize,
  sourceParagraphs,
  type SelectionInfo,
} from './draft/document'
import { EditorToolbar } from './draft/EditorToolbar'
import { moveSection, readOutline, type OutlineItem } from './draft/outline'
import { EnsureBlockIds, Provenance } from './draft/provenance'
import { ProvenanceBar } from './draft/ProvenanceBar'
import { useDraftAi } from './draft/useDraftAi'

export type { OutlineItem }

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

type SaveStatus = 'idle' | 'dirty' | 'saving' | 'saved' | 'error'

export const DraftEditor = forwardRef(function DraftEditor(
  { documentId, title, sources, onRevealSource, onError, onOutlineChange }: Props,
  ref,
) {
  const [status, setStatus] = useState<SaveStatus>('idle')
  const [loadFailed, setLoadFailed] = useState(false)
  const [loadAttempt, setLoadAttempt] = useState(0)
  const [wordCount, setWordCount] = useState(0)
  const [selection, setSelection] = useState<SelectionInfo | null>(null)
  const loadedRef = useRef(false)
  const savingRef = useRef(false)
  const pendingRef = useRef(false)
  const timerRef = useRef<number | null>(null)
  const saveRef = useRef<((editor: Editor) => Promise<void>) | null>(null)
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

  const ai = useDraftAi({ editor, documentId, onError, flushDraft, applyDraft })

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
      {ai.notice ? (
        <div className="ai-notice" role="status">
          <span>{ai.notice}</span>
          <button type="button" className="link small" onClick={ai.dismissNotice}>
            Dismiss
          </button>
        </div>
      ) : null}

      <AiBar
        busy={ai.busy}
        onOrganize={() => void ai.runOrganize()}
        onGenerate={() => void ai.runGenerate()}
        onRewrite={(mode) => void ai.runRewrite(mode)}
        onHistory={() => void ai.openHistory()}
        onCancel={ai.cancel}
      />

      <EditorToolbar editor={editor} documentId={documentId} title={title} onError={onError} />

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

      <ProvenanceBar
        selection={selection}
        sources={sources}
        onChange={applyProvenance}
        onRevealSource={onRevealSource}
      />

      {ai.organize ? (
        <OrganizeDialog
          proposal={ai.organize}
          busy={ai.busy}
          onGenerate={(sections) => void ai.runGenerate(sections)}
          onClose={ai.closeOrganize}
        />
      ) : null}

      {ai.suggestion ? (
        <DiffDialog
          original={ai.suggestion.original}
          suggested={ai.suggestion.suggested}
          busy={ai.busy}
          onAccept={() => void ai.acceptRewrite()}
          onReject={ai.rejectRewrite}
        />
      ) : null}

      {ai.snapshots ? (
        <HistoryDialog
          snapshots={ai.snapshots}
          busy={ai.busy}
          onRestore={(snapshotId) => void ai.handleRestore(snapshotId)}
          onClose={ai.closeHistory}
        />
      ) : null}
    </section>
  )
})
