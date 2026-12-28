import { act, render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { createRef } from 'react'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import {
  createSnapshot,
  generateDraft,
  getDraft,
  organizeSources,
  rewriteBlock,
  saveDraft,
  type Source,
} from '../api'
import { DraftEditor, type DraftEditorHandle } from './DraftEditor'

vi.mock('../api', () => ({
  getDraft: vi.fn(),
  saveDraft: vi.fn(),
  exportDocument: vi.fn(),
  organizeSources: vi.fn(),
  generateDraft: vi.fn(),
  rewriteBlock: vi.fn(),
  createSnapshot: vi.fn(),
  listSnapshots: vi.fn(),
  restoreSnapshot: vi.fn(),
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
  vi.mocked(createSnapshot).mockResolvedValue({
    id: 'snapshot-1',
    reason: 'before AI rewrite',
    created_at: '2026-01-01T00:00:00Z',
    block_count: 1,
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

    await waitFor(() => expect(document.querySelector('.ProseMirror')).toBeInTheDocument())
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

  it('joins OCR line breaks without adding spaces before punctuation', async () => {
    const ref = createRef<DraftEditorHandle>()
    render(
      <DraftEditor
        ref={ref}
        documentId="doc-1"
        title="Draft"
        sources={[source]}
        onRevealSource={vi.fn()}
        onError={vi.fn()}
      />,
    )

    await waitFor(() => expect(document.querySelector('.ProseMirror')).toBeInTheDocument())
    await waitFor(() => expect(getDraft).toHaveBeenCalledOnce())

    act(() => {
      ref.current?.insertSource(1, 'First sentence\n.\nSecond sentence .\n\nThird paragraph!')
    })

    await waitFor(() => {
      const paragraphs = Array.from(document.querySelectorAll('.ProseMirror p')).map(
        (element) => element.textContent,
      )
      expect(paragraphs).toEqual(['First sentence. Second sentence.', 'Third paragraph!'])
    })
  })

  it('organizes notes and generates a draft from the outline', async () => {
    vi.mocked(organizeSources).mockResolvedValue({
      sections: [{ title: 'Opening', summary: 'Set the scene', source_numbers: [1] }],
      duplicates: [],
      notes: 'Use the first note.',
    })
    vi.mocked(generateDraft).mockResolvedValue({
      draft: {
        version_id: 'version-2',
        updated_at: '2026-01-01T00:00:00Z',
        blocks: [
          {
            id: 'generated-1',
            position: 0,
            block_type: 'paragraph',
            content: {
              type: 'paragraph',
              attrs: { blockId: 'generated-1', origin: 'ai', sources: [1] },
              content: [{ type: 'text', text: 'Generated body.' }],
            },
            origin: 'ai',
            sources: [{ seq_no: 1, resolved: true }],
          },
        ],
      },
      snapshot_id: 'snapshot-1',
      warnings: ['Unknown citation [9] was dropped.'],
    })

    const user = userEvent.setup()
    render(
      <DraftEditor
        documentId="doc-1"
        title="Draft"
        sources={[source]}
        onRevealSource={vi.fn()}
        onError={vi.fn()}
      />,
    )

    await waitFor(() => expect(document.querySelector('.ProseMirror')).toBeInTheDocument())
    await waitFor(() => expect(getDraft).toHaveBeenCalledOnce())

    await user.click(screen.getByRole('button', { name: 'Organize notes' }))
    expect(await screen.findByText('Opening')).toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: 'Generate draft from outline' }))

    await waitFor(() => expect(generateDraft).toHaveBeenCalled())
    expect(vi.mocked(generateDraft).mock.calls[0][1]).toEqual([
      { title: 'Opening', summary: 'Set the scene', source_numbers: [1] },
    ])
    await waitFor(() =>
      expect(document.querySelector('.ProseMirror')).toHaveTextContent('Generated body.'),
    )
    expect(await screen.findByText(/Unknown citation \[9\] was dropped/)).toBeInTheDocument()
  })

  it('shows a diff and applies an accepted rewrite', async () => {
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
            attrs: { blockId: 'block-1', origin: 'new', sources: [] },
            content: [{ type: 'text', text: 'Original text.' }],
          },
          origin: 'new',
          sources: [],
        },
      ],
    })
    vi.mocked(rewriteBlock).mockResolvedValue({ rewritten: 'Better text.' })

    const user = userEvent.setup()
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
      expect(document.querySelector('.ProseMirror')).toHaveTextContent('Original text.'),
    )

    await user.click(screen.getByRole('button', { name: 'Fix grammar' }))
    expect(await screen.findByText('Suggested rewrite')).toBeInTheDocument()
    expect(document.querySelector('.diff-view')).toHaveTextContent('Better text.')

    await user.click(screen.getByRole('button', { name: 'Accept rewrite' }))
    await waitFor(() =>
      expect(document.querySelector('.ProseMirror')).toHaveTextContent('Better text.'),
    )
    expect(createSnapshot).toHaveBeenCalledWith('doc-1', 'before AI rewrite')
  })

  it('keeps links and bold when a rewrite is accepted', async () => {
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
            attrs: { blockId: 'block-1' },
            content: [
              { type: 'text', text: 'See ' },
              {
                type: 'text',
                text: 'the report',
                marks: [{ type: 'link', attrs: { href: 'https://example.com' } }, { type: 'bold' }],
              },
              { type: 'text', text: ' it are good.' },
            ],
          },
          origin: 'new',
          sources: [],
        },
      ],
    })
    vi.mocked(rewriteBlock).mockResolvedValue({ rewritten: 'See the report it is good.' })

    const user = userEvent.setup()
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
      expect(document.querySelector('.ProseMirror')).toHaveTextContent('the report'),
    )

    await user.click(screen.getByRole('button', { name: 'Fix grammar' }))
    await user.click(await screen.findByRole('button', { name: 'Accept rewrite' }))
    await waitFor(() =>
      expect(document.querySelector('.ProseMirror')).toHaveTextContent(
        'See the report it is good.',
      ),
    )
    expect(document.querySelector('.ProseMirror a strong')).toHaveTextContent('the report')
  })

  it('blocks editing after a failed load and recovers on retry', async () => {
    vi.mocked(saveDraft).mockClear()
    vi.mocked(getDraft).mockRejectedValueOnce(new Error('boom'))
    const onError = vi.fn()
    const ref = createRef<DraftEditorHandle>()
    const user = userEvent.setup()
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

    const retry = await screen.findByRole('button', { name: 'Try again' })
    expect(onError).toHaveBeenCalledWith('boom')
    expect(document.querySelector('.ProseMirror')).toBeNull()
    expect(screen.queryByText('Saved')).toBeNull()

    act(() => ref.current?.insertSource(1, 'lost words'))
    expect(onError).toHaveBeenLastCalledWith(expect.stringContaining('not inserted'))

    await user.click(retry)
    await waitFor(() =>
      expect(document.querySelector('.ProseMirror')).toHaveAttribute('contenteditable', 'true'),
    )
    act(() => ref.current?.insertSource(1, 'kept words'))
    expect(document.querySelector('.ProseMirror')).toHaveTextContent('kept words')
    expect(document.querySelector('.ProseMirror')).not.toHaveTextContent('lost words')
    await waitFor(() => expect(saveDraft).toHaveBeenCalled(), { timeout: 3000 })
  })

  it('keeps a source change made while a save is running', async () => {
    const draft = {
      version_id: 'version-1',
      updated_at: '2026-01-01T00:00:00Z',
      blocks: [
        {
          id: 'block-1',
          position: 0,
          block_type: 'paragraph',
          content: {
            type: 'paragraph',
            attrs: { blockId: 'block-1' },
            content: [{ type: 'text', text: 'hello' }],
          },
          origin: 'new' as const,
          sources: [],
        },
      ],
    }
    vi.mocked(getDraft).mockResolvedValue(draft)
    vi.mocked(saveDraft).mockClear()
    let finishSave: (saved: typeof draft) => void = () => {}
    vi.mocked(saveDraft).mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          finishSave = resolve
        }),
    )

    const ref = createRef<DraftEditorHandle>()
    const user = userEvent.setup()
    render(
      <DraftEditor
        ref={ref}
        documentId="doc-1"
        title="Draft"
        sources={[source]}
        onRevealSource={vi.fn()}
        onError={vi.fn()}
      />,
    )
    await waitFor(() => expect(document.querySelector('.ProseMirror')).toHaveTextContent('hello'))

    act(() => ref.current?.insertSource(1, 'extra'))
    await waitFor(() => expect(saveDraft).toHaveBeenCalledTimes(1), { timeout: 3000 })
    act(() => ref.current?.scrollToBlock('block-1'))
    await user.click(screen.getByTitle(/Toggle source 1/))

    await act(async () => finishSave(draft))
    expect(document.querySelector('.ProseMirror p')).toHaveAttribute('data-sources', '1')

    await waitFor(() => expect(saveDraft).toHaveBeenCalledTimes(2), { timeout: 3000 })
    expect(vi.mocked(saveDraft).mock.calls[1][1][0].sources).toEqual([1])
  })

  it('fixes grammar across the whole document and applies all changes', async () => {
    vi.mocked(getDraft).mockResolvedValue({
      version_id: 'version-1',
      updated_at: '2026-01-01T00:00:00Z',
      blocks: [
        {
          id: 'heading-1',
          position: 0,
          block_type: 'heading',
          content: {
            type: 'heading',
            attrs: { level: 2, blockId: 'heading-1', origin: 'new', sources: [] },
            content: [{ type: 'text', text: 'Introdution' }],
          },
          origin: 'new',
          sources: [],
        },
        {
          id: 'block-1',
          position: 1,
          block_type: 'paragraph',
          content: {
            type: 'paragraph',
            attrs: { blockId: 'block-1', origin: 'new', sources: [] },
            content: [{ type: 'text', text: 'First paragraph.' }],
          },
          origin: 'new',
          sources: [],
        },
        {
          id: 'list-1',
          position: 2,
          block_type: 'bulletList',
          content: {
            type: 'bulletList',
            attrs: { blockId: 'list-1', origin: 'new', sources: [] },
            content: [
              {
                type: 'listItem',
                content: [
                  {
                    type: 'paragraph',
                    content: [{ type: 'text', text: 'Second paragraph.' }],
                  },
                ],
              },
            ],
          },
          origin: 'new',
          sources: [],
        },
      ],
    })
    vi.mocked(rewriteBlock).mockImplementation(async (_documentId, input) => {
      if (input.text === 'Introdution') return { rewritten: 'Introduction' }
      if (input.text === 'First paragraph.') return { rewritten: 'First paragraph fixed.' }
      if (input.text === 'Second paragraph.') return { rewritten: 'Second paragraph fixed.' }
      return { rewritten: input.text }
    })

    const user = userEvent.setup()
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
      expect(document.querySelector('.ProseMirror')).toHaveTextContent('First paragraph.'),
    )

    await user.click(screen.getByRole('button', { name: 'Fix grammar' }))
    expect(await screen.findByText('Suggested rewrite')).toBeInTheDocument()
    await waitFor(() => expect(rewriteBlock).toHaveBeenCalledTimes(3))

    await user.click(screen.getByRole('button', { name: 'Accept rewrite' }))
    await waitFor(() => {
      const text = document.querySelector('.ProseMirror')?.textContent ?? ''
      expect(text).toContain('Introduction')
      expect(text).toContain('First paragraph fixed.')
      expect(text).toContain('Second paragraph fixed.')
    })
    expect(createSnapshot).toHaveBeenCalledWith('doc-1', 'before AI rewrite')
  })

  it('reports draft headings to the outline callback', async () => {
    vi.mocked(getDraft).mockResolvedValue({
      version_id: 'version-1',
      updated_at: '2026-01-01T00:00:00Z',
      blocks: [
        {
          id: 'heading-1',
          position: 0,
          block_type: 'heading',
          content: {
            type: 'heading',
            attrs: { level: 2, blockId: 'heading-1', origin: 'new', sources: [] },
            content: [{ type: 'text', text: 'Introduction' }],
          },
          origin: 'new',
          sources: [],
        },
        {
          id: 'paragraph-1',
          position: 1,
          block_type: 'paragraph',
          content: {
            type: 'paragraph',
            attrs: { blockId: 'paragraph-1', origin: 'new', sources: [] },
            content: [{ type: 'text', text: 'Body text.' }],
          },
          origin: 'new',
          sources: [],
        },
        {
          id: 'heading-2',
          position: 2,
          block_type: 'heading',
          content: {
            type: 'heading',
            attrs: { level: 3, blockId: 'heading-2', origin: 'new', sources: [] },
            content: [{ type: 'text', text: 'Details' }],
          },
          origin: 'new',
          sources: [],
        },
      ],
    })
    const onOutlineChange = vi.fn()

    render(
      <DraftEditor
        documentId="doc-1"
        title="Draft"
        sources={[source]}
        onRevealSource={vi.fn()}
        onError={vi.fn()}
        onOutlineChange={onOutlineChange}
      />,
    )

    await waitFor(() =>
      expect(onOutlineChange).toHaveBeenCalledWith([
        { id: 'heading-1', level: 2, text: 'Introduction' },
        { id: 'heading-2', level: 3, text: 'Details' },
      ]),
    )
  })

  it('moves a heading section with its nested content when reordering the outline', async () => {
    vi.mocked(getDraft).mockResolvedValue({
      version_id: 'version-1',
      updated_at: '2026-01-01T00:00:00Z',
      blocks: [
        {
          id: 'chapter',
          position: 0,
          block_type: 'heading',
          content: {
            type: 'heading',
            attrs: { level: 1, blockId: 'chapter', origin: 'new', sources: [] },
            content: [{ type: 'text', text: 'Chapter' }],
          },
          origin: 'new',
          sources: [],
        },
        {
          id: 'chapter-body',
          position: 1,
          block_type: 'paragraph',
          content: {
            type: 'paragraph',
            attrs: { blockId: 'chapter-body', origin: 'new', sources: [] },
            content: [{ type: 'text', text: 'Chapter text.' }],
          },
          origin: 'new',
          sources: [],
        },
        {
          id: 'section',
          position: 2,
          block_type: 'heading',
          content: {
            type: 'heading',
            attrs: { level: 2, blockId: 'section', origin: 'new', sources: [] },
            content: [{ type: 'text', text: 'Section' }],
          },
          origin: 'new',
          sources: [],
        },
        {
          id: 'section-body',
          position: 3,
          block_type: 'paragraph',
          content: {
            type: 'paragraph',
            attrs: { blockId: 'section-body', origin: 'new', sources: [] },
            content: [{ type: 'text', text: 'Section text.' }],
          },
          origin: 'new',
          sources: [],
        },
        {
          id: 'subsection',
          position: 4,
          block_type: 'heading',
          content: {
            type: 'heading',
            attrs: { level: 3, blockId: 'subsection', origin: 'new', sources: [] },
            content: [{ type: 'text', text: 'Subsection' }],
          },
          origin: 'new',
          sources: [],
        },
        {
          id: 'subsection-body',
          position: 5,
          block_type: 'paragraph',
          content: {
            type: 'paragraph',
            attrs: { blockId: 'subsection-body', origin: 'new', sources: [] },
            content: [{ type: 'text', text: 'Subsection text.' }],
          },
          origin: 'new',
          sources: [],
        },
        {
          id: 'next',
          position: 6,
          block_type: 'heading',
          content: {
            type: 'heading',
            attrs: { level: 2, blockId: 'next', origin: 'new', sources: [] },
            content: [{ type: 'text', text: 'Next' }],
          },
          origin: 'new',
          sources: [],
        },
        {
          id: 'next-body',
          position: 7,
          block_type: 'paragraph',
          content: {
            type: 'paragraph',
            attrs: { blockId: 'next-body', origin: 'new', sources: [] },
            content: [{ type: 'text', text: 'Next text.' }],
          },
          origin: 'new',
          sources: [],
        },
      ],
    })
    const onOutlineChange = vi.fn()
    const ref = createRef<DraftEditorHandle>()

    render(
      <DraftEditor
        ref={ref}
        documentId="doc-1"
        title="Draft"
        sources={[source]}
        onRevealSource={vi.fn()}
        onError={vi.fn()}
        onOutlineChange={onOutlineChange}
      />,
    )

    await waitFor(() =>
      expect(onOutlineChange).toHaveBeenCalledWith([
        { id: 'chapter', level: 1, text: 'Chapter' },
        { id: 'section', level: 2, text: 'Section' },
        { id: 'subsection', level: 3, text: 'Subsection' },
        { id: 'next', level: 2, text: 'Next' },
      ]),
    )

    act(() => {
      ref.current?.moveSection('section', 'next', 'after')
    })

    await waitFor(() =>
      expect(onOutlineChange).toHaveBeenLastCalledWith([
        { id: 'chapter', level: 1, text: 'Chapter' },
        { id: 'next', level: 2, text: 'Next' },
        { id: 'section', level: 2, text: 'Section' },
        { id: 'subsection', level: 3, text: 'Subsection' },
      ]),
    )

    const text = document.querySelector('.ProseMirror')?.textContent ?? ''
    expect(text.indexOf('Chapter text.')).toBeLessThan(text.indexOf('Next text.'))
    expect(text.indexOf('Next text.')).toBeLessThan(text.indexOf('Section text.'))
    expect(text.indexOf('Section text.')).toBeLessThan(text.indexOf('Subsection text.'))
  })

  it('shows automatic source match percentages from the server', async () => {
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
            attrs: { blockId: 'block-1', origin: 'new', sources: [] },
            content: [{ type: 'text', text: 'Auto tagged text.' }],
          },
          origin: 'new',
          provenance_locked: false,
          sources: [{ seq_no: 1, resolved: true, confidence: 84 }],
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
      expect(document.querySelector('.ProseMirror')).toHaveTextContent('Auto tagged text.'),
    )

    const block = document.querySelector('.ProseMirror [data-sources="1"]')
    expect(block).toHaveAttribute('data-source-label', '[1] 84%')
    expect(await screen.findByRole('button', { name: /1\s*84%/ })).toBeInTheDocument()
  })

  it('updates the attribution footer text from the server after saving', async () => {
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
            attrs: { blockId: 'block-1', origin: 'new', sources: [] },
            content: [{ type: 'text', text: 'Body text.' }],
          },
          origin: 'new',
          sources: [],
        },
        {
          id: 'footer',
          position: 1,
          block_type: 'paragraph',
          content: {
            type: 'paragraph',
            attrs: {
              blockId: 'footer',
              origin: 'ai',
              sources: [],
              attributionFooter: true,
            },
            content: [
              {
                type: 'text',
                text: "Drafted with Editors' Desk: 0% of words match your notes or edits; the rest were AI-generated.",
              },
            ],
          },
          origin: 'ai',
          provenance_locked: true,
          sources: [],
        },
      ],
    })
    vi.mocked(saveDraft).mockResolvedValue({
      version_id: 'version-1',
      updated_at: '2026-01-01T00:00:01Z',
      blocks: [
        {
          id: 'block-1',
          position: 0,
          block_type: 'paragraph',
          content: {
            type: 'paragraph',
            attrs: { blockId: 'block-1', origin: 'new', sources: [] },
            content: [{ type: 'text', text: 'Body text.' }],
          },
          origin: 'new',
          sources: [],
        },
        {
          id: 'footer',
          position: 1,
          block_type: 'paragraph',
          content: {
            type: 'paragraph',
            attrs: {
              blockId: 'footer',
              origin: 'ai',
              sources: [],
              attributionFooter: true,
            },
            content: [
              {
                type: 'text',
                text: "Drafted with Editors' Desk: 50% of words match your notes or edits; the rest were AI-generated.",
              },
            ],
          },
          origin: 'ai',
          provenance_locked: true,
          sources: [],
        },
      ],
    })

    const ref = createRef<DraftEditorHandle>()
    render(
      <DraftEditor
        ref={ref}
        documentId="doc-1"
        title="Draft"
        sources={[source]}
        onRevealSource={vi.fn()}
        onError={vi.fn()}
      />,
    )

    await waitFor(() =>
      expect(document.querySelector('.ProseMirror')).toHaveTextContent(
        "Drafted with Editors' Desk: 0%",
      ),
    )

    act(() => {
      ref.current?.insertSource(1, 'Another note')
    })

    await waitFor(
      () =>
        expect(document.querySelector('.ProseMirror')).toHaveTextContent(
          "Drafted with Editors' Desk: 50%",
        ),
      { timeout: 3000 },
    )

    const calls = vi.mocked(saveDraft).mock.calls
    const savedBlocks = calls[calls.length - 1][1]
    const footerBlock = savedBlocks.find((block) => block.id === 'footer')
    const savedAttrs = (footerBlock?.content as { attrs?: Record<string, unknown> }).attrs
    expect(savedAttrs?.attributionFooter).toBe(true)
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
      expect(document.querySelector('.ProseMirror')).toHaveTextContent('Existing sourced text'),
    )

    const block = document.querySelector('.ProseMirror [data-origin="source"]')
    expect(block).toHaveAttribute('data-source-label', '[1]')
    expect(block).toHaveAttribute('data-sources', '1')
  })
})
