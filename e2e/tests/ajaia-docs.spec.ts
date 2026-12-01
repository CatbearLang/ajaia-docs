import { test, expect, type Page } from '@playwright/test';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import zlib from 'node:zlib';

/**
 * Pure Node.js multi-file STORED ZIP builder to synthesize genuine complex .docx files
 * (with headers, footers, embedded PNG images, colspan tables, and Office Math equations).
 */
function buildZipBuffer(entries: Array<{ name: string; data: Buffer }>): Buffer {
  const localParts: Buffer[] = [];
  const centralParts: Buffer[] = [];
  let offset = 0;

  for (const entry of entries) {
    const nameBuf = Buffer.from(entry.name, 'utf8');
    const data = entry.data;
    const crc = crc32(data);

    const localHeader = Buffer.alloc(30);
    localHeader.writeUInt32LE(0x04034b50, 0);
    localHeader.writeUInt16LE(20, 4);
    localHeader.writeUInt16LE(0, 6);
    localHeader.writeUInt16LE(0, 8);
    localHeader.writeUInt16LE(0, 10);
    localHeader.writeUInt16LE(0, 12);
    localHeader.writeUInt32LE(crc >>> 0, 14);
    localHeader.writeUInt32LE(data.length, 18);
    localHeader.writeUInt32LE(data.length, 22);
    localHeader.writeUInt16LE(nameBuf.length, 26);
    localHeader.writeUInt16LE(0, 28);

    const centralHeader = Buffer.alloc(46);
    centralHeader.writeUInt32LE(0x02014b50, 0);
    centralHeader.writeUInt16LE(20, 4);
    centralHeader.writeUInt16LE(20, 6);
    centralHeader.writeUInt16LE(0, 8);
    centralHeader.writeUInt16LE(0, 10);
    centralHeader.writeUInt16LE(0, 12);
    centralHeader.writeUInt16LE(0, 14);
    centralHeader.writeUInt32LE(crc >>> 0, 16);
    centralHeader.writeUInt32LE(data.length, 20);
    centralHeader.writeUInt32LE(data.length, 24);
    centralHeader.writeUInt16LE(nameBuf.length, 28);
    centralHeader.writeUInt16LE(0, 30);
    centralHeader.writeUInt16LE(0, 32);
    centralHeader.writeUInt16LE(0, 34);
    centralHeader.writeUInt16LE(0, 36);
    centralHeader.writeUInt32LE(0, 38);
    centralHeader.writeUInt32LE(offset, 42);

    localParts.push(localHeader, nameBuf, data);
    centralParts.push(centralHeader, nameBuf);
    offset += localHeader.length + nameBuf.length + data.length;
  }

  const centralBuf = Buffer.concat(centralParts);
  const eocd = Buffer.alloc(22);
  eocd.writeUInt32LE(0x06054b50, 0);
  eocd.writeUInt16LE(0, 4);
  eocd.writeUInt16LE(0, 6);
  eocd.writeUInt16LE(entries.length, 8);
  eocd.writeUInt16LE(entries.length, 10);
  eocd.writeUInt32LE(centralBuf.length, 12);
  eocd.writeUInt32LE(offset, 16);
  eocd.writeUInt16LE(0, 20);

  return Buffer.concat([...localParts, centralBuf, eocd]);
}

function buildAcademicDocxBuffer(): Buffer {
  const docXml = `<?xml version="1.0" encoding="UTF-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
            xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"
            xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math">
  <w:body>
    <w:p>
      <w:pPr><w:jc w:val="center"/></w:pPr>
      <w:r><w:t xml:space="preserve">www.fiuni.edu.py        ingenieria@fiuni.edu.py</w:t></w:r>
    </w:p>
    <w:p>
      <w:pPr><w:pStyle w:val="Heading1"/><w:jc w:val="center"/><w:spacing w:before="1200" w:after="600" w:line="360"/></w:pPr>
      <w:r><w:t>Analisis Comparativo de Modelos</w:t></w:r>
    </w:p>
    <w:p>
      <w:pPr><w:jc w:val="center"/><w:sectPr><w:type w:val="nextPage"/></w:sectPr></w:pPr>
      <w:r><w:t>Noviembre, 2026</w:t></w:r>
    </w:p>
    <w:p>
      <w:r><w:t>Nombre:</w:t><w:tab/><w:t>Nicolas</w:t></w:r>
    </w:p>
    <w:p/>
    <w:p>
      <w:r><w:rPr><w:b/></w:rPr><w:t>OOXML</w:t></w:r>
      <w:r><w:t> parsed natively in Rust with equation: </w:t></w:r>
      <m:oMath>
        <m:sSub><m:e><m:t>GDP</m:t></m:e><m:sub><m:t>e</m:t></m:sub></m:sSub>
        <m:t>=</m:t>
        <m:f><m:num><m:t>Cd</m:t></m:num><m:den><m:t>Pv</m:t></m:den></m:f>
      </m:oMath>
    </w:p>
    <w:tbl>
      <w:tr>
        <w:tc><w:p><w:r><w:t>Parametro</w:t></w:r></w:p></w:tc>
        <w:tc><w:p><w:r><w:t>Puntaje</w:t></w:r></w:p></w:tc>
      </w:tr>
      <w:tr>
        <w:tc><w:tcPr><w:gridSpan w:val="2"/></w:tcPr><w:p><w:r><w:t>Sumatoria Total</w:t></w:r></w:p></w:tc>
      </w:tr>
    </w:tbl>
    <w:p>
      <w:r><w:br w:type="page"/><w:t>Pagina 3 Conclusiones</w:t></w:r>
    </w:p>
    <w:sectPr>
      <w:headerReference w:type="default" r:id="rIdHdr1"/>
      <w:footerReference w:type="default" r:id="rIdFtr1"/>
    </w:sectPr>
  </w:body>
</w:document>`;

  const docRels = `<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rIdHdr1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header1.xml"/>
  <Relationship Id="rIdFtr1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="footer1.xml"/>
</Relationships>`;

  const headerXml = `<?xml version="1.0" encoding="UTF-8"?>
<w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
       xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"
       xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"
       xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing">
  <w:tbl>
    <w:tblPr><w:tblBorders><w:top w:val="none"/><w:bottom w:val="none"/></w:tblBorders></w:tblPr>
    <w:tr>
      <w:tc><w:p><w:r><w:drawing><wp:extent cx="685800" cy="685800"/><a:blip r:embed="rIdImg1"/></w:drawing></w:r></w:p></w:tc>
      <w:tc><w:p><w:pPr><w:jc w:val="center"/></w:pPr><w:r><w:rPr><w:b/></w:rPr><w:t>UNIVERSIDAD NACIONAL DE ITAPUA</w:t></w:r></w:p></w:tc>
    </w:tr>
  </w:tbl>
</w:hdr>`;

  const headerRels = `<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rIdImg1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/uni_logo.png"/>
</Relationships>`;

  const footerXml = `<?xml version="1.0" encoding="UTF-8"?>
<w:ftr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:p><w:pPr><w:jc w:val="center"/></w:pPr><w:r><w:t>www.fiuni.edu.py — Encarnacion, Paraguay</w:t></w:r></w:p>
</w:ftr>`;

  // Valid 1x1 blue PNG
  const pngBytes = Buffer.from(
    'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==',
    'base64'
  );

  return buildZipBuffer([
    { name: 'word/document.xml', data: Buffer.from(docXml, 'utf8') },
    { name: 'word/_rels/document.xml.rels', data: Buffer.from(docRels, 'utf8') },
    { name: 'word/header1.xml', data: Buffer.from(headerXml, 'utf8') },
    { name: 'word/_rels/header1.xml.rels', data: Buffer.from(headerRels, 'utf8') },
    { name: 'word/footer1.xml', data: Buffer.from(footerXml, 'utf8') },
    { name: 'word/media/uni_logo.png', data: pngBytes },
  ]);
}

function crc32(buf: Buffer): number {
  if (typeof zlib.crc32 === 'function') {
    return zlib.crc32(buf);
  }
  let c = 0xffffffff;
  for (const byte of buf) {
    c ^= byte;
    for (let k = 0; k < 8; k++) {
      c = (c >>> 1) ^ (0xedb88320 & -(c & 1));
    }
  }
  return (c ^ 0xffffffff) >>> 0;
}

async function switchAccount(page: Page, userId: string) {
  await page.getByTestId('user-switcher-trigger').click();
  await page.getByTestId(`switch-user-${userId}`).click();
}

async function selectTextInEditor(page: Page, targetText: string) {
  const selected = await page.evaluate((needle) => {
    const root = document.querySelector('.tiptap-wrapper .ProseMirror');
    if (!root) return false;
    const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
    let node: Node | null;
    while ((node = walker.nextNode())) {
      const text = node.textContent ?? '';
      const idx = text.indexOf(needle);
      if (idx !== -1) {
        const range = document.createRange();
        range.setStart(node, idx);
        range.setEnd(node, idx + needle.length);
        const sel = window.getSelection();
        sel?.removeAllRanges();
        sel?.addRange(range);
        return true;
      }
    }
    return false;
  }, targetText);
  expect(selected).toBe(true);
}

test.describe('Ajaia Docs — Google Docs-Fidelity Full-Stack E2E Suite', () => {
  test('dashboard navigation, rich formatting, repeated Tab handling, fast-exit flush, and reload persistence', async ({
    page,
  }) => {
    await page.goto('/');

    // Google Docs Home Dashboard (NO sidebar): clear Owned vs Shared distinction
    await expect(page.getByTestId('docs-home')).toBeVisible();
    await expect(page.getByTestId('owned-docs-section')).toContainText('Q4 Product Launch Plan');
    await expect(page.getByTestId('shared-docs-section')).toContainText(
      'Rust Backend Architecture Notes'
    );

    // Create blank document -> enters clean full-width Docs editor
    await page.getByTestId('new-doc-btn').click();
    await expect(page.getByTestId('docs-editor-shell')).toBeVisible();
    await expect(page.getByTestId('save-status')).toContainText('Saved');

    const titleInput = page.getByTestId('doc-title-input');
    await expect(titleInput).toHaveValue('Untitled Document');
    await titleInput.fill('E2E Launch Brief');
    await titleInput.press('Enter');

    const editor = page.locator('.tiptap-wrapper .ProseMirror');
    await editor.click();

    await page.getByTestId('toolbar-style-select').selectOption('1');
    await page.keyboard.type('Executive Summary');
    await page.keyboard.press('Enter');

    await page.getByTestId('toolbar-bold').click();
    await page.keyboard.type('Rust');
    await page.getByTestId('toolbar-bold').click();
    await page.keyboard.type(' powers ');

    await page.getByTestId('toolbar-italic').click();
    await page.keyboard.type('fast');
    await page.getByTestId('toolbar-italic').click();
    await page.keyboard.type(' and ');

    await page.getByTestId('toolbar-underline').click();
    await page.keyboard.type('reliable');
    await page.getByTestId('toolbar-underline').click();
    await page.keyboard.type(' docs.');
    await page.keyboard.press('Enter');

    // TAB REGRESSION TEST: press Tab 5 times consecutively — focus MUST stay in editor & insert 5 tabs!
    await page.keyboard.type('ColA');
    for (let i = 0; i < 5; i++) {
      await page.keyboard.press('Tab');
    }
    await page.keyboard.type('ColB');

    const activeInsideEditor = await page.evaluate(() => {
      const pm = document.querySelector('.tiptap-wrapper .ProseMirror');
      return Boolean(pm && (document.activeElement === pm || pm.contains(document.activeElement)));
    });
    expect(activeInsideEditor).toBe(true);
    await expect(editor).toContainText('ColA\t\t\t\t\tColB');

    await page.keyboard.press('Enter');
    await page.getByTestId('toolbar-bullet-list').click();
    await page.keyboard.type('Bullet point one');
    await page.keyboard.press('Enter');
    await page.keyboard.press('Enter');

    await page.getByTestId('toolbar-ordered-list').click();
    await page.keyboard.type('Numbered step one');

    // Fast-exit flush: click Docs Home immediately BEFORE 900ms autosave fires!
    await page.getByTestId('docs-home-btn').click();
    await expect(page.getByTestId('docs-home')).toBeVisible();
    await expect(page.getByTestId('owned-docs-section')).toContainText('E2E Launch Brief');

    // Reopen doc and reload browser -> everything persisted cleanly via URL ?doc=...
    await page.getByTestId('owned-docs-section').locator('.doc-card-title', { hasText: 'E2E Launch Brief' }).click();
    await page.reload();
    await expect(page.getByTestId('doc-title-input')).toHaveValue('E2E Launch Brief');
    await expect(editor.locator('h1')).toContainText('Executive Summary');
    await expect(editor.locator('strong')).toContainText('Rust');
    await expect(editor.locator('em')).toContainText('fast');
    await expect(editor.locator('u')).toContainText('reliable');
    await expect(editor).toContainText('ColA\t\t\t\t\tColB');
    await expect(editor.locator('ul li')).toContainText('Bullet point one');
    await expect(editor.locator('ol li')).toContainText('Numbered step one');
  });

  test('imports real complex .docx (header logo, footer, colspan table, equation) + .md + attachments', async ({
    page,
  }) => {
    const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'ajaia-e2e-'));
    const mdFile = path.join(tmpDir, 'sprint_notes.md');
    const docxFile = path.join(tmpDir, 'tesis_uni.docx');
    const csvFile = path.join(tmpDir, 'benchmark.csv');

    fs.writeFileSync(
      mdFile,
      '# Sprint Notes\n\n- **Ship** full-stack Rust app\n- *Verify* E2E tests\n',
      'utf8'
    );
    fs.writeFileSync(docxFile, buildAcademicDocxBuffer());
    fs.writeFileSync(csvFile, 'metric,ms\np99_save,1.8\n', 'utf8');

    try {
      await page.goto('/');

      // 1. Verify Ctrl+O keyboard shortcut opens Import modal directly from Home
      await page.keyboard.press('Control+o');
      await expect(page.getByTestId('import-modal')).toBeVisible();
      await page.getByRole('button', { name: 'Close modal' }).click();

      // 2. Import Markdown using visible Home header Import button
      await page.getByTestId('home-header-import-btn').click();
      await page.getByTestId('import-file-input').setInputFiles(mdFile);
      await page.getByTestId('import-submit-btn').click();

      await expect(page.getByTestId('doc-title-input')).toHaveValue('sprint notes');
      const editor = page.locator('.tiptap-wrapper .ProseMirror');
      await expect(editor.locator('h1')).toContainText('Sprint Notes');

      // 3. Check improved File dropdown shows featured Upload / Import row with Ctrl+O
      await page.getByTestId('menu-file').click();
      await expect(page.getByTestId('menu-file-import')).toBeVisible();
      await expect(page.getByTestId('menu-file-import')).toContainText('Ctrl+O');
      await page.getByTestId('menu-file').click();

      // 4. Import multi-page complex academic .docx directly via visible Toolbar Import button
      await page.getByTestId('toolbar-import').click();
      await page.getByTestId('import-file-input').setInputFiles(docxFile);
      await page.getByTestId('import-submit-btn').click();

      await expect(page.getByTestId('doc-title-input')).toHaveValue('tesis uni');

      // Verify Page Header rendered with embedded PNG image + university text
      const pageHeader = page.getByTestId('doc-page-header');
      await expect(pageHeader).toBeVisible();
      await expect(pageHeader).toContainText('UNIVERSIDAD NACIONAL DE ITAPUA');
      await expect(pageHeader.locator('img:not(.ProseMirror-separator)')).toHaveCount(1);

      // Verify Page Footer rendered
      const pageFooter = page.getByTestId('doc-page-footer');
      await expect(pageFooter).toBeVisible();
      await expect(pageFooter).toContainText('www.fiuni.edu.py');

      // Verify multi-page breaks, statusbar page count (3 pages), spaces, tabs, spacing, equation & table
      await expect(page.getByTestId('page-count')).toContainText('3 pages');
      await expect(editor.locator('hr')).toHaveCount(2);
      await expect(editor.locator('h1')).toContainText('Analisis Comparativo de Modelos');

      const docxDomCheck = await page.evaluate(() => {
        const pm = document.querySelector('.tiptap-wrapper .ProseMirror')!;
        const html = pm.innerHTML;
        const h1 = pm.querySelector('h1') as HTMLElement | null;
        return {
          hasMultiSpaceNbsp: /\u00a0/.test(pm.textContent ?? ''),
          hasTabSpaces: (pm.textContent ?? '').includes('Nombre:\u00a0\u00a0\u00a0\u00a0Nicolas'),
          hasMarginTop: Boolean(h1 && h1.style.marginTop),
          hasLineHeight: Boolean(h1 && h1.style.lineHeight),
          hasPage3Text: (pm.textContent ?? '').includes('Pagina 3 Conclusiones'),
          hasBlankSpacerP: html.includes('<br></p>') || html.includes('<br class="ProseMirror-trailingBreak"></p>'),
        };
      });
      expect(docxDomCheck.hasMultiSpaceNbsp).toBe(true);
      expect(docxDomCheck.hasTabSpaces).toBe(true);
      expect(docxDomCheck.hasMarginTop).toBe(true);
      expect(docxDomCheck.hasLineHeight).toBe(true);
      expect(docxDomCheck.hasPage3Text).toBe(true);
      expect(docxDomCheck.hasBlankSpacerP).toBe(true);

      await expect(editor.locator('sub')).toContainText('e');
      await expect(editor).toContainText('(Cd) / (Pv)');
      await expect(editor.locator('table td[colspan="2"]')).toContainText('Sumatoria Total');

      // 5. Verify Ctrl+Enter inserts a visual page break & increments page count to 4 pages
      await editor.click();
      await page.keyboard.press('Control+End');
      await page.keyboard.press('Control+Enter');
      await expect(page.getByTestId('page-count')).toContainText('4 pages');
      await expect(editor.locator('hr')).toHaveCount(3);
      await page.getByTestId('save-doc-btn').click();
      await expect(page.getByTestId('save-status')).toContainText('Saved');

      // 6. Attach CSV file & verify persistence across reload
      await page.getByTestId('toggle-attachments-btn').click();
      await page.getByTestId('attachment-file-input').setInputFiles(csvFile);
      await expect(page.getByTestId('attachment-item-benchmark.csv')).toBeVisible();

      await page.reload();
      await expect(page.getByTestId('page-count')).toContainText('4 pages');
      await page.getByTestId('toggle-attachments-btn').click();
      await expect(page.getByTestId('attachment-item-benchmark.csv')).toBeVisible();
    } finally {
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
  });

  test('shares a document with Viewer and Editor roles and enforces permissions in UI', async ({
    page,
  }) => {
    await page.goto('/');
    await switchAccount(page, 'user-alice');

    await page.getByTestId('new-doc-btn').click();
    const titleInput = page.getByTestId('doc-title-input');
    await titleInput.fill('Sharing Permissions Spec');
    await titleInput.press('Enter');

    const editor = page.locator('.tiptap-wrapper .ProseMirror');
    await editor.click();
    await page.keyboard.type('Initial owner draft.');
    await page.getByTestId('save-doc-btn').click();
    await expect(page.getByTestId('save-status')).toContainText('Saved');

    await page.getByTestId('share-doc-btn').click();
    await page.getByTestId('share-email-input').fill('carol@ajaia.dev');
    await page.getByTestId('share-role-select').selectOption('viewer');
    await page.getByTestId('share-submit-btn').click();
    await expect(page.getByTestId('share-row-user-carol')).toBeVisible();

    await page.getByTestId('share-email-input').fill('bob@ajaia.dev');
    await page.getByTestId('share-role-select').selectOption('editor');
    await page.getByTestId('share-submit-btn').click();
    await expect(page.getByTestId('share-row-user-bob')).toBeVisible();
    await page.getByRole('button', { name: 'Close modal' }).click();

    // Switch to Carol (Viewer) -> returns to Home -> doc is in Shared with Me (NOT My Documents)
    await switchAccount(page, 'user-carol');
    const sharedSection = page.getByTestId('shared-docs-section');
    await expect(sharedSection).toContainText('Sharing Permissions Spec');
    await expect(page.getByTestId('owned-docs-section')).not.toContainText(
      'Sharing Permissions Spec'
    );

    await sharedSection.locator('.doc-card-title', { hasText: 'Sharing Permissions Spec' }).click();
    await expect(page.getByTestId('doc-access-badge')).toContainText('Viewer');
    await expect(page.getByTestId('readonly-banner')).toBeVisible();
    await expect(page.getByTestId('doc-title-input')).toBeDisabled();
    await expect(page.getByTestId('toolbar-bold')).toBeDisabled();
    await expect(page.getByTestId('toolbar-comment')).toBeDisabled();

    // Switch to Bob (Editor) -> opens shared doc -> edits and saves
    await switchAccount(page, 'user-bob');
    await sharedSection.locator('.doc-card-title', { hasText: 'Sharing Permissions Spec' }).click();
    await expect(page.getByTestId('doc-access-badge')).toContainText('Editor');
    await expect(page.getByTestId('toolbar-bold')).toBeEnabled();

    await editor.click();
    await page.keyboard.press('End');
    await page.keyboard.type(' Added by Bob.');
    await page.getByTestId('save-doc-btn').click();
    await expect(page.getByTestId('save-status')).toContainText('Saved');

    await switchAccount(page, 'user-alice');
    await page.getByTestId('owned-docs-section').locator('.doc-card-title', { hasText: 'Sharing Permissions Spec' }).click();
    await expect(editor).toContainText('Added by Bob.');
  });

  test('supports Google Docs anchored comments: Commenter role, highlight, replies, Done/Resolve, and Re-open', async ({
    page,
  }) => {
    await page.goto('/');
    await switchAccount(page, 'user-carol');
    await page.getByTestId('doc-item-doc-rust-arch').click();

    await expect(page.getByTestId('doc-access-badge')).toContainText('Commenter');
    await expect(page.getByTestId('commenter-banner')).toBeVisible();
    await expect(page.getByTestId('toolbar-bold')).toBeDisabled();
    await expect(page.getByTestId('toolbar-comment')).toBeEnabled();

    await selectTextInEditor(page, 'ACID embedded persistence');
    await page.getByTestId('toolbar-comment').click();

    await expect(page.getByTestId('comment-draft-quote')).toContainText(
      'ACID embedded persistence'
    );
    await page
      .getByTestId('comment-body-input')
      .fill('Should we add a p99 write benchmark here?');
    await page.getByTestId('comment-submit-btn').click();

    await expect(page.locator('.tiptap-wrapper .comment-anchor')).toContainText(
      'ACID embedded persistence'
    );

    // Switch to Bob (Owner) -> click highlighted text -> reply -> mark Done -> Re-open
    await switchAccount(page, 'user-bob');
    await page.getByTestId('doc-item-doc-rust-arch').click();

    await page.locator('.tiptap-wrapper .comment-anchor').first().click();
    await expect(page.getByTestId('comments-panel')).toBeVisible();

    const card = page.locator('[data-testid^="comment-card-"]').first();
    const cmtId = (await card.getAttribute('data-testid'))!.replace('comment-card-', '');

    await page.getByTestId(`reply-input-${cmtId}`).fill('Great idea — writes are <2ms.');
    await page.getByTestId(`reply-submit-${cmtId}`).click();
    await expect(card).toContainText('Great idea — writes are <2ms.');

    // Resolve (Done) -> inline highlight vanishes & moves to Resolved
    await page.getByTestId(`resolve-comment-${cmtId}`).click();
    await expect(page.locator('.tiptap-wrapper .comment-anchor')).toHaveCount(0);
    await expect(page.getByTestId('comments-filter-resolved')).toContainText('Resolved (1)');

    // Re-open -> inline highlight returns!
    await page.getByTestId('comments-filter-resolved').click();
    await page.getByTestId(`reopen-comment-${cmtId}`).click();
    await page.getByTestId('comments-filter-open').click();
    await expect(page.locator('.tiptap-wrapper .comment-anchor')).toContainText(
      'ACID embedded persistence'
    );
  });

  test('syncs live presence, edits, comments, and live revocation across two browsers + zero header overlap across viewports', async ({
    browser,
  }) => {
    const aliceCtx = await browser.newContext();
    const bobCtx = await browser.newContext();
    const alicePage = await aliceCtx.newPage();
    const bobPage = await bobCtx.newPage();

    try {
      await alicePage.goto('/');
      await switchAccount(alicePage, 'user-alice');
      await alicePage.getByTestId('doc-item-doc-q4-launch').click();

      // Multi-viewport responsive header overlap check (1366px, 960px, 760px, 680px)
      for (const width of [1366, 960, 760, 680]) {
        await alicePage.setViewportSize({ width, height: 800 });
        await alicePage.waitForTimeout(100);
        const layoutOk = await alicePage.evaluate(() => {
          const left = document.querySelector('.gdocs-header-left')!.getBoundingClientRect();
          const right = document.querySelector('.gdocs-header-right')!.getBoundingClientRect();
          const overflow = document.documentElement.scrollWidth > window.innerWidth;
          return left.right <= right.left + 1 && !overflow;
        });
        expect(layoutOk, `Header must not overlap at width ${width}px`).toBe(true);
      }
      await alicePage.setViewportSize({ width: 1280, height: 800 });

      await bobPage.goto('/');
      await switchAccount(bobPage, 'user-bob');
      await bobPage.getByTestId('doc-item-doc-q4-launch').click();

      await expect(
        alicePage.locator('[data-testid="presence-avatars"] .presence-avatar')
      ).toHaveCount(2);
      await expect(
        bobPage.locator('[data-testid="presence-avatars"] .presence-avatar')
      ).toHaveCount(2);

      // Live edit sync
      const aliceEditor = alicePage.locator('.tiptap-wrapper .ProseMirror');
      await aliceEditor.click();
      await alicePage.keyboard.press('Control+End');
      await alicePage.keyboard.press('Enter');
      await alicePage.keyboard.type('Live WebSocket Sync Verified!');
      await alicePage.getByTestId('save-doc-btn').click();
      await expect(bobPage.locator('.tiptap-wrapper .ProseMirror')).toContainText(
        'Live WebSocket Sync Verified!'
      );

      // Live comment sync
      await bobPage.getByTestId('toggle-comments-btn').click();
      await alicePage.getByTestId('toolbar-comment').click();
      await alicePage.getByTestId('comment-body-input').fill('Realtime comment check!');
      await alicePage.getByTestId('comment-submit-btn').click();
      await expect(bobPage.getByTestId('comments-panel')).toContainText(
        'Realtime comment check!'
      );

      // Live revocation kicks Bob back to Home Dashboard cleanly
      await alicePage.getByTestId('share-doc-btn').click();
      await alicePage.getByTestId('revoke-share-user-bob').click();
      await expect(bobPage.getByText('Your access to this document was revoked')).toBeVisible();
      await expect(bobPage.getByTestId('docs-home')).toBeVisible();
    } finally {
      await aliceCtx.close();
      await bobCtx.close();
    }
  });
});
