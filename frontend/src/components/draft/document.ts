import type { Editor, JSONContent } from '@tiptap/react'
import type { Node as ProseMirrorNode } from '@tiptap/pm/model'
import type { Draft, DraftBlockInput } from '../../api'
import {
  ensureBlockIds,
  newId,
  readSourceMatches,
  sourceMatchesFromBlock,
  type SourceMatch,
} from './provenance'

export type SelectionInfo = {
  pos: number
  origin: 'new' | 'source' | 'ai'
  sources: number[]
  sourceMatches: SourceMatch[]
}

export function draftToContent(draft: Draft): JSONContent {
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

export function applyServerProvenance(editor: Editor, draft: Draft, sent: DraftBlockInput[]) {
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

export function readSelection(editor: Editor): SelectionInfo | null {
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

export function serialize(editor: Editor): DraftBlockInput[] {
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

export function countWords(text: string): number {
  const trimmed = text.trim()
  return trimmed ? trimmed.split(/\s+/).length : 0
}

export function sourceParagraphs(text: string): string[] {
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
