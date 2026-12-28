import { Schema } from '@tiptap/pm/model'
import { EditorState } from '@tiptap/pm/state'
import { describe, expect, it } from 'vitest'
import { applyRewrite } from './applyRewrite'

const schema = new Schema({
  nodes: {
    doc: { content: 'paragraph+' },
    paragraph: { content: 'inline*' },
    text: { group: 'inline' },
    br: { group: 'inline', inline: true },
  },
  marks: { bold: {}, link: { attrs: { href: {} } } },
})
const bold = schema.mark('bold')
const link = schema.mark('link', { href: 'https://example.com' })

type Part = string | [string, ...(typeof bold)[]] | null

function rewrite(parts: Part[], suggested: string) {
  const inline = parts.map((part) => {
    if (part === null) return schema.node('br')
    return typeof part === 'string'
      ? schema.text(part)
      : schema.text(part[0], part.slice(1) as never)
  })
  const intro = schema.node('paragraph', null, [schema.text('Untouched.')])
  const doc = schema.node('doc', null, [intro, schema.node('paragraph', null, inline)])
  const { tr } = EditorState.create({ doc })
  applyRewrite(tr, intro.nodeSize, suggested)
  tr.doc.check()

  expect(tr.doc.child(0).eq(intro)).toBe(true)
  const block = tr.doc.child(1)
  expect(block.textContent).toBe(suggested)
  const result: string[] = []
  block.forEach((child) => {
    const names = child.marks.map((mark) => mark.type.name).join('+')
    result.push(child.isText ? (names ? `${names}(${child.text})` : (child.text ?? '')) : '<br>')
  })
  return result
}

describe('applyRewrite', () => {
  it('keeps formatting on unchanged text', () => {
    expect(
      rewrite(['See ', ['the report', link, bold], ' it are good.'], 'See the report it is good.'),
    ).toEqual(['See ', 'bold+link(the report)', ' it is good.'])
  })

  it('keeps formatting on corrected words', () => {
    expect(rewrite(['See ', ['the reprot', link], ' now'], 'See the report now')).toEqual([
      'See ',
      'link(the report)',
      ' now',
    ])
  })

  it('does not spread formatting to neighbouring text', () => {
    expect(rewrite([['Done', bold], '. next'], 'Done, next')).toEqual(['bold(Done)', ', next'])
    expect(rewrite(['a ', ['b', link], ' c'], 'a b really c')).toEqual([
      'a ',
      'link(b)',
      ' really c',
    ])
  })

  it('keeps line breaks', () => {
    expect(rewrite(['one tow', null, 'three'], 'one twothree')).toEqual([
      'one two',
      '<br>',
      'three',
    ])
  })

  it('handles complete, empty and emoji rewrites', () => {
    expect(rewrite(['old words'], 'entirely new')).toEqual(['entirely new'])
    expect(rewrite([['gone', bold]], '')).toEqual([])
    expect(rewrite(['hi 😀'], 'hi 😁')).toEqual(['hi 😁'])
    expect(rewrite([], 'added')).toEqual(['added'])
  })

  it('always produces exactly the suggested text', () => {
    const words = ['a', 'the', 'cat', 'cat,', 'sat.', '😀', 'on']
    let seed = 7
    const random = (max: number) => {
      seed = (seed * 48271) % 2147483647
      return seed % max
    }
    const sentence = () =>
      Array.from({ length: 1 + random(8) }, () => words[random(words.length)]).join(' ')
    for (let round = 0; round < 300; round += 1) {
      rewrite([sentence(), [sentence(), bold], null, [sentence(), link]], sentence())
    }
  })
})
