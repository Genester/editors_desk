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

export type ProviderView = {
  capability: 'vision' | 'audio' | 'chat'
  base_url: string
  model: string
  has_key: boolean
  local: boolean
  consent: boolean
}

export type MediaStatus = {
  whisper: {
    available: boolean
    binary: string
    model: string
  }
}

export type TestResult = {
  ok: boolean
  message: string
}

export type ProviderInput = {
  base_url: string
  model: string
  api_key?: string
  consent?: boolean
}

export function listProviders(): Promise<ProviderView[]> {
  return request('/api/settings/providers')
}

export function saveProvider(
  capability: ProviderView['capability'],
  input: ProviderInput,
): Promise<ProviderView> {
  return request(`/api/settings/providers/${capability}`, {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(input),
  })
}

export function deleteProvider(capability: ProviderView['capability']): Promise<void> {
  return request(`/api/settings/providers/${capability}`, { method: 'DELETE' })
}

export function testProvider(capability: ProviderView['capability']): Promise<TestResult> {
  return request(`/api/settings/providers/${capability}/test`, { method: 'POST' })
}

export function getMediaStatus(): Promise<MediaStatus> {
  return request('/api/settings/media')
}

export type BlockSourceRef = {
  seq_no: number
  resolved: boolean
  confidence?: number | null
  source_id?: string | null
}

export type DraftBlock = {
  id: string
  position: number
  block_type: string
  content: Record<string, unknown>
  origin: 'new' | 'source' | 'ai'
  provenance_locked?: boolean
  sources: BlockSourceRef[]
}

export type Draft = {
  version_id: string | null
  updated_at: string | null
  blocks: DraftBlock[]
}

export type DraftBlockInput = {
  id: string
  block_type: string
  content: Record<string, unknown>
  origin: string
  sources: number[]
  provenance_locked?: boolean
}

export function getDraft(documentId: string): Promise<Draft> {
  return request(`/api/documents/${documentId}/draft`)
}

export function saveDraft(
  documentId: string,
  blocks: DraftBlockInput[],
): Promise<Draft> {
  return request(`/api/documents/${documentId}/draft`, {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ blocks }),
  })
}

export type ExportFormat = 'markdown' | 'docx' | 'pdf'

export async function exportDocument(
  documentId: string,
  format: ExportFormat,
  appendSources: boolean,
): Promise<Blob> {
  const response = await fetch(
    `/api/documents/${documentId}/export/${format}?append_sources=${appendSources}`,
  )
  if (!response.ok) {
    let message = `Export failed (HTTP ${response.status})`
    try {
      const body = (await response.json()) as { error?: { message?: string } }
      if (body.error?.message) message = body.error.message
    } catch {
      // keep the generic message
    }
    throw new Error(message)
  }
  return response.blob()
}

export type OutlineSection = {
  title: string
  summary: string
  source_numbers: number[]
}

export type OrganizeProposal = {
  sections: OutlineSection[]
  duplicates: { source_numbers: number[]; reason: string }[]
  notes: string
}

export type GeneratedDraft = {
  draft: Draft
  snapshot_id: string | null
  warnings: string[]
}

export type SuggestedQuestions = {
  questions: string[]
}

export type SnapshotSummary = {
  id: string
  reason: string
  created_at: string
  block_count: number
}

export type RewriteInput = {
  block_id: string
  text: string
  mode: 'grammar' | 'style'
  instruction?: string
}

export function organizeSources(
  documentId: string,
  signal?: AbortSignal,
): Promise<OrganizeProposal> {
  return request(`/api/documents/${documentId}/ai/organize`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: '{}',
    signal,
  })
}

export function generateDraft(
  documentId: string,
  outline?: OutlineSection[],
  signal?: AbortSignal,
): Promise<GeneratedDraft> {
  return request(`/api/documents/${documentId}/ai/draft`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(outline ? { outline: { sections: outline } } : {}),
    signal,
  })
}

export function suggestQuestions(
  documentId: string,
  text: string,
  signal?: AbortSignal,
): Promise<SuggestedQuestions> {
  return request(`/api/documents/${documentId}/ai/questions`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ text }),
    signal,
  })
}

export function rewriteBlock(
  documentId: string,
  input: RewriteInput,
  signal?: AbortSignal,
): Promise<{ rewritten: string }> {
  return request(`/api/documents/${documentId}/ai/rewrite`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(input),
    signal,
  })
}

export function createSnapshot(
  documentId: string,
  reason: string,
): Promise<SnapshotSummary> {
  return request(`/api/documents/${documentId}/snapshots`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ reason }),
  })
}

export function listSnapshots(documentId: string): Promise<SnapshotSummary[]> {
  return request(`/api/documents/${documentId}/snapshots`)
}

export function restoreSnapshot(
  documentId: string,
  snapshotId: string,
): Promise<Draft> {
  return request(
    `/api/documents/${documentId}/snapshots/${snapshotId}/restore`,
    {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: '{}',
    },
  )
}
