import { expect, test, type APIRequestContext, type Page } from '@playwright/test'
import { readFileSync } from 'node:fs'

// Documents created by the suite are removed through the API afterwards so the
// persistent Docker volume does not accumulate test data.
const createdDocumentIds: string[] = []

test.afterEach(async ({ request }) => {
  for (const id of createdDocumentIds.splice(0)) {
    await request.delete(`/api/documents/${id}`)
  }
})

async function createDocument(
  page: Page,
  request: APIRequestContext,
  title: string,
): Promise<string> {
  await page.getByRole('button', { name: 'New document' }).click()

  const titleInput = page.getByLabel('Document title')
  await expect(titleInput).toHaveValue('Untitled document')
  await titleInput.fill(title)
  await titleInput.press('Enter')

  await expect(page.locator('.document-item', { hasText: title })).toBeVisible()

  const response = await request.get('/api/documents')
  expect(response.ok()).toBeTruthy()
  const documents = (await response.json()) as { id: string; title: string }[]
  const document = documents.find((item) => item.title === title)
  expect(document, `document ${title} should exist`).toBeTruthy()
  createdDocumentIds.push(document!.id)
  return document!.id
}

test('loads the app and reports backend health', async ({ page }) => {
  await page.goto('/')

  await expect(page.getByRole('heading', { name: "Editors' Desk" })).toBeVisible()
  await expect(page.getByText(/backend ok/)).toBeVisible()
  await expect(page.getByRole('button', { name: 'New document' })).toBeVisible()
})

test('upload, insert source, autosave, reload, and export', async ({ page, request }) => {
  const title = `E2E ${Date.now()}`
  const firstParagraph = 'First paragraph from the uploaded source.'
  const secondParagraph = 'Second paragraph stays in the same block flow.'

  await page.goto('/')
  await createDocument(page, request, title)

  await page.locator('input[type="file"]').setInputFiles({
    name: 'notes.txt',
    mimeType: 'text/plain',
    buffer: Buffer.from(`${firstParagraph}\n\n${secondParagraph}\n`),
  })

  const sourceCard = page.locator('.source-card', { hasText: 'notes.txt' })
  await expect(sourceCard.locator('.badge')).toHaveText('ready', { timeout: 30_000 })

  await sourceCard.getByRole('button', { name: 'Insert', exact: true }).click()

  const editor = page.getByLabel('Draft editor')
  await expect(editor).toContainText(firstParagraph)
  await expect(editor).toContainText(secondParagraph)
  await expect(editor.locator('[data-sources="1"]')).toHaveCount(2)
  await expect(page.getByText('Saved', { exact: true })).toBeVisible({ timeout: 15_000 })
  await expect(editor.locator('[data-sources="1"][data-source-label*="%"]')).toHaveCount(2)

  // Reload proves the draft was persisted and provenance survived the round trip.
  await page.reload()
  await page.locator('.document-item', { hasText: title }).click()
  await expect(editor).toContainText(firstParagraph)
  await expect(editor.locator('[data-sources="1"]')).toHaveCount(2)

  // Export from the format menu.
  await page.getByRole('button', { name: 'Export' }).click()
  const markdownDownload = page.waitForEvent('download')
  await page.getByRole('menuitem', { name: /Markdown/ }).click()
  const markdown = await markdownDownload
  expect(markdown.suggestedFilename()).toBe(`${title}.md`)
  const markdownBody = readFileSync((await markdown.path())!, 'utf8')
  expect(markdownBody).toContain(firstParagraph)

  // DOCX and PDF are generated server-side; check their magic bytes.
  await page.getByRole('button', { name: 'Export' }).click()
  const docxDownload = page.waitForEvent('download')
  await page.getByRole('menuitem', { name: /Word/ }).click()
  const docx = await docxDownload
  expect(docx.suggestedFilename()).toBe(`${title}.docx`)
  expect(
    readFileSync((await docx.path())!)
      .subarray(0, 2)
      .toString(),
  ).toBe('PK')

  await page.getByRole('button', { name: 'Export' }).click()
  const pdfDownload = page.waitForEvent('download')
  await page.getByRole('menuitem', { name: /PDF/ }).click()
  const pdf = await pdfDownload
  expect(pdf.suggestedFilename()).toBe(`${title}.pdf`)
  expect(
    readFileSync((await pdf.path())!)
      .subarray(0, 4)
      .toString(),
  ).toBe('%PDF')
})

test('left sidebar collapses and sources live in a right sidebar', async ({ page, request }) => {
  await page.goto('/')

  await expect(page.getByRole('heading', { name: "Editors' Desk" })).toBeVisible()
  await page.getByRole('button', { name: 'Collapse sidebar' }).click()
  await expect(page.getByRole('button', { name: 'Expand sidebar' })).toBeVisible()
  await expect(page.getByRole('heading', { name: "Editors' Desk" })).toBeHidden()

  // The collapsed state survives a reload.
  await page.reload()
  await expect(page.getByRole('button', { name: 'Expand sidebar' })).toBeVisible()
  await page.getByRole('button', { name: 'Expand sidebar' }).click()
  await expect(page.getByRole('heading', { name: "Editors' Desk" })).toBeVisible()

  await createDocument(page, request, `E2E Layout ${Date.now()}`)

  const sourcesSidebar = page.getByRole('complementary', {
    name: 'Sources, outline, and questions',
  })
  await expect(sourcesSidebar).toBeVisible()
  await expect(sourcesSidebar.getByRole('heading', { name: 'Upload files' })).toBeVisible()
  await expect(sourcesSidebar.getByRole('heading', { name: /Sources/ })).toBeVisible()
  await expect(sourcesSidebar.locator('input[type="file"]')).toBeAttached()

  await sourcesSidebar.getByRole('tab', { name: /Outline/ }).click()
  await expect(sourcesSidebar.getByRole('heading', { name: 'Outline' })).toBeVisible()
  await expect(sourcesSidebar.getByText(/No headings yet/)).toBeVisible()

  await sourcesSidebar.getByRole('tab', { name: /Questions/ }).click()
  await expect(sourcesSidebar.getByRole('heading', { name: 'Questions' })).toBeVisible()
  await expect(sourcesSidebar.getByRole('button', { name: 'Generate questions' })).toBeVisible()

  const editorBox = await page.locator('.editor-shell').boundingBox()
  const sidebarBox = await sourcesSidebar.boundingBox()
  expect(editorBox).not.toBeNull()
  expect(sidebarBox).not.toBeNull()
  expect(sidebarBox!.x).toBeGreaterThan(editorBox!.x)
})

test('settings dialog opens and closes with Escape', async ({ page }) => {
  await page.goto('/')
  await page.getByRole('button', { name: 'Settings' }).click()

  const dialog = page.getByRole('dialog')
  await expect(dialog).toBeVisible()

  await page.keyboard.press('Escape')
  await expect(dialog).toBeHidden()
})
