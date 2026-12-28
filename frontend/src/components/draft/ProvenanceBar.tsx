import type { Source } from '../../api'
import type { SelectionInfo } from './document'

type Props = {
  selection: SelectionInfo | null
  sources: Source[]
  onChange: (origin: SelectionInfo['origin'], linked: number[]) => void
  onRevealSource: (seqNo: number) => void
}

/** Shows where the selected block came from and lets the author correct it. */
export function ProvenanceBar({ selection, sources, onChange, onRevealSource }: Props) {
  const unresolved = selection
    ? selection.sources.filter((seqNo) => !sources.some((source) => source.seq_no === seqNo))
    : []

  function toggleSource(seqNo: number) {
    if (!selection) return
    const linked = selection.sources.includes(seqNo)
    const next = linked
      ? selection.sources.filter((value) => value !== seqNo)
      : [...selection.sources, seqNo].sort((a, b) => a - b)
    onChange(next.length > 0 ? 'source' : 'new', next)
  }

  return (
    <div className="provenance-bar">
      {selection ? (
        <>
          <span className="muted small">Selected block</span>
          <span className={`badge ${selection.origin}`}>{selection.origin}</span>

          <span className="muted small">Sources:</span>
          <div className="chips">
            {sources.map((source) => {
              const linked = selection.sources.includes(source.seq_no)
              const confidence = linked
                ? selection.sourceMatches.find((match) => match.seq_no === source.seq_no)
                    ?.confidence
                : null
              return (
                <button
                  type="button"
                  key={source.id}
                  className={`chip ${linked ? 'active' : ''}`}
                  onClick={() => toggleSource(source.seq_no)}
                  title={`Toggle source ${source.seq_no}: ${source.original_name}${
                    confidence != null ? ` (${Math.round(confidence)}% word match)` : ''
                  }`}
                >
                  {source.seq_no}
                  {confidence != null ? (
                    <>
                      {' '}
                      <span className="chip-confidence">{Math.round(confidence)}%</span>
                    </>
                  ) : null}
                </button>
              )
            })}
            {unresolved.map((seqNo) => (
              <span key={seqNo} className="chip unresolved" title="Source deleted">
                [{seqNo}]
              </span>
            ))}
            {sources.length === 0 ? <span className="muted small">no sources yet</span> : null}
          </div>

          {selection.origin !== 'new' ? (
            <button type="button" className="link small" onClick={() => onChange('new', [])}>
              Mark as new
            </button>
          ) : null}

          {selection.sources.map((seqNo) => (
            <button
              type="button"
              key={seqNo}
              className="link small"
              onClick={() => onRevealSource(seqNo)}
            >
              Show [{seqNo}]
            </button>
          ))}
        </>
      ) : (
        <span className="muted small">
          Place the cursor in a block to see and edit its sources.
        </span>
      )}
    </div>
  )
}
