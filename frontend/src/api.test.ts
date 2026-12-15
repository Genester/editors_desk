import { afterEach, describe, expect, it, vi } from 'vitest'
import {
  createDocument,
  deleteDocument,
  exportDocument,
  listDocuments,
  saveProvider,
  uploadSource,
} from './api'

function mockFetch(response: Response) {
  const fetchMock = vi.fn().mockResolvedValue(response)
  vi.stubGlobal('fetch', fetchMock)
  return fetchMock
}

afterEach(() => {
  vi.unstubAllGlobals()
})

describe('api client', () => {
  it('parses JSON responses', async () => {
    mockFetch(
      new Response(JSON.stringify([{ id: 'doc-1', title: 'Notes' }]), {
        status: 200,
        headers: { 'Content-Type': 'application/json' },
      }),
    )

    await expect(listDocuments()).resolves.toEqual([
      { id: 'doc-1', title: 'Notes' },
    ])
  })

  it('surfaces API error messages', async () => {
    mockFetch(
      new Response(JSON.stringify({ error: { message: 'title cannot be empty' } }), {
        status: 400,
        headers: { 'Content-Type': 'application/json' },
      }),
    )

    await expect(createDocument('')).rejects.toThrow('title cannot be empty')
  })

  it('resolves 204 responses without parsing a body', async () => {
    mockFetch(new Response(null, { status: 204 }))
    await expect(deleteDocument('doc-1')).resolves.toBeUndefined()
  })

  it('uploads a file as multipart form data', async () => {
    const fetchMock = mockFetch(
      new Response(JSON.stringify([{ id: 'source-1' }]), {
        status: 202,
        headers: { 'Content-Type': 'application/json' },
      }),
    )

    const file = new File(['hello'], 'notes.txt', { type: 'text/plain' })
    await uploadSource('doc-1', file)

    expect(fetchMock).toHaveBeenCalledOnce()
    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit]
    expect(url).toBe('/api/documents/doc-1/sources')
    expect(init.method).toBe('POST')
    expect(init.body).toBeInstanceOf(FormData)
    expect((init.body as FormData).get('file')).toBeInstanceOf(File)
  })

  it('builds export URLs with the appendix flag', async () => {
    const fetchMock = mockFetch(new Response('pdf', { status: 200 }))

    const blob = await exportDocument('doc-1', 'pdf', true)
    expect(await blob.text()).toBe('pdf')

    const [url] = fetchMock.mock.calls[0] as [string, RequestInit]
    expect(url).toBe('/api/documents/doc-1/export/pdf?append_sources=true')
  })

  it('sends provider settings as JSON', async () => {
    const fetchMock = mockFetch(
      new Response(
        JSON.stringify({
          capability: 'vision',
          base_url: 'https://api.example.com/v1',
          model: 'gpt-4o-mini',
          has_key: true,
          local: false,
          consent: true,
        }),
        { status: 200, headers: { 'Content-Type': 'application/json' } },
      ),
    )

    await saveProvider('vision', {
      base_url: 'https://api.example.com/v1',
      model: 'gpt-4o-mini',
      api_key: 'secret',
      consent: true,
    })

    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit]
    expect(url).toBe('/api/settings/providers/vision')
    expect(init.method).toBe('PUT')
    expect(JSON.parse(init.body as string)).toEqual({
      base_url: 'https://api.example.com/v1',
      model: 'gpt-4o-mini',
      api_key: 'secret',
      consent: true,
    })
  })
})
