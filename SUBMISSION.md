# Submission Checklist — Ajaia Docs

## Included in This Submission
- `source-code/` (`backend/`, `frontend/`, `e2e/`, `Dockerfile`, `render.yaml`) — Full source code (clean, without `target/` or `node_modules/` build caches).
- `README.md` — Local setup, seeded test accounts, supported file types/limits (`.docx`/`.md`/`.txt` up to 15 MB), test commands, and deployment guide.
- `ARCHITECTURE.md` — Product prioritization, GitHub open-source landscape takeaways, real measured benchmarks, and candid Rust vs. TypeScript/Node.js tradeoff analysis.
- `AI_WORKFLOW.md` — AI tools used, concrete AI outputs changed/rejected, CVE remediation, and verification strategy.
- `SUBMISSION.md` — Complete inventory, status summary, and next-step roadmap.
- `live-product-url.txt` — Live deployed product URL & test account reference.
- `walkthrough-video-url.txt` — Walkthrough video URL.
- `screenshots/` — Visual screenshots of the Home Dashboard, imported 18-page `.docx` cover page, multi-page break layout, and File/Import UX.

## Live Deployment & Test Accounts
- **Live Product URL:** See `live-product-url.txt` *(deploy via Render/Fly.io/Railway using the included `Dockerfile` or `render.yaml` and paste the URL before submitting)*
- **Walkthrough Video URL:** See `walkthrough-video-url.txt`
- **Seeded Test Accounts** (accessible via the 1-click Account Switcher in the top-right bar):
  - `alice@ajaia.dev` (Alice Chen — Owner of *Q4 Product Launch Plan*, Editor on *Rust Backend Architecture Notes*)
  - `bob@ajaia.dev` (Bob Rivera — Editor on *Q4 Product Launch Plan*, Owner of *Rust Backend Architecture Notes*)
  - `carol@ajaia.dev` (Carol Kim — Read-only Viewer on *Q4 Product Launch Plan*, **Commenter** on *Rust Backend Architecture Notes*)

## What Is Working End-to-End
- Create, rename, edit, autosave (with safe flush on fast doc/user switching), manually snapshot (`Ctrl+S`), search, and delete documents in a sidebar-free Google Docs 2-view layout (Home Dashboard + full-width US Letter 816px editor with visual multi-page breaks, live page count, inch ruler, and editable Page Header & Footer bands).
- Rich-text formatting: Bold, Italic, Underline, Strikethrough, Headings (`H1`–`H4`), Font Family & Font Size (`8pt`–`36pt`), Text Color, Superscript/Subscript, Alignment (`Left`/`Center`/`Right`/`Justify`), Bulleted & Numbered Lists, full `Tab`/`Shift+Tab` editor trapping, Tables (`+Row`/`+Col`, merged cells), Blockquotes, Links, Page Breaks (`Ctrl+Enter`), and Undo/Redo.
- File Upload (both workflows):
  1. Import `.txt`, `.md`/`.markdown`, or `.docx` (max **15 MB**) via **Import (`Ctrl+O`)** buttons in Home/Editor/File menu or global **drag-and-drop** into a new editable document or existing draft — preserving multi-page breaks, paragraph spacing (`margin-top`/`margin-bottom`/`line-height`/`text-indent`), blank lines, consecutive spaces & tabs, headers/footers, embedded PNG/JPEG logos, borderless & grid tables (`colspan`/`rowspan`), and Office Math (`<m:oMath>`).
  2. Attach reference files (`.txt`, `.md`, `.docx`, `.pdf`, `.png`, `.jpg`, `.webp`, `.csv`, `.json`, max **15 MB**) to a document with safe download & deletion.
- Sharing & Permissions: 4-tier `Owner` / `Editor` / `Commenter` / `Viewer` RBAC enforced on backend & UI, with clear Home Dashboard distinction between **My Documents** and **Shared with Me**, plus live WebSocket revocation.
- Google Docs-Style Comments: Anchored inline amber highlights on selected text (`Ctrl+Alt+M`), threaded replies, **✓ Mark as Done / Resolved** archiving (removes highlight without deleting history), **Resolved** tab with **Re-open** (and auto-reopen on reply), and real-time WebSocket sync across open tabs.
- Durable ACID persistence in `redb` surviving browser refreshes and server restarts.
- Export & Version History: `.md`, `.html`, `.txt` export, Print/Save PDF stylesheet (honoring real print page breaks), and Version History snapshots with 1-click restore.
- Security & Dependency Hygiene: **0 known vulnerabilities / 0 advisories** across all **207 Cargo crates** (scanned against OSV.dev / RustSec after patching `zip 9.9.0`, `quick-xml 0.42.0`, and `jiff 1.0.3`) and **0 vulnerabilities** in `frontend/` and `e2e/` (`npm audit`).
- Automated Tests: **26 automated tests passing** across 3 layers (0 compiler warnings):
  - **15 Rust unit tests** (`cargo test --lib` — `0.17s`): XSS HTML5 sanitization, stats, HTML-to-Markdown export, export stem sanitization, `.txt`/`.md`/`.docx` parsing (including multi-space/tab/blank-line/spacing & 4-mechanism page-break preservation), disk durability across reopen, 4-tier RBAC, full comments lifecycle, attachments, revisions, and multi-tab presence deduplication.
  - **6 Rust HTTP/WebSocket integration tests** (`cargo test --test api_integration` — `0.18s`): REST auth (`401`/`403`/`409`), full CRUD/sharing/revision flow, multipart `.docx`/`.md` uploads & attachments, exports with `/`, `Commenter` vs `Viewer` comment permissions, live WS presence, and live `access_revoked` disconnection.
  - **5 Playwright real-browser E2E tests** (`npx playwright test` — `8.5s` against the `5.75 MB` compiled release Rust binary): Home Dashboard/formatting/5× `Tab` focus-trap/fast-exit flush/reload persistence, `Ctrl+O` & toolbar Import UX + multi-page academic `.docx` (headers/logos, footers, colspan tables, equations, spaces/tabs/spacing, 3 pages + `Ctrl+Enter` 4th page) + attachments, Owner/Editor/Viewer enforcement, full Google Docs Comments (`Commenter` role, inline highlights, replies, Done/Resolve, Re-open), and two-browser live WebSocket sync, revocation & multi-viewport (`1366px`–`680px`) zero-overlap header check.

## What Was Intentionally Left Out / Incomplete
- **Character-level simultaneous CRDT cursor merging (`Yjs`/`Yrs`)**: Live sync broadcasts full sanitized snapshots on save rather than character-by-character CRDT deltas.
- **Production Auth / SSO**: Uses seeded demo accounts + custom account creation with `X-User-Id` header for frictionless reviewer testing instead of password hashing / OAuth2 sessions.
- **Suggesting Mode (track-changes diffs) & `@mention` notifications**: Anchored threaded comments with Resolve/Re-open cover the primary review workflow cleanly within the timebox.

## What I Would Build Next (With Another 2–4 Hours)
1. **True Character-Level CRDT Sync (`y-crdt/yrs` + `@tiptap/extension-collaboration`)**: Replace save-based WebSocket broadcasts with binary Yrs CRDT updates persisted as snapshots plus colored live collaborator cursors.
2. **Session-Cookie Authentication & Shareable Invite Links**: Add Argon2 password auth with HTTP-only session cookies and link-based sharing (`Anyone with the link can view/comment/edit`).
3. **Suggesting Mode & `@mention` Assignment**: Add track-changes suggestions (accept/reject) and email/in-app `@mention` notifications on comment threads.
