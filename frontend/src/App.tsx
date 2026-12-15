import { useEffect, useState } from 'react'
import './App.css'

type Health = {
  status: string
  service: string
  version: string
}

function App() {
  const [health, setHealth] = useState<Health | null>(null)
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    fetch('/api/health')
      .then((res) => {
        if (!res.ok) throw new Error(`HTTP ${res.status}`)
        return res.json() as Promise<Health>
      })
      .then(setHealth)
      .catch((err: unknown) =>
        setError(err instanceof Error ? err.message : String(err)),
      )
  }, [])

  return (
    <main>
      <h1>Editors Desk</h1>
      <p className="subtitle">React + TypeScript (Bun) frontend, Rust (axum) backend.</p>

      <section className="card">
        <h2>Backend health</h2>
        {health ? (
          <p className="ok">
            {health.status} — {health.service} v{health.version}
          </p>
        ) : error ? (
          <p className="error">Unreachable: {error}</p>
        ) : (
          <p>Checking…</p>
        )}
      </section>

      <p className="hint">
        Edit <code>src/App.tsx</code> to get started. API requests to{' '}
        <code>/api</code> are proxied to the backend on port 8080.
      </p>
    </main>
  )
}

export default App
