type Props = {
  busy: boolean
  onOrganize: () => void
  onGenerate: () => void
  onRewrite: (mode: 'grammar' | 'style') => void
  onHistory: () => void
  onCancel: () => void
}

export function AiBar({ busy, onOrganize, onGenerate, onRewrite, onHistory, onCancel }: Props) {
  return (
    <div className="ai-bar">
      <span className="ai-label">AI</span>
      <button type="button" className="link small" disabled={busy} onClick={() => onOrganize()}>
        Organize notes
      </button>
      <button type="button" className="link small" disabled={busy} onClick={() => onGenerate()}>
        Generate draft
      </button>
      <button
        type="button"
        className="link small"
        disabled={busy}
        onClick={() => onRewrite('grammar')}
      >
        Fix grammar
      </button>
      <button
        type="button"
        className="link small"
        disabled={busy}
        onClick={() => onRewrite('style')}
      >
        Style…
      </button>
      <span className="toolbar-spacer" />
      <button type="button" className="link small" disabled={busy} onClick={() => onHistory()}>
        History
      </button>
      {busy ? (
        <button type="button" className="link small" onClick={onCancel}>
          Cancel
        </button>
      ) : null}
    </div>
  )
}
