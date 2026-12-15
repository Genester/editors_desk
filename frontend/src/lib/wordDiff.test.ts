import { describe, expect, it } from 'vitest'
import { wordDiff } from './wordDiff'

function join(segments: ReturnType<typeof wordDiff>, types: string[]) {
  return segments
    .filter((segment) => types.includes(segment.type))
    .map((segment) => segment.text)
    .join('')
}

describe('wordDiff', () => {
  it('marks inserted words', () => {
    const segments = wordDiff('Hello world', 'Hello brave world')
    expect(segments.map((segment) => segment.type)).toContain('added')
    expect(join(segments, ['equal', 'removed'])).toBe('Hello world')
    expect(join(segments, ['equal', 'added'])).toBe('Hello brave world')
  })

  it('marks removed words', () => {
    const segments = wordDiff('A very long sentence', 'A long sentence')
    expect(segments.some((segment) => segment.type === 'removed')).toBe(true)
    expect(join(segments, ['equal', 'removed'])).toBe('A very long sentence')
    expect(join(segments, ['equal', 'added'])).toBe('A long sentence')
  })

  it('handles identical text', () => {
    const segments = wordDiff('Same text', 'Same text')
    expect(segments).toEqual([{ type: 'equal', text: 'Same text' }])
  })

  it('handles empty input', () => {
    expect(wordDiff('', '')).toEqual([])
    expect(wordDiff('', 'New text')).toEqual([{ type: 'added', text: 'New text' }])
  })
})
