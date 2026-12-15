import { rm } from 'node:fs/promises'
import { defaultDataDir } from './paths'

export default async function globalTeardown() {
  // When running against an external server (Docker), or when the caller chose
  // a custom directory, leave the data alone.
  if (process.env.E2E_BASE_URL || process.env.E2E_DATA_DIR) return
  await rm(defaultDataDir, { recursive: true, force: true })
}
