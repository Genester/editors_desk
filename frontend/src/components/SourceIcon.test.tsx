import { render } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import { SourceIcon } from './SourceIcon'

describe('SourceIcon', () => {
  it('renders a format-specific icon for each source kind', () => {
    const cases = [
      ['text', 'notes.txt', 'source-icon-text', 'Text file (.txt)'],
      ['markdown', 'draft.md', 'source-icon-markdown', 'Markdown file (.md)'],
      ['docx', 'brief.docx', 'source-icon-docx', 'Word document (.docx)'],
      ['pdf', 'report.pdf', 'source-icon-pdf', 'PDF document (.pdf)'],
      ['image', 'scan.png', 'source-icon-image', 'Image (.png)'],
      ['audio', 'interview.mp3', 'source-icon-audio', 'Audio (.mp3)'],
    ] as const

    for (const [kind, name, className, label] of cases) {
      const { container, unmount } = render(<SourceIcon kind={kind} name={name} />)
      const icon = container.querySelector(`.${className}`)
      expect(icon).not.toBeNull()
      expect(icon).toHaveAttribute('title', label)
      expect(icon?.querySelector('svg')).not.toBeNull()
      unmount()
    }
  })
})
