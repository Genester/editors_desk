import type { Mark, Node as ProseMirrorNode } from '@tiptap/pm/model'
import type { Transaction } from '@tiptap/pm/state'
import { wordDiff } from './wordDiff'

type Edit = { start: number; end: number; insert: string }

/**
 * Turns the text of the block at `pos` into `suggested` by editing only the
 * parts that differ, so links, bold and other formatting survive.
 */
export function applyRewrite(transaction: Transaction, pos: number, suggested: string) {
  const block = transaction.doc.nodeAt(pos)
  if (!block) return

  const chars = readChars(block, pos + 1)
  // Work backwards so earlier positions stay valid.
  for (const edit of textEdits(block.textContent, suggested).reverse()) {
    const marks = marksFor(chars, edit)
    const before = chars[edit.start - 1]
    const insertAt = before ? before.pos + 1 : (chars[edit.start]?.pos ?? pos + 1)

    // Delete character runs one by one to keep line breaks between them.
    for (let index = edit.end - 1; index >= edit.start; index -= 1) {
      const to = chars[index].pos + 1
      while (index > edit.start && chars[index - 1].pos === chars[index].pos - 1) index -= 1
      transaction.delete(chars[index].pos, to)
    }
    if (edit.insert) {
      transaction.insert(insertAt, block.type.schema.text(edit.insert, marks))
    }
  }
}

/** Every character of the block's text, with its document position and marks. */
function readChars(block: ProseMirrorNode, start: number) {
  const chars: { pos: number; marks: readonly Mark[] }[] = []
  block.forEach((child, offset) => {
    if (!child.isText) return
    for (let index = 0; index < child.nodeSize; index += 1) {
      chars.push({ pos: start + offset + index, marks: child.marks })
    }
  })
  return chars
}

function textEdits(before: string, after: string): Edit[] {
  const edits: Edit[] = []
  let offset = 0
  let current: Edit | null = null

  for (const segment of wordDiff(before, after)) {
    if (segment.type === 'equal') {
      if (current) edits.push(current)
      current = null
      offset += segment.text.length
      continue
    }
    current ??= { start: offset, end: offset, insert: '' }
    if (segment.type === 'removed') {
      offset += segment.text.length
      current.end = offset
    } else {
      current.insert += segment.text
    }
  }
  if (current) edits.push(current)

  return edits.map((edit) => trimCommon(before, edit))
}

/** Narrows "report." -> "report," to just the punctuation. */
function trimCommon(before: string, edit: Edit): Edit {
  const removed = before.slice(edit.start, edit.end)
  const { insert } = edit
  const max = Math.min(removed.length, insert.length)

  let prefix = 0
  while (prefix < max && removed[prefix] === insert[prefix]) prefix += 1
  if (isHighSurrogate(removed, prefix - 1)) prefix -= 1

  let suffix = 0
  while (suffix < max - prefix && removed.at(-1 - suffix) === insert.at(-1 - suffix)) suffix += 1
  if (suffix > 0 && isLowSurrogate(removed, removed.length - suffix)) suffix -= 1

  return {
    start: edit.start + prefix,
    end: edit.end - suffix,
    insert: insert.slice(prefix, insert.length - suffix),
  }
}

function isHighSurrogate(text: string, index: number) {
  const code = text.charCodeAt(index)
  return code >= 0xd800 && code <= 0xdbff
}

function isLowSurrogate(text: string, index: number) {
  const code = text.charCodeAt(index)
  return code >= 0xdc00 && code <= 0xdfff
}

/**
 * New text takes the formatting shared by everything it replaces, or by both
 * neighbours when it is a pure insertion.
 */
function marksFor(chars: { marks: readonly Mark[] }[], edit: Edit): readonly Mark[] {
  const around =
    edit.end > edit.start
      ? chars.slice(edit.start, edit.end)
      : [chars[edit.start - 1], chars[edit.start]].filter((char) => char !== undefined)
  if (around.length === 0) return []
  return around[0].marks.filter((mark) => around.every((char) => mark.isInSet(char.marks)))
}
