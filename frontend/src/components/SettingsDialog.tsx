import { useCallback, useEffect, useState, type FormEvent } from 'react'
import {
  deleteProvider,
  getMediaStatus,
  listProviders,
  saveProvider,
  testProvider,
  type MediaStatus,
  type ProviderView,
} from '../api'
import { useTheme } from '../theme'

type Props = {
  onClose: () => void
  onError: (message: string) => void
}

const DEFAULTS = {
  base_url: 'https://api.openai.com/v1',
  model: 'gpt-4o-mini',
}

function sameServer(left: string, right: string): boolean {
  try {
    return new URL(left.trim()).origin === new URL(right.trim()).origin
  } catch {
    return false
  }
}

export function SettingsDialog({ onClose, onError }: Props) {
  const { theme, setTheme } = useTheme()
  const [providers, setProviders] = useState<ProviderView[]>([])
  const [media, setMedia] = useState<MediaStatus | null>(null)
  const [baseUrl, setBaseUrl] = useState(DEFAULTS.base_url)
  const [model, setModel] = useState(DEFAULTS.model)
  const [apiKey, setApiKey] = useState('')
  const [consent, setConsent] = useState(false)
  const [hasKey, setHasKey] = useState(false)
  const [busy, setBusy] = useState(false)
  const [message, setMessage] = useState<{ ok: boolean; text: string } | null>(null)

  const saved = providers.find((provider) => provider.capability === 'vision')
  const keyIsForThisServer = hasKey && saved !== undefined && sameServer(saved.base_url, baseUrl)

  // Consent and the saved key belong to one server, so a new address starts without them.
  function changeBaseUrl(next: string) {
    if (!sameServer(baseUrl, next)) {
      setConsent(saved !== undefined && sameServer(saved.base_url, next) && saved.consent)
    }
    setBaseUrl(next)
  }

  const load = useCallback(async () => {
    try {
      const [list, status] = await Promise.all([listProviders(), getMediaStatus()])
      setProviders(list)
      setMedia(status)
      const vision = list.find((provider) => provider.capability === 'vision')
      if (vision) {
        setBaseUrl(vision.base_url)
        setModel(vision.model)
        setHasKey(vision.has_key)
        setConsent(vision.consent)
      }
    } catch (error) {
      onError(error instanceof Error ? error.message : String(error))
    }
  }, [onError])

  useEffect(() => {
    void load()
  }, [load])

  useEffect(() => {
    function handleKey(event: KeyboardEvent) {
      if (event.key === 'Escape') onClose()
    }
    window.addEventListener('keydown', handleKey)
    return () => window.removeEventListener('keydown', handleKey)
  }, [onClose])

  async function handleSave(event: FormEvent) {
    event.preventDefault()
    setBusy(true)
    setMessage(null)
    try {
      const saved = await saveProvider('vision', {
        base_url: baseUrl.trim(),
        model: model.trim(),
        api_key: apiKey ? apiKey : undefined,
        consent,
      })
      setHasKey(saved.has_key)
      setConsent(saved.consent)
      setApiKey('')
      setProviders((current) => [
        ...current.filter((provider) => provider.capability !== 'vision'),
        saved,
      ])
      setMessage({ ok: true, text: 'Vision provider saved.' })
    } catch (error) {
      onError(error instanceof Error ? error.message : String(error))
    } finally {
      setBusy(false)
    }
  }

  async function handleTest() {
    setBusy(true)
    setMessage(null)
    try {
      const result = await testProvider('vision')
      setMessage({ ok: result.ok, text: result.message })
    } catch (error) {
      onError(error instanceof Error ? error.message : String(error))
    } finally {
      setBusy(false)
    }
  }

  async function handleDelete() {
    if (!window.confirm('Remove the vision provider configuration?')) return
    setBusy(true)
    try {
      await deleteProvider('vision')
      setBaseUrl(DEFAULTS.base_url)
      setModel(DEFAULTS.model)
      setHasKey(false)
      setConsent(false)
      setApiKey('')
      setProviders((current) => current.filter((provider) => provider.capability !== 'vision'))
      setMessage({ ok: true, text: 'Provider removed.' })
    } catch (error) {
      onError(error instanceof Error ? error.message : String(error))
    } finally {
      setBusy(false)
    }
  }

  return (
    <div
      className="dialog-backdrop"
      role="presentation"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onClose()
      }}
    >
      <div className="dialog" role="dialog" aria-modal="true" aria-labelledby="settings-title">
        <header className="dialog-header">
          <h2 id="settings-title">Settings</h2>
          <button type="button" className="link" onClick={onClose}>
            Close
          </button>
        </header>

        <section className="settings-section">
          <h3>Appearance</h3>
          <label className="theme-toggle">
            <input
              type="checkbox"
              role="switch"
              checked={theme === 'dark'}
              onChange={(event) => setTheme(event.target.checked ? 'dark' : 'light')}
            />
            Dark mode
          </label>
          <p className="muted small">Switch between the Nord light and Nord dark themes.</p>
        </section>

        <section className="settings-section">
          <h3>Vision provider (OCR)</h3>
          <p className="muted small">
            Images are sent to this OpenAI-compatible endpoint for text extraction. Audio is
            transcribed locally with Whisper by default.
          </p>

          <form className="settings-form" onSubmit={(event) => void handleSave(event)}>
            <label>
              Base URL
              <input
                autoFocus
                value={baseUrl}
                onChange={(event) => changeBaseUrl(event.target.value)}
                placeholder="https://api.openai.com/v1"
                required
              />
            </label>
            <label>
              Model
              <input
                value={model}
                onChange={(event) => setModel(event.target.value)}
                placeholder="gpt-4o-mini"
                required
              />
            </label>
            <label>
              API key
              <input
                type="password"
                value={apiKey}
                onChange={(event) => setApiKey(event.target.value)}
                placeholder={keyIsForThisServer ? '•••••• (saved)' : 'sk-…'}
                autoComplete="off"
              />
            </label>
            <label className="checkbox">
              <input
                type="checkbox"
                checked={consent}
                onChange={(event) => setConsent(event.target.checked)}
              />
              I understand images will be sent to this provider for OCR.
            </label>

            <div className="dialog-actions">
              <button type="submit" className="primary" disabled={busy}>
                Save
              </button>
              <button type="button" onClick={() => void handleTest()} disabled={busy}>
                Test connection
              </button>
              {providers.some((provider) => provider.capability === 'vision') ? (
                <button
                  type="button"
                  className="danger ghost"
                  onClick={() => void handleDelete()}
                  disabled={busy}
                >
                  Remove
                </button>
              ) : null}
            </div>
          </form>

          {message ? (
            <p className={message.ok ? 'ok small' : 'error small'} role="status">
              {message.text}
            </p>
          ) : null}
        </section>

        <section className="settings-section">
          <h3>Local Whisper</h3>
          {media ? (
            media.whisper.available ? (
              <p className="ok small">Ready — {media.whisper.model}</p>
            ) : (
              <div>
                <p className="error small">
                  Not installed. Run <code>make setup-whisper</code> to download the binary and
                  model.
                </p>
                <p className="muted small">
                  Looked for {media.whisper.binary} and {media.whisper.model}
                </p>
              </div>
            )
          ) : (
            <p className="muted small">Checking…</p>
          )}
        </section>
      </div>
    </div>
  )
}
