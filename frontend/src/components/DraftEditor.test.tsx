import { act, render, waitFor } from '@testing-library/react'
import { createRef } from 'react'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { getDraft, saveDraft, type Source } from '../api'
import { DraftEditor, type DraftEditorHandle } from './DraftEditor'

vi.mock('../api', () => ({
  getDraft: vi.fn(),
  saveDraft: vi.fn(),
  exportMarkdown: vi.fn(),
}))

const source: Source = {
  id: 'source-1',
  document_id: 'doc-1',
  seq_no: 1,
  kind: 'text',
  original_name: 'notes.txt',
  mime: 'text/plain',
  size_bytes: 12,
  sha256: 'abc',
  status: 'ready',
  error: null,
  include_in_ai: true,
  duration_ms: null,
  page_count: null,
  created_at: '2026-01-01T00:00:00Z',
  updated_at: '2026-01-01T00:00:00Z',
}

beforeEach(() => {
  vi.mocked(getDraft).mockResolvedValue({
    version_id: null,
    updated_at: null,
    blocks: [],
  })
  vi.mocked(saveDraft).mockResolvedValue({
    version_id: 'version-1',
    updated_at: '2026-01-01T00:00:00Z',
    blocks: [],
  })
})

describe('DraftEditor', () => {
  it('inserts source text with provenance and autosaves it', async () => {
    const ref = createRef<DraftEditorHandle>()
    const onError = vi.fn()

    render(
      <DraftEditor
        ref={ref}
        documentId="doc-1"
        title="Draft"
        sources={[source]}
        onRevealSource={vi.fn()}
        onError={onError}
      />,
    )

    await waitFor(() =>
      expect(document.querySelector('.ProseMirror')).toBeInTheDocument(),
    )
    await waitFor(() => expect(getDraft).toHaveBeenCalledOnce())

    act(() => {
      ref.current?.insertSource(1, 'Hello from source')
    })

    await waitFor(() => expect(saveDraft).toHaveBeenCalled(), {
      timeout: 3000,
    })

    const calls = vi.mocked(saveDraft).mock.calls
    const blocks = calls[calls.length - 1][1]
    const sourced = blocks.find((block) => block.origin === 'source')

    expect(sourced).toBeDefined()
    expect(sourced?.sources).toEqual([1])
    expect(JSON.stringify(sourced?.content)).toContain('Hello from source')
    expect(onError).not.toHaveBeenCalled()
  })

  it('loads an existing draft with citation attributes', async () => {
    vi.mocked(getDraft).mockResolvedValue({
      version_id: 'version-1',
      updated_at: '2026-01-01T00:00:00Z',
      blocks: [
        {
          id: 'block-1',
          position: 0,
          block_type: 'paragraph',
          content: {
            type: 'paragraph',
            attrs: { blockId: 'block-1', origin: 'source', sources: [1] },
            content: [{ type: 'text', text: 'Existing sourced text' }],
          },
          origin: 'source',
          sources: [{ seq_no: 1, resolved: true }],
        },
      ],
    })

    render(
      <DraftEditor
        documentId="doc-1"
        title="Draft"
        sources={[source]}
        onRevealSource={vi.fn()}
        onError={vi.fn()}
      />,
    )

    await waitFor(() =>
      expect(document.querySelector('.ProseMirror')).toHaveTextContent(
        'Existing sourced text',
      ),
    )

    const block = document.querySelector('.ProseMirror [data-origin="source"]')
    expect(block).toHaveAttribute('data-source-label', '[1]')
    expect(block).toHaveAttribute('data-sources', '1')
  })
})
