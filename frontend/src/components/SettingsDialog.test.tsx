import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { getMediaStatus, listProviders, saveProvider, testProvider } from '../api'
import { SettingsDialog } from './SettingsDialog'
import { THEME_STORAGE_KEY } from '../theme'
import { ThemeProvider } from '../ThemeProvider'

vi.mock('../api', () => ({
  listProviders: vi.fn(),
  getMediaStatus: vi.fn(),
  saveProvider: vi.fn(),
  deleteProvider: vi.fn(),
  testProvider: vi.fn(),
}))

const onError = vi.fn()
const onClose = vi.fn()

beforeEach(() => {
  onError.mockReset()
  onClose.mockReset()
  localStorage.clear()
  delete document.documentElement.dataset.theme

  vi.mocked(listProviders).mockResolvedValue([])
  vi.mocked(getMediaStatus).mockResolvedValue({
    whisper: {
      available: false,
      binary: '/data/tools/whisper/whisper-cli',
      model: '/data/tools/whisper/ggml-base.en.bin',
    },
  })
  vi.mocked(saveProvider).mockResolvedValue({
    capability: 'vision',
    base_url: 'http://127.0.0.1:9999/v1',
    model: 'test-vision',
    has_key: true,
    local: true,
    consent: true,
  })
  vi.mocked(testProvider).mockResolvedValue({
    ok: true,
    message: 'Provider replied: OK',
  })
})

describe('SettingsDialog', () => {
  it('shows the local Whisper status and saves a provider', async () => {
    const user = userEvent.setup()
    render(<SettingsDialog onClose={onClose} onError={onError} />)

    await screen.findByRole('dialog')
    await waitFor(() => expect(listProviders).toHaveBeenCalledOnce())

    expect(screen.getByText(/Not installed/)).toBeInTheDocument()
    expect(screen.getByText(/make setup-whisper/)).toBeInTheDocument()

    const baseUrl = screen.getByLabelText('Base URL')
    const model = screen.getByLabelText('Model')
    const apiKey = screen.getByLabelText('API key')

    await user.clear(baseUrl)
    await user.type(baseUrl, 'http://127.0.0.1:9999/v1')
    await user.clear(model)
    await user.type(model, 'test-vision')
    await user.type(apiKey, 'secret')
    await user.click(screen.getByLabelText(/I understand images will be sent/i))
    await user.click(screen.getByRole('button', { name: 'Save' }))

    await waitFor(() =>
      expect(saveProvider).toHaveBeenCalledWith('vision', {
        base_url: 'http://127.0.0.1:9999/v1',
        model: 'test-vision',
        api_key: 'secret',
        consent: true,
      }),
    )
    expect(await screen.findByText('Vision provider saved.')).toBeInTheDocument()
    expect(onError).not.toHaveBeenCalled()
  })

  it('tests the saved provider connection', async () => {
    vi.mocked(listProviders).mockResolvedValue([
      {
        capability: 'vision',
        base_url: 'https://api.example.com/v1',
        model: 'gpt-4o-mini',
        has_key: true,
        local: false,
        consent: true,
      },
    ])

    const user = userEvent.setup()
    render(<SettingsDialog onClose={onClose} onError={onError} />)

    await screen.findByDisplayValue('https://api.example.com/v1')
    await user.click(screen.getByRole('button', { name: 'Test connection' }))

    expect(await screen.findByText('Provider replied: OK')).toBeInTheDocument()
    expect(testProvider).toHaveBeenCalledWith('vision')
  })

  it('asks for consent and a key again when the server changes', async () => {
    vi.mocked(listProviders).mockResolvedValue([
      {
        capability: 'vision',
        base_url: 'https://api.example.com/v1',
        model: 'gpt-4o-mini',
        has_key: true,
        local: false,
        consent: true,
      },
    ])

    const user = userEvent.setup()
    render(<SettingsDialog onClose={onClose} onError={onError} />)
    const baseUrl = await screen.findByDisplayValue('https://api.example.com/v1')
    const consent = screen.getByLabelText(/I understand images will be sent/i)
    const apiKey = screen.getByLabelText('API key')
    expect(consent).toBeChecked()

    await user.type(baseUrl, '/beta')
    expect(consent).toBeChecked()
    expect(apiKey).toHaveAttribute('placeholder', expect.stringContaining('saved'))

    await user.clear(baseUrl)
    await user.type(baseUrl, 'https://other.example/v1')
    expect(consent).not.toBeChecked()
    expect(apiKey).toHaveAttribute('placeholder', 'sk-…')

    await user.clear(baseUrl)
    await user.type(baseUrl, 'https://api.example.com/v1')
    expect(consent).toBeChecked()
  })

  it('closes on Escape', async () => {
    const user = userEvent.setup()
    render(<SettingsDialog onClose={onClose} onError={onError} />)

    await screen.findByRole('dialog')
    await user.keyboard('{Escape}')
    expect(onClose).toHaveBeenCalledOnce()
  })

  it('toggles between light and dark themes and persists the choice', async () => {
    const user = userEvent.setup()
    render(
      <ThemeProvider>
        <SettingsDialog onClose={onClose} onError={onError} />
      </ThemeProvider>,
    )

    const toggle = await screen.findByRole('switch', { name: 'Dark mode' })
    expect(toggle).not.toBeChecked()
    expect(document.documentElement.dataset.theme).toBe('light')

    await user.click(toggle)
    expect(toggle).toBeChecked()
    expect(document.documentElement.dataset.theme).toBe('dark')
    expect(localStorage.getItem(THEME_STORAGE_KEY)).toBe('dark')

    await user.click(toggle)
    expect(toggle).not.toBeChecked()
    expect(document.documentElement.dataset.theme).toBe('light')
    expect(localStorage.getItem(THEME_STORAGE_KEY)).toBe('light')
  })
})
