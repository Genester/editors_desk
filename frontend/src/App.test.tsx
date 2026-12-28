import { act, render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import App from './App'
import {
  createDocument,
  deleteDocument,
  getDocument,
  getHealth,
  listDocuments,
  renameDocument,
  type DocumentDetail,
  type DocumentSummary,
  type Source,
} from './api'

vi.mock('./api', () => ({
  createDocument: vi.fn(),
  deleteDocument: vi.fn(),
  getDocument: vi.fn(),
  getHealth: vi.fn(),
  listDocuments: vi.fn(),
  renameDocument: vi.fn(),
}))

// The document page has its own tests; here only what App passes to it matters.
vi.mock('./components/DocumentView', () => ({
  DocumentView: ({
    detail,
    onRename,
    onDeleteDocument,
    onOpenSettings,
  }: {
    detail: DocumentDetail
    onRename: (id: string, title: string) => void
    onDeleteDocument: (id: string) => void
    onOpenSettings: () => void
  }) => (
    <section aria-label="Open document">
      <h2>{detail.document.title}</h2>
      <p>{detail.sources.map((source) => source.status).join(',')}</p>
      <button type="button" onClick={() => onRename(detail.document.id, '  New title  ')}>
        Rename
      </button>
      <button type="button" onClick={() => onDeleteDocument(detail.document.id)}>
        Delete
      </button>
      <button type="button" onClick={onOpenSettings}>
        Open settings
      </button>
    </section>
  ),
}))

vi.mock('./components/SettingsDialog', () => ({
  SettingsDialog: ({ onClose }: { onClose: () => void }) => (
    <div role="dialog">
      <button type="button" onClick={onClose}>
        Close settings
      </button>
    </div>
  ),
}))

function summary(id: string, title: string): DocumentSummary {
  return { id, title, created_at: 'x', updated_at: 'x', source_count: 1 }
}

const first = summary('a', 'First')
const second = summary('b', 'Second')
const detailOf = (document: DocumentSummary, sources: Partial<Source>[] = []) =>
  ({ document, sources }) as DocumentDetail

const openDocument = () => screen.findByRole('region', { name: 'Open document' })
const documentList = () => within(screen.getByRole('navigation', { name: 'Documents' }))

beforeEach(() => {
  localStorage.clear()
  vi.mocked(getHealth).mockResolvedValue({ status: 'ok', version: '1.2.3' } as never)
  vi.mocked(listDocuments).mockResolvedValue([first, second])
  vi.mocked(getDocument).mockImplementation(async (id) => detailOf(id === 'a' ? first : second))
  vi.mocked(deleteDocument).mockResolvedValue(undefined)
})

afterEach(() => {
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

describe('App', () => {
  it('opens the first document and switches between documents', async () => {
    const user = userEvent.setup()
    render(<App />)

    expect(await openDocument()).toHaveTextContent('First')
    expect(screen.getByText('backend ok · v1.2.3')).toBeInTheDocument()

    await user.click(documentList().getByRole('button', { name: /Second/ }))
    await waitFor(async () => expect(await openDocument()).toHaveTextContent('Second'))
  })

  it('ignores a slow reply for a document that is no longer selected', async () => {
    let answerFirst: (detail: DocumentDetail) => void = () => {}
    vi.mocked(getDocument).mockImplementation((id) =>
      id === 'a'
        ? new Promise((resolve) => {
            answerFirst = resolve
          })
        : Promise.resolve(detailOf(second)),
    )
    const user = userEvent.setup()
    render(<App />)

    await user.click(await documentList().findByRole('button', { name: /Second/ }))
    expect(await openDocument()).toHaveTextContent('Second')

    await act(async () => answerFirst(detailOf(first)))
    expect(await openDocument()).toHaveTextContent('Second')
  })

  it('creates the first document from the empty state', async () => {
    vi.mocked(listDocuments).mockResolvedValue([])
    vi.mocked(createDocument).mockResolvedValue(first)
    const user = userEvent.setup()
    render(<App />)

    expect(await screen.findByText('No documents yet.')).toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: 'Create your first document' }))
    expect(await openDocument()).toHaveTextContent('First')
  })

  it('renames a document in the list and on the page', async () => {
    vi.mocked(renameDocument).mockResolvedValue({ ...first, title: 'New title' })
    const user = userEvent.setup()
    render(<App />)

    await openDocument()
    await user.click(screen.getByRole('button', { name: 'Rename' }))
    expect(renameDocument).toHaveBeenCalledWith('a', 'New title')
    expect(await documentList().findByRole('button', { name: /New title/ })).toBeInTheDocument()
    expect(await openDocument()).toHaveTextContent('New title')
  })

  it('deletes only after confirmation, then opens the next document', async () => {
    const confirm = vi.fn(() => true).mockReturnValueOnce(false)
    vi.stubGlobal('confirm', confirm)
    const user = userEvent.setup()
    render(<App />)
    await openDocument()

    await user.click(screen.getByRole('button', { name: 'Delete' }))
    expect(confirm).toHaveBeenCalledOnce()
    expect(deleteDocument).not.toHaveBeenCalled()

    await user.click(screen.getByRole('button', { name: 'Delete' }))
    expect(deleteDocument).toHaveBeenCalledWith('a')
    await waitFor(async () => expect(await openDocument()).toHaveTextContent('Second'))
    expect(documentList().queryByRole('button', { name: /First/ })).toBeNull()
  })

  it('polls while sources are processing and then stops', async () => {
    vi.useFakeTimers()
    vi.mocked(getDocument)
      .mockResolvedValueOnce(detailOf(first, [{ status: 'processing' }]))
      .mockResolvedValue(detailOf(first, [{ status: 'ready' }]))
    render(<App />)

    await act(async () => vi.advanceTimersByTimeAsync(100))
    expect(screen.getByText('processing')).toBeInTheDocument()

    await act(async () => vi.advanceTimersByTimeAsync(1500))
    expect(screen.getByText('ready')).toBeInTheDocument()
    expect(getDocument).toHaveBeenCalledTimes(2)

    await act(async () => vi.advanceTimersByTimeAsync(6000))
    expect(getDocument).toHaveBeenCalledTimes(2)
  })

  it('shows errors until dismissed and reports an unreachable backend', async () => {
    vi.mocked(listDocuments).mockRejectedValue(new Error('list failed'))
    vi.mocked(getHealth).mockRejectedValue(new Error('down'))
    const user = userEvent.setup()
    render(<App />)

    expect(await screen.findByRole('alert')).toHaveTextContent('list failed')
    expect(screen.getByText('backend unreachable')).toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: 'Dismiss' }))
    expect(screen.queryByRole('alert')).toBeNull()
  })

  it('opens settings and remembers the collapsed sidebar', async () => {
    const user = userEvent.setup()
    const { unmount } = render(<App />)
    await openDocument()

    await user.click(screen.getByRole('button', { name: 'Open settings' }))
    await user.click(screen.getByRole('button', { name: 'Close settings' }))
    expect(screen.queryByRole('dialog')).toBeNull()

    await user.click(screen.getByRole('button', { name: 'Collapse sidebar' }))
    unmount()
    render(<App />)
    expect(screen.getByRole('button', { name: 'Expand sidebar' })).toBeInTheDocument()
    await openDocument()
  })
})
