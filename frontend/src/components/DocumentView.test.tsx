import {
  act,
  createEvent,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { useImperativeHandle, type Ref } from 'react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import {
  deleteSource,
  getExtraction,
  retrySource,
  uploadSource,
  type DocumentDetail,
  type Source,
} from '../api'
import { DocumentView } from './DocumentView'
import type { DraftEditorHandle, OutlineItem } from './DraftEditor'

vi.mock('../api', () => ({
  deleteSource: vi.fn(),
  getExtraction: vi.fn(),
  retrySource: vi.fn(),
  uploadSource: vi.fn(),
  suggestQuestions: vi.fn(),
}))

const editor = vi.hoisted(() => ({
  insertSource: vi.fn(),
  scrollToBlock: vi.fn(),
  moveSection: vi.fn(),
  getArticleText: vi.fn(() => ''),
  setOutline: (_items: unknown[]) => {},
  reveal: (_seqNo: number) => {},
}))

// The editor has its own tests; this stand-in records the calls made to it.
vi.mock('./DraftEditor', () => ({
  DraftEditor: ({
    ref,
    onOutlineChange,
    onRevealSource,
  }: {
    ref: Ref<DraftEditorHandle>
    onOutlineChange: (items: unknown[]) => void
    onRevealSource: (seqNo: number) => void
  }) => {
    useImperativeHandle(ref, () => editor as unknown as DraftEditorHandle)
    editor.setOutline = onOutlineChange
    editor.reveal = onRevealSource
    return <div>Editor</div>
  },
}))

function source(seq: number, overrides: Partial<Source> = {}): Source {
  return {
    id: `source-${seq}`,
    document_id: 'doc-1',
    seq_no: seq,
    kind: 'text',
    original_name: `notes-${seq}.txt`,
    mime: 'text/plain',
    size_bytes: 2048,
    sha256: 'abc',
    status: 'ready',
    error: null,
    include_in_ai: true,
    duration_ms: null,
    page_count: null,
    created_at: 'x',
    updated_at: 'x',
    ...overrides,
  }
}

const handlers = {
  onRename: vi.fn(),
  onDeleteDocument: vi.fn(),
  onRefresh: vi.fn(),
  onError: vi.fn(),
  onOpenSettings: vi.fn(),
}

function renderView(sources: Source[] = [], maxFileBytes?: number) {
  const detail: DocumentDetail = {
    document: { id: 'doc-1', title: 'Draft', created_at: 'x', updated_at: 'x', source_count: 0 },
    sources,
  }
  return render(<DocumentView detail={detail} maxFileBytes={maxFileBytes} {...handlers} />)
}

const card = (seq: number) => within(document.getElementById(`source-source-${seq}`) as HTMLElement)
const file = (name: string) => new File(['text'], name, { type: 'text/plain' })
const fileInput = () => document.querySelector('input[type="file"]') as HTMLInputElement

beforeEach(() => {
  vi.mocked(uploadSource).mockResolvedValue([])
  vi.mocked(deleteSource).mockResolvedValue(undefined)
  vi.mocked(retrySource).mockResolvedValue(source(1))
  vi.mocked(getExtraction).mockResolvedValue({
    source_id: 'source-1',
    method: 'text',
    text: 'extracted words',
    language: null,
    model: null,
    created_at: 'x',
  })
})

afterEach(() => {
  vi.unstubAllGlobals()
})

describe('DocumentView', () => {
  it('commits a changed title and restores an empty one', async () => {
    const user = userEvent.setup()
    renderView()
    const title = screen.getByLabelText('Document title')

    await user.clear(title)
    await user.tab()
    expect(title).toHaveValue('Draft')
    expect(handlers.onRename).not.toHaveBeenCalled()

    await user.clear(title)
    await user.type(title, 'Better{Enter}')
    expect(handlers.onRename).toHaveBeenCalledWith('doc-1', 'Better')
  })

  it('uploads chosen and dropped files', async () => {
    const user = userEvent.setup()
    renderView()

    await user.upload(fileInput(), [file('a.txt'), file('b.txt')])
    await waitFor(() => expect(handlers.onRefresh).toHaveBeenCalledOnce())
    expect(vi.mocked(uploadSource).mock.calls.map(([, sent]) => sent.name)).toEqual([
      'a.txt',
      'b.txt',
    ])

    const dropzone = document.querySelector('.dropzone') as HTMLElement
    fireEvent.drop(dropzone, { dataTransfer: { files: [file('c.txt')] } })
    await waitFor(() => expect(uploadSource).toHaveBeenCalledTimes(3))
  })

  it('shows the upload limit the backend reports', () => {
    const { unmount } = renderView([], 50 * 1024 * 1024)
    expect(screen.getByText(/images, and audio · up to 50 MB each\./)).toBeInTheDocument()
    unmount()

    renderView()
    expect(screen.getByText(/images, and audio\.$/)).toBeInTheDocument()
  })

  it('shows files that did upload when a later one fails', async () => {
    vi.mocked(uploadSource).mockResolvedValueOnce([]).mockRejectedValueOnce(new Error('too big'))
    const user = userEvent.setup()
    renderView()

    await user.upload(fileInput(), [file('a.txt'), file('b.txt')])
    await waitFor(() => expect(handlers.onError).toHaveBeenCalledWith('too big'))
    expect(handlers.onRefresh).toHaveBeenCalledOnce()
    expect(screen.getByText('Drop notes here')).toBeInTheDocument()
  })

  it('previews and inserts source text', async () => {
    const user = userEvent.setup()
    renderView([source(1)])

    await user.click(card(1).getByRole('button', { name: /notes-1\.txt/ }))
    expect(await screen.findByText('extracted words')).toBeInTheDocument()
    await user.click(card(1).getByRole('button', { name: 'Insert' }))
    await waitFor(() => expect(editor.insertSource).toHaveBeenCalledWith(1, 'extracted words'))
    expect(getExtraction).toHaveBeenCalledOnce()
  })

  it('offers retry and settings for a failed source', async () => {
    const user = userEvent.setup()
    renderView([source(1, { status: 'failed', error: 'No vision provider' })])

    expect(screen.getByText('No vision provider')).toBeInTheDocument()
    expect(card(1).queryByRole('button', { name: 'Insert' })).toBeNull()
    await user.click(card(1).getByRole('button', { name: 'Open settings' }))
    expect(handlers.onOpenSettings).toHaveBeenCalledOnce()
    await user.click(card(1).getByRole('button', { name: 'Retry' }))
    expect(retrySource).toHaveBeenCalledWith('source-1')
    await waitFor(() => expect(handlers.onRefresh).toHaveBeenCalledOnce())
  })

  it('shows a warning on a source that is ready but incomplete', () => {
    renderView([source(1, { error: 'The end is missing.' })])

    expect(screen.getByText('The end is missing.')).toBeInTheDocument()
    expect(card(1).getByRole('button', { name: 'Insert' })).toBeInTheDocument()
    expect(card(1).queryByRole('button', { name: 'Open settings' })).toBeNull()
  })

  it('deletes a source only after confirmation', async () => {
    vi.stubGlobal('confirm', vi.fn(() => true).mockReturnValueOnce(false))
    const user = userEvent.setup()
    renderView([source(1)])

    await user.click(card(1).getByRole('button', { name: 'Delete' }))
    expect(deleteSource).not.toHaveBeenCalled()
    await user.click(card(1).getByRole('button', { name: 'Delete' }))
    expect(deleteSource).toHaveBeenCalledWith('source-1')
    await waitFor(() => expect(handlers.onRefresh).toHaveBeenCalledOnce())
  })

  it('opens and closes an image preview', async () => {
    const user = userEvent.setup()
    renderView([source(1, { kind: 'image', original_name: 'scan.png' })])

    await user.click(card(1).getByRole('button', { name: 'Original' }))
    const dialog = screen.getByRole('dialog', { name: 'scan.png' })
    expect(within(dialog).getByRole('img')).toHaveAttribute('src', '/api/sources/source-1/file')
    await user.keyboard('{Escape}')
    expect(screen.queryByRole('dialog')).toBeNull()
  })

  it('returns to the source list when a citation is revealed', async () => {
    const user = userEvent.setup()
    renderView([source(1), source(2, { kind: 'audio', duration_ms: 65_000 })])
    expect(card(2).getByText(/2\.0 KB · 1:05/)).toBeInTheDocument()

    await user.click(screen.getByRole('tab', { name: 'Questions' }))
    act(() => editor.reveal(2))
    expect(screen.getByRole('tab', { name: /Sources/ })).toHaveAttribute('aria-selected', 'true')
    expect(card(2).getByRole('button', { name: /notes-2/ })).toHaveAttribute(
      'aria-expanded',
      'true',
    )
  })

  it('navigates and reorders sections from the outline', async () => {
    const user = userEvent.setup()
    renderView()
    await user.click(screen.getByRole('tab', { name: /Outline/ }))
    expect(screen.getByText(/No headings yet/)).toBeInTheDocument()

    const items: OutlineItem[] = [
      { id: 'one', level: 2, text: 'One' },
      { id: 'one-a', level: 3, text: 'One A' },
      { id: 'two', level: 2, text: 'Two' },
    ]
    act(() => editor.setOutline(items))
    await user.click(screen.getByRole('button', { name: 'Two' }))
    expect(editor.scrollToBlock).toHaveBeenCalledWith('two')

    const row = (name: string) => screen.getByRole('button', { name }).closest('li') as HTMLElement
    const drag = (from: string, to: string, clientY: number) => {
      const dataTransfer = {
        setData: vi.fn(),
        getData: () => '',
        effectAllowed: '',
        dropEffect: '',
      }
      fireEvent.dragStart(row(from), { dataTransfer })
      vi.spyOn(row(to), 'getBoundingClientRect').mockReturnValue({ top: 0, height: 20 } as DOMRect)
      const drop = createEvent.drop(row(to), { dataTransfer })
      Object.defineProperty(drop, 'clientY', { value: clientY })
      fireEvent(row(to), drop)
    }

    // A section cannot be dropped inside itself.
    drag('One', 'One A', 15)
    expect(editor.moveSection).not.toHaveBeenCalled()
    drag('One', 'Two', 15)
    expect(editor.moveSection).toHaveBeenLastCalledWith('one', 'two', 'after')
    drag('Two', 'One', 5)
    expect(editor.moveSection).toHaveBeenLastCalledWith('two', 'one', 'before')
  })
})
