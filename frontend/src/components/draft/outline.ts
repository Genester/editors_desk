import type { Editor } from '@tiptap/react'
import type { Node as ProseMirrorNode } from '@tiptap/pm/model'

export type OutlineItem = {
  id: string
  level: number
  text: string
}

export function readOutline(editor: Editor): OutlineItem[] {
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

export function moveSection(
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
