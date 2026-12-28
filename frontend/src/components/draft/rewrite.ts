import type { Editor } from '@tiptap/react'
import type { Node as ProseMirrorNode } from '@tiptap/pm/model'
import { rewriteBlock } from '../../api'
import { ensureBlockIds } from './provenance'

export type RewriteUnit = {
  pos: number
  text: string
  blockId: string
}

export type RewriteChange = {
  pos: number
  original: string
  suggested: string
}

export function currentBlockForRewrite(
  editor: Editor,
  onError: (message: string) => void,
): {
  pos: number
  size: number
  text: string
  id: string
} | null {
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

export function documentRewriteUnits(editor: Editor): RewriteUnit[] {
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

export async function rewriteUnits(
  documentId: string,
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
