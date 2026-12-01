# AI-Native Workflow Note

## 1. AI Tools Used
- **Antigravity (AI Coding Assistant)**: Used for GitHub open-source landscape research, architecture planning, scaffolding the Rust (`Axum` + `Tokio` + `redb`) backend and React + TypeScript + Tiptap frontend, building the native Rust `.docx` OOXML parser, writing unit/integration/E2E tests, running real-browser QA audits, and performing CVE dependency scanning and remediation.

## 2. Where AI Materially Sped Up Work
- **Open-Source Landscape Survey**: Rapidly mapped leading collaborative document editors on GitHub (`ueberdosis/tiptap`, `suitenumerique/docs`, `AppFlowy-IO/AppFlowy`, `TypeCellOS/BlockNote`, `y-crdt/y-crdt`) to select Tiptap/ProseMirror and an Axum + WebSocket room architecture instead of reinventing rich-text primitives.
- **Native Rust `.docx` / `.md` / `.txt` Importer**: Accelerated writing the pure-Rust streaming `zip` + `quick-xml` OOXML parser (`backend/src/importer.rs`), handling `word/styles.xml` (`docDefaults` + paragraph styles), `word/numbering.xml`, `header*.xml`/`footer*.xml`, embedded `word/media/*` raster images, `colspan`/`rowspan` tables, Office Math (`<m:oMath>`), and all 4 Word page-break encodings.
- **Three-Layer Automated Test Pyramid**: Rapidly produced 15 Rust unit tests (including in-memory synthetic `.docx` ZIP builders), 6 Rust HTTP/WebSocket integration tests, and 5 real-Chrome Playwright E2E tests covering multi-user collaboration, role enforcement, and multi-viewport layout checks.
- **Dependency Security Remediation**: Automated an OSV.dev / RustSec batch audit over all 207 Cargo crates plus `npm audit` across frontend and E2E packages, then upgraded vulnerable crates and migrated breaking XML/ZIP APIs in minutes.

## 3. What AI-Generated Output Was Changed, Questioned, or Rejected
This project went through several deliberate human-directed corrections where initial AI output was rejected or redesigned:

1. **Rejected Permanent Sidebar & Over-Stylized Aesthetic (v1/v2 → v3 Google Docs Redesign)**:
   - The first AI-generated layout used a permanent left sidebar and custom emerald styling that caused header elements to collide on narrower viewports and did not feel like Google Docs.
   - **Action taken**: Rejected the sidebar entirely and redesigned into an authentic 2-view Google Docs architecture: a clean **Home Dashboard** (*My Documents* vs. *Shared with Me* cards) and a **full-width US Letter (`816px`) editor** with a classic `#edf2fa` pill toolbar, inch ruler, and zero-overlap responsive header verified from `1366px` down to `680px`.
2. **Fixed `Tab` Key UX Defect**:
   - Default browser/Tiptap behavior let `Tab` escape focus out of the editor into browser chrome after a single press.
   - **Action taken**: Built `TabIndentExtension` (`frontend/src/extensions/tabIndent.ts`) to trap `Tab` and `Shift+Tab` inside ProseMirror (inserting/removing tabs in paragraphs, nesting/outdenting lists, and navigating table cells).
3. **Iterated `.docx` Fidelity Against a Real 18-Page Academic Thesis**:
   - The initial AI `.docx` parser only extracted flat text and dropped real-world Word structure. Testing with a real 18-page university thesis `.docx` (`579 KB`, 2 embedded university PNG logos, 8 tables, equations, cover page spacing, and 17 chapter section breaks) exposed three concrete failures:
     - Word's `<w:pPr><w:sectPr>` section breaks and `<w:lastRenderedPageBreak/>` were ignored, collapsing 18 pages into 1.
     - ProseMirror's `DOMParser` collapsed consecutive spaces (`www.fiuni.edu.py        ingenieria@fiuni.edu.py`) and `<w:tab/>` into single spaces, and stripped `margin-top`/`margin-bottom`/`line-height`/`text-indent`.
     - Empty `<w:p/>` spacer paragraphs were dropped.
   - **Action taken**: Extended the Rust parser + `ammonia` CSS whitelist + `DocxLayoutExtension` to preserve `docDefaults`, paragraph spacing, NBSP-encoded multi-spaces/tabs, empty spacer lines, and distinct visual Google Docs US Letter page breaks (with `Ctrl+Enter` manual breaks and live page counter).
4. **Improved File Upload Discoverability**:
   - Initially file import was tucked inside the `File` dropdown and Home gallery card.
   - **Action taken**: Added always-visible **Import** buttons in the Home header, Editor menubar, and formatting toolbar, a highlighted top row in `File` with **`Ctrl+O`** global shortcut, and global **drag-and-drop** upload anywhere in the window.
5. **Questioned & Audited AI-Picked Dependency Versions (Patched Real CVEs)**:
   - Initial AI-selected crate versions (`zip 2.6.1`, `quick-xml 0.37.5`, `chrono 0.4.45`) compiled cleanly, but a deliberate security audit against OSV.dev/RustSec revealed **CRITICAL/HIGH CVEs** (`CVE-2026-115905`, `CVE-2026-115909`, `RUSTSEC-2026-0194`, `RUSTSEC-2026-0195`) and an unmaintained crate warning.
   - **Action taken**: Upgraded to **`zip 9.9.0`**, **`quick-xml 0.42.0`**, and replaced `chrono` with **`jiff 1.0.3`**, achieving **0 vulnerabilities across all 207 Rust crates and all npm packages**.
6. **Honest Architecture Critique (Rust vs. TypeScript)**:
   - Rather than rationalizing Rust blindly, we benchmarked the compiled binary (`5.75 MB`, `~10–15 MB` RAM, `28 ms` to parse/commit a 579 KB 18-page `.docx`) and explicitly documented in `ARCHITECTURE.md` where Rust wins vs. where a TypeScript/Node.js backend (`Fastify/Hono + Hocuspocus/Yjs + mammoth`) would be faster for a 4–6h startup MVP.

## 4. How Correctness, UX Quality, and Reliability Were Verified
- **Automated Test Suite (26 tests passing, 0 compiler warnings)**:
  - **15 Rust unit tests** (`cargo test --lib` — `0.17s`): XSS HTML5 sanitization, Markdown export, export stem sanitization across `/`, `.txt`/`.md`/`.docx` parsing (headers/footers, logos, tables, equations, multi-spaces, tabs, blank lines, `docDefaults`, 4 page-break types), `redb` persistence across reopen, 4-tier RBAC, full comments lifecycle, attachments, revisions, and presence deduplication.
  - **6 Rust HTTP/WebSocket integration tests** (`cargo test --test api_integration` — `0.18s`): auth (`401`/`403`/`409`), full CRUD/sharing/revisions, multipart uploads & attachments, special-character exports, `Commenter` vs. `Viewer` enforcement, live WS presence, and live `access_revoked` disconnection.
  - **5 Playwright real-Chrome E2E tests** (`npx playwright test` — `8.5s` against the `5.75 MB` release binary): Dashboard navigation, formatting, repeated `Tab` focus trapping, fast-exit autosave flush, `Ctrl+O` & toolbar Import UX, multi-page `.docx` import + `Ctrl+Enter` page breaks + reload persistence, sharing roles, Google Docs Comments (inline highlights, replies, Done/Resolve, Re-open), two-browser live WS sync & revocation, and zero header overlap across `1366px`, `960px`, `760px`, and `680px`.
- **Hands-On Visual & Security QA**:
  - Inspected rendered Chrome screenshots across desktop/narrow viewports and verified a real 18-page `.docx` thesis end-to-end (0 console/page errors, `18 pages` rendered cleanly).
  - Verified live HTTP security probes (`401` unauthenticated, `403` Viewer/Commenter write blocks, `<script>`/`onerror`/`svg+xml` XSS stripping, `.exe` rejection) and ran OSV.dev + `npm audit` scans (**0 CVEs**).
