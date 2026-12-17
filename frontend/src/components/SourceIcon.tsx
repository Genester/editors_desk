import type { SourceKind } from '../api'

const LABELS: Record<SourceKind, string> = {
  text: 'Text file',
  markdown: 'Markdown file',
  docx: 'Word document',
  pdf: 'PDF document',
  image: 'Image',
  audio: 'Audio',
}

type Props = {
  kind: SourceKind
  name?: string
}

export function SourceIcon({ kind, name }: Props) {
  const extension = name?.includes('.') ? name.split('.').pop()?.toLowerCase() : undefined
  const label = extension ? `${LABELS[kind]} (.${extension})` : LABELS[kind]

  return (
    <span
      className={`source-icon source-icon-${kind}`}
      title={label}
      aria-hidden="true"
    >
      <svg
        viewBox="0 0 20 20"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.4"
        strokeLinecap="round"
        strokeLinejoin="round"
      >
        {kind === 'image' ? (
          <>
            <rect x="3" y="4" width="14" height="12" rx="2" />
            <circle cx="7.3" cy="8.2" r="1.2" />
            <path d="M4 15l3.5-4 2.8 3 1.8-1.8L15 15" />
          </>
        ) : kind === 'audio' ? (
          <>
            <path d="M8.5 5v9.5M8.5 5l7-1.5v8.5" />
            <circle cx="6.5" cy="14.5" r="2" />
            <circle cx="13.5" cy="12" r="2" />
          </>
        ) : (
          <>
            <path d="M5.5 2.5h5.7L15.5 7v10a1 1 0 0 1-1 1h-9a1 1 0 0 1-1-1V3.5a1 1 0 0 1 1-1Z" />
            <path d="M11.2 2.5V7h4.3" />
            {kind === 'text' ? (
              <path d="M7 10.5h6M7 13h6M7 15.5h3.5" />
            ) : kind === 'markdown' ? (
              <>
                <path d="M7 14.8v-4.2l1.8 2.2 1.8-2.2v4.2" />
                <path d="M12.6 10.6v4.2M11.2 13.4l1.4 1.4 1.4-1.4" />
              </>
            ) : kind === 'docx' ? (
              <path d="M6.8 10.4 8 15l2-3.8 2 3.8 1.2-4.6" />
            ) : (
              <text
                x="10"
                y="15"
                textAnchor="middle"
                fontSize="5"
                fontWeight="700"
                fill="currentColor"
                stroke="none"
              >
                PDF
              </text>
            )}
          </>
        )}
      </svg>
    </span>
  )
}
