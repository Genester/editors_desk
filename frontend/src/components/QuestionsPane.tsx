import { useEffect, useRef, useState } from 'react'
import { suggestQuestions } from '../api'

type Props = {
  documentId: string
  getArticleText: () => string
  onError: (message: string) => void
}

export function QuestionsPane({ documentId, getArticleText, onError }: Props) {
  const [questions, setQuestions] = useState<string[] | null>(null)
  const [busy, setBusy] = useState(false)
  const [notice, setNotice] = useState<string | null>(null)
  const abortRef = useRef<AbortController | null>(null)

  useEffect(() => {
    return () => {
      abortRef.current?.abort()
    }
  }, [])

  async function generate() {
    const text = getArticleText().trim()
    if (!text) {
      setNotice('Write or generate the article first, then ask for questions.')
      return
    }

    abortRef.current?.abort()
    const controller = new AbortController()
    abortRef.current = controller
    setBusy(true)
    setNotice(null)
    try {
      const result = await suggestQuestions(documentId, text, controller.signal)
      setQuestions(result.questions)
      if (result.questions.length === 0) {
        setNotice('No follow-up questions were suggested.')
      }
    } catch (error) {
      if (!isAbortError(error)) {
        onError(error instanceof Error ? error.message : String(error))
      }
    } finally {
      if (abortRef.current === controller) {
        abortRef.current = null
        setBusy(false)
      }
    }
  }

  function cancel() {
    abortRef.current?.abort()
    abortRef.current = null
    setBusy(false)
  }

  return (
    <section aria-labelledby="questions-heading">
      <h2 id="questions-heading" className="section-heading">
        Questions
      </h2>
      <p className="muted small">
        Follow-up questions the article leaves open. Answer them in notes, upload the notes,
        and insert them into the draft.
      </p>

      <div className="question-actions">
        <button
          type="button"
          className={questions === null ? 'primary' : undefined}
          disabled={busy}
          onClick={() => void generate()}
        >
          {busy
            ? 'Generating…'
            : questions === null
              ? 'Generate questions'
              : 'Regenerate questions'}
        </button>
        {busy ? (
          <button type="button" onClick={cancel}>
            Cancel
          </button>
        ) : null}
      </div>

      {notice ? (
        <p className="muted small" role="status">
          {notice}
        </p>
      ) : null}

      {questions !== null ? (
        questions.length === 0 ? (
          <p className="muted small">The article appears to be complete.</p>
        ) : (
          <ol className="question-list">
            {questions.map((question, index) => (
              <li key={`${index}-${question}`}>{question}</li>
            ))}
          </ol>
        )
      ) : null}
    </section>
  )
}

function isAbortError(error: unknown): boolean {
  return (
    error instanceof DOMException
      ? error.name === 'AbortError'
      : error instanceof Error && error.name === 'AbortError'
  )
}
