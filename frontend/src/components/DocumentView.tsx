import { useEffect, useRef, useState } from 'react'
import { uploadSource, type DocumentDetail, type Source } from '../api'
import { OutlinePane } from './document/OutlinePane'
import { SourceItem } from './document/SourceItem'
import { UploadPanel } from './document/UploadPanel'
import { DraftEditor, type DraftEditorHandle, type OutlineItem } from './DraftEditor'
import { QuestionsPane } from './QuestionsPane'

type Props = {
  detail: DocumentDetail
  /** Upload limit, once the backend has reported it. */
  maxFileBytes?: number
  onRename: (id: string, title: string) => Promise<void>
  onDeleteDocument: (id: string) => Promise<void>
  onRefresh: () => void
  onError: (message: string) => void
  onOpenSettings: () => void
}

export function DocumentView({
  detail,
  maxFileBytes,
  onRename,
  onDeleteDocument,
  onRefresh,
  onError,
  onOpenSettings,
}: Props) {
  const [title, setTitle] = useState(detail.document.title)
  const [uploading, setUploading] = useState(false)
  const [expandedId, setExpandedId] = useState<string | null>(null)
  const [sidebarPane, setSidebarPane] = useState<'sources' | 'outline' | 'questions'>('sources')
  const [outline, setOutline] = useState<OutlineItem[]>([])
  const editorRef = useRef<DraftEditorHandle>(null)

  useEffect(() => {
    setTitle(detail.document.title)
  }, [detail.document.title])

  useEffect(() => {
    if (expandedId && !detail.sources.some((source) => source.id === expandedId)) {
      setExpandedId(null)
    }
  }, [detail.sources, expandedId])

  async function handleFiles(files: FileList) {
    const list = Array.from(files)
    if (list.length === 0) return

    let uploaded = 0
    setUploading(true)
    try {
      for (const file of list) {
        await uploadSource(detail.document.id, file)
        uploaded += 1
      }
    } catch (error) {
      onError(error instanceof Error ? error.message : String(error))
    } finally {
      setUploading(false)
      // Show what did upload even when a later file failed.
      if (uploaded > 0) onRefresh()
    }
  }

  function handleRevealSource(seqNo: number) {
    const source = detail.sources.find((item) => item.seq_no === seqNo)
    if (!source) return
    setSidebarPane('sources')
    setExpandedId(source.id)
    window.setTimeout(() => {
      document
        .getElementById(`source-${source.id}`)
        ?.scrollIntoView({ behavior: 'smooth', block: 'center' })
    }, 50)
  }

  function handleInsertSource(source: Source, text: string) {
    editorRef.current?.insertSource(source.seq_no, text)
  }

  function commitTitle() {
    if (title.trim() && title.trim() !== detail.document.title) {
      void onRename(detail.document.id, title)
    } else {
      setTitle(detail.document.title)
    }
  }

  return (
    <div className="workspace">
      <article className="document-view">
        <header className="document-header">
          <input
            className="title-input"
            value={title}
            aria-label="Document title"
            onChange={(event) => setTitle(event.target.value)}
            onBlur={commitTitle}
            onKeyDown={(event) => {
              if (event.key === 'Enter') event.currentTarget.blur()
            }}
          />
          <button
            type="button"
            className="danger ghost"
            onClick={() => void onDeleteDocument(detail.document.id)}
          >
            Delete document
          </button>
        </header>

        <DraftEditor
          key={detail.document.id}
          ref={editorRef}
          documentId={detail.document.id}
          title={detail.document.title}
          sources={detail.sources}
          onRevealSource={handleRevealSource}
          onError={onError}
          onOutlineChange={setOutline}
        />
      </article>

      <aside className="source-sidebar" aria-label="Sources, outline, and questions">
        <div className="sidebar-tabs" role="tablist" aria-label="Right sidebar">
          <button
            type="button"
            role="tab"
            aria-selected={sidebarPane === 'sources'}
            className={`sidebar-tab ${sidebarPane === 'sources' ? 'active' : ''}`}
            onClick={() => setSidebarPane('sources')}
          >
            Sources <span className="muted">({detail.sources.length})</span>
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={sidebarPane === 'outline'}
            className={`sidebar-tab ${sidebarPane === 'outline' ? 'active' : ''}`}
            onClick={() => setSidebarPane('outline')}
          >
            Outline <span className="muted">({outline.length})</span>
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={sidebarPane === 'questions'}
            className={`sidebar-tab ${sidebarPane === 'questions' ? 'active' : ''}`}
            onClick={() => setSidebarPane('questions')}
          >
            Questions
          </button>
        </div>

        {sidebarPane === 'sources' ? (
          <>
            <UploadPanel
              uploading={uploading}
              maxFileBytes={maxFileBytes}
              onFiles={(files) => void handleFiles(files)}
            />

            <section aria-labelledby="sources-heading">
              <h2 id="sources-heading" className="section-heading">
                Sources <span className="muted">({detail.sources.length})</span>
              </h2>

              {detail.sources.length === 0 ? (
                <p className="muted small">
                  No sources yet. Each upload gets a number and stays linked to the draft.
                </p>
              ) : (
                <ul className="source-list">
                  {detail.sources.map((source) => (
                    <SourceItem
                      key={source.id}
                      source={source}
                      expanded={source.id === expandedId}
                      onToggle={() =>
                        setExpandedId((current) => (current === source.id ? null : source.id))
                      }
                      onRefresh={onRefresh}
                      onError={onError}
                      onOpenSettings={onOpenSettings}
                      onInsert={handleInsertSource}
                    />
                  ))}
                </ul>
              )}
            </section>
          </>
        ) : sidebarPane === 'outline' ? (
          <OutlinePane
            items={outline}
            onSelect={(item) => editorRef.current?.scrollToBlock(item.id)}
            onMove={(sourceId, targetId, position) =>
              editorRef.current?.moveSection(sourceId, targetId, position)
            }
          />
        ) : (
          <QuestionsPane
            key={detail.document.id}
            documentId={detail.document.id}
            getArticleText={() => editorRef.current?.getArticleText() ?? ''}
            onError={onError}
          />
        )}
      </aside>
    </div>
  )
}
