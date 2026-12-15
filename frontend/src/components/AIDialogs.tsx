import { useEffect, type ReactNode } from 'react'
import type { OrganizeProposal, OutlineSection, SnapshotSummary } from '../api'
import { wordDiff } from '../lib/wordDiff'

type BackdropProps = {
  children: ReactNode
  labelledBy: string
  onClose: () => void
}

function Backdrop({ children, labelledBy, onClose }: BackdropProps) {
  useEffect(() => {
    function handleKey(event: KeyboardEvent) {
      if (event.key === 'Escape') onClose()
    }
    window.addEventListener('keydown', handleKey)
    return () => window.removeEventListener('keydown', handleKey)
  }, [onClose])

  return (
    <div
      className="dialog-backdrop"
      role="presentation"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onClose()
      }}
    >
      <div className="dialog" role="dialog" aria-modal="true" aria-labelledby={labelledBy}>
        {children}
      </div>
    </div>
  )
}

export function OrganizeDialog({
  proposal,
  busy,
  onGenerate,
  onClose,
}: {
  proposal: OrganizeProposal
  busy: boolean
  onGenerate: (sections: OutlineSection[]) => void
  onClose: () => void
}) {
  return (
    <Backdrop labelledBy="organize-title" onClose={onClose}>
      <header className="dialog-header">
        <h2 id="organize-title">Proposed outline</h2>
        <button type="button" className="link" onClick={onClose} autoFocus>
          Close
        </button>
      </header>

      <ol className="outline-list">
        {proposal.sections.map((section, index) => (
          <li key={`${section.title}-${index}`}>
            <strong>{section.title}</strong>
            {section.summary ? <p>{section.summary}</p> : null}
            <div className="chips">
              {section.source_numbers.map((seqNo) => (
                <span key={seqNo} className="chip static">
                  [{seqNo}]
                </span>
              ))}
            </div>
          </li>
        ))}
      </ol>

      {proposal.duplicates.length > 0 ? (
        <section className="settings-section">
          <h3>Possible duplicates</h3>
          <ul className="plain-list">
            {proposal.duplicates.map((duplicate, index) => (
              <li key={index}>
                {duplicate.source_numbers.map((seqNo) => `[${seqNo}]`).join(', ')}
                {duplicate.reason ? ` — ${duplicate.reason}` : ''}
              </li>
            ))}
          </ul>
        </section>
      ) : null}

      {proposal.notes ? <p className="muted small">{proposal.notes}</p> : null}

      <div className="dialog-actions">
        <button
          type="button"
          className="primary"
          disabled={busy}
          onClick={() => onGenerate(proposal.sections)}
        >
          Generate draft from outline
        </button>
        <button type="button" onClick={onClose} disabled={busy}>
          Cancel
        </button>
      </div>
    </Backdrop>
  )
}

export function DiffDialog({
  original,
  suggested,
  busy,
  onAccept,
  onReject,
}: {
  original: string
  suggested: string
  busy: boolean
  onAccept: () => void
  onReject: () => void
}) {
  const segments = wordDiff(original, suggested)

  return (
    <Backdrop labelledBy="diff-title" onClose={onReject}>
      <header className="dialog-header">
        <h2 id="diff-title">Suggested rewrite</h2>
        <button type="button" className="link" onClick={onReject}>
          Close
        </button>
      </header>

      <div className="diff-view" aria-label="Difference between original and suggested text">
        {segments.map((segment, index) =>
          segment.type === 'equal' ? (
            <span key={index}>{segment.text}</span>
          ) : segment.type === 'added' ? (
            <ins key={index}>{segment.text}</ins>
          ) : (
            <del key={index}>{segment.text}</del>
          ),
        )}
      </div>

      <div className="dialog-actions">
        <button type="button" className="primary" disabled={busy} onClick={onAccept}>
          Accept rewrite
        </button>
        <button type="button" disabled={busy} onClick={onReject}>
          Reject
        </button>
      </div>
    </Backdrop>
  )
}

export function HistoryDialog({
  snapshots,
  busy,
  onRestore,
  onClose,
}: {
  snapshots: SnapshotSummary[]
  busy: boolean
  onRestore: (snapshotId: string) => void
  onClose: () => void
}) {
  return (
    <Backdrop labelledBy="history-title" onClose={onClose}>
      <header className="dialog-header">
        <h2 id="history-title">Draft history</h2>
        <button type="button" className="link" onClick={onClose}>
          Close
        </button>
      </header>

      {snapshots.length === 0 ? (
        <p className="muted">
          No snapshots yet. One is saved automatically before AI draft generation and
          before you accept a rewrite.
        </p>
      ) : (
        <ul className="snapshot-list">
          {snapshots.map((snapshot) => (
            <li key={snapshot.id}>
              <div>
                <strong>{snapshot.reason}</strong>
                <div className="muted small">
                  {new Date(snapshot.created_at).toLocaleString()} ·{' '}
                  {snapshot.block_count} block{snapshot.block_count === 1 ? '' : 's'}
                </div>
              </div>
              <button
                type="button"
                disabled={busy}
                onClick={() => onRestore(snapshot.id)}
              >
                Restore
              </button>
            </li>
          ))}
        </ul>
      )}
    </Backdrop>
  )
}
