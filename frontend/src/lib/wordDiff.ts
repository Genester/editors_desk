export type DiffSegment = {
  type: 'equal' | 'added' | 'removed'
  text: string
}

/**
 * Token-level diff (words and whitespace) using a longest-common-subsequence
 * table. Falls back to a simple remove/add pair for very large inputs.
 */
export function wordDiff(before: string, after: string): DiffSegment[] {
  const left = tokenize(before)
  const right = tokenize(after)

  if (left.length === 0 && right.length === 0) return []

  if (left.length * right.length > 2_500_000) {
    const fallback: DiffSegment[] = [
      { type: 'removed', text: before },
      { type: 'added', text: after },
    ]
    return fallback.filter((segment) => segment.text.length > 0)
  }

  const table: Uint32Array[] = Array.from(
    { length: left.length + 1 },
    () => new Uint32Array(right.length + 1),
  )

  for (let i = left.length - 1; i >= 0; i -= 1) {
    for (let j = right.length - 1; j >= 0; j -= 1) {
      table[i][j] =
        left[i] === right[j]
          ? table[i + 1][j + 1] + 1
          : Math.max(table[i + 1][j], table[i][j + 1])
    }
  }

  const segments: DiffSegment[] = []
  let i = 0
  let j = 0

  while (i < left.length && j < right.length) {
    if (left[i] === right[j]) {
      push(segments, 'equal', left[i])
      i += 1
      j += 1
    } else if (table[i + 1][j] >= table[i][j + 1]) {
      push(segments, 'removed', left[i])
      i += 1
    } else {
      push(segments, 'added', right[j])
      j += 1
    }
  }

  while (i < left.length) {
    push(segments, 'removed', left[i])
    i += 1
  }
  while (j < right.length) {
    push(segments, 'added', right[j])
    j += 1
  }

  return segments
}

function tokenize(text: string): string[] {
  return text.split(/(\s+)/).filter((token) => token.length > 0)
}

function push(segments: DiffSegment[], type: DiffSegment['type'], text: string) {
  const last = segments[segments.length - 1]
  if (last && last.type === type) {
    last.text += text
  } else {
    segments.push({ type, text })
  }
}
