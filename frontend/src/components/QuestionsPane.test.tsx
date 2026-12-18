import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { suggestQuestions } from '../api'
import { QuestionsPane } from './QuestionsPane'

vi.mock('../api', () => ({
  suggestQuestions: vi.fn(),
}))

describe('QuestionsPane', () => {
  beforeEach(() => {
    vi.mocked(suggestQuestions).mockReset()
  })

  it('generates follow-up questions from the article text', async () => {
    vi.mocked(suggestQuestions).mockResolvedValue({
      questions: [
        'What evidence supports the main claim?',
        'Which examples would make the workflow clearer?',
      ],
    })
    const getArticleText = vi.fn(() => 'The article argues for local-first tools.')
    const user = userEvent.setup()

    render(
      <QuestionsPane
        documentId="doc-1"
        getArticleText={getArticleText}
        onError={vi.fn()}
      />,
    )

    await user.click(screen.getByRole('button', { name: 'Generate questions' }))

    await waitFor(() =>
      expect(suggestQuestions).toHaveBeenCalledWith(
        'doc-1',
        'The article argues for local-first tools.',
        expect.any(AbortSignal),
      ),
    )
    expect(
      await screen.findByText('What evidence supports the main claim?'),
    ).toBeInTheDocument()
    expect(
      screen.getByText('Which examples would make the workflow clearer?'),
    ).toBeInTheDocument()
    expect(getArticleText).toHaveBeenCalledOnce()
  })

  it('asks for article text before calling the AI', async () => {
    const getArticleText = vi.fn(() => '   ')
    const user = userEvent.setup()

    render(
      <QuestionsPane
        documentId="doc-1"
        getArticleText={getArticleText}
        onError={vi.fn()}
      />,
    )

    await user.click(screen.getByRole('button', { name: 'Generate questions' }))

    expect(
      await screen.findByRole('status'),
    ).toHaveTextContent(/Write or generate the article first/i)
    expect(suggestQuestions).not.toHaveBeenCalled()
  })
})
