import { fileURLToPath } from 'node:url'

// Default disposable data directory for local/CI runs (repo root).
export const defaultDataDir = fileURLToPath(new URL('../../.e2e-data', import.meta.url))
