import { Extension } from '@tiptap/core'
import type { Editor } from '@tiptap/react'
import { Plugin } from '@tiptap/pm/state'
import type { Draft } from '../../api'

export type SourceMatch = {
  seq_no: number
  confidence: number | null
}

const BLOCK_TYPES = [
  'paragraph',
  'heading',
  'blockquote',
  'bulletList',
  'orderedList',
  'listItem',
  'codeBlock',
]

export function newId(): string {
  if (typeof crypto !== 'undefined' && 'randomUUID' in crypto) {
    return crypto.randomUUID()
  }
  return `block-${Date.now()}-${Math.random().toString(16).slice(2)}`
}

export const Provenance = Extension.create({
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

export const EnsureBlockIds = Extension.create({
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

export function readSourceMatches(value: unknown): SourceMatch[] {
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

export function sourceMatchesFromBlock(block: Draft['blocks'][number]): SourceMatch[] {
  return block.sources.map((source) => ({
    seq_no: source.seq_no,
    confidence: source.confidence ?? null,
  }))
}

export function ensureBlockIds(editor: Editor) {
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
