import type { Editor } from '@tiptap/react'
import { useEffect, useRef, useState } from 'react'
import {
  createSnapshot,
  generateDraft,
  listSnapshots,
  organizeSources,
  restoreSnapshot,
  type Draft,
  type OrganizeProposal,
  type OutlineSection,
  type SnapshotSummary,
} from '../../api'
import { applyRewrite } from '../../lib/applyRewrite'
import {
  currentBlockForRewrite,
  documentRewriteUnits,
  rewriteUnits,
  type RewriteChange,
  type RewriteUnit,
} from './rewrite'

type RewriteSuggestion = {
  original: string
  suggested: string
  changes: RewriteChange[]
}

type Options = {
  editor: Editor | null
  documentId: string
  onError: (message: string) => void
  /** Saves the draft now; resolves to false when that failed. */
  flushDraft: () => Promise<boolean>
  applyDraft: (draft: Draft) => void
}

/** The AI actions and draft history, with the state of their dialogs. */
export function useDraftAi({ editor, documentId, onError, flushDraft, applyDraft }: Options) {
  const [organize, setOrganize] = useState<OrganizeProposal | null>(null)
  const [suggestion, setSuggestion] = useState<RewriteSuggestion | null>(null)
  const [snapshots, setSnapshots] = useState<SnapshotSummary[] | null>(null)
  const [aiBusy, setAiBusy] = useState(false)
  const [notice, setNotice] = useState<string | null>(null)
  const abortRef = useRef<AbortController | null>(null)

  useEffect(() => {
    return () => {
      abortRef.current?.abort()
    }
  }, [])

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

  async function runRewrite(mode: 'grammar' | 'style') {
    if (!editor) return

    let units: RewriteUnit[]
    let instruction: string | undefined

    if (mode === 'grammar') {
      units = documentRewriteUnits(editor)
      if (units.length === 0) {
        setNotice('There is no text to check.')
        return
      }
    } else {
      const target = currentBlockForRewrite(editor, onError)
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
      const changes = await rewriteUnits(documentId, units, mode, instruction, controller.signal)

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

  return {
    busy: aiBusy,
    cancel: cancelAi,
    notice,
    dismissNotice: () => setNotice(null),
    organize,
    closeOrganize: () => setOrganize(null),
    suggestion,
    rejectRewrite: () => setSuggestion(null),
    snapshots,
    closeHistory: () => setSnapshots(null),
    runOrganize,
    runGenerate,
    runRewrite,
    acceptRewrite,
    openHistory,
    handleRestore,
  }
}

function isAbortError(error: unknown): boolean {
  return error instanceof DOMException
    ? error.name === 'AbortError'
    : error instanceof Error && error.name === 'AbortError'
}
