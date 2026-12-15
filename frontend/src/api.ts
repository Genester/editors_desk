export type DocumentSummary = {
  id: string
  title: string
  created_at: string
  updated_at: string
  source_count: number
}

export type SourceKind = 'text' | 'markdown' | 'docx' | 'pdf' | 'image' | 'audio'

export type Source = {
  id: string
  document_id: string
  seq_no: number
  kind: SourceKind
  original_name: string
  mime: string
  size_bytes: number
  sha256: string
  status: 'processing' | 'ready' | 'failed'
  error: string | null
  include_in_ai: boolean
  duration_ms: number | null
  page_count: number | null
  created_at: string
  updated_at: string
}

export type DocumentDetail = {
  document: DocumentSummary
  sources: Source[]
}

export type Extraction = {
  source_id: string
  method: string
  text: string
  language: string | null
  model: string | null
  created_at: string
}

export type Health = {
  status: 'ok' | 'degraded'
  service: string
  version: string
  database: boolean
  storage: boolean
  active_jobs: number
}

async function request<T>(path: string, init?: RequestInit): Promise<T> {
  const response = await fetch(path, init)
  if (!response.ok) {
    let message = `Request failed (HTTP ${response.status})`
    try {
      const body = (await response.json()) as {
        error?: { message?: string }
      }
      if (body.error?.message) message = body.error.message
    } catch {
      // keep the generic message
    }
    throw new Error(message)
  }
  if (response.status === 204) return undefined as T
  return (await response.json()) as T
}

export function listDocuments(): Promise<DocumentSummary[]> {
  return request('/api/documents')
}

export function createDocument(title?: string): Promise<DocumentSummary> {
  return request('/api/documents', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ title }),
  })
}

export function getDocument(id: string): Promise<DocumentDetail> {
  return request(`/api/documents/${id}`)
}

export function renameDocument(id: string, title: string): Promise<DocumentSummary> {
  return request(`/api/documents/${id}`, {
    method: 'PATCH',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ title }),
  })
}

export function deleteDocument(id: string): Promise<void> {
  return request(`/api/documents/${id}`, { method: 'DELETE' })
}

export async function uploadSource(documentId: string, file: File): Promise<Source[]> {
  const form = new FormData()
  form.append('file', file)
  return request(`/api/documents/${documentId}/sources`, {
    method: 'POST',
    body: form,
  })
}

export function getExtraction(sourceId: string): Promise<Extraction> {
  return request(`/api/sources/${sourceId}/extraction`)
}

export function deleteSource(sourceId: string): Promise<void> {
  return request(`/api/sources/${sourceId}`, { method: 'DELETE' })
}

export function retrySource(sourceId: string): Promise<Source> {
  return request(`/api/sources/${sourceId}/retry`, { method: 'POST' })
}

export function getHealth(): Promise<Health> {
  return request('/api/health')
}
