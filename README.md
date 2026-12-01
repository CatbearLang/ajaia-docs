# Ajaia Docs — Lightweight Collaborative Document Editor

A fast, full-stack collaborative document editor inspired by Google Docs, engineered with an optimized **Rust backend (`Axum` + `Tokio` + `redb`)** and a **React + TypeScript + Tiptap (ProseMirror)** frontend.

---

## Core Capabilities

1. **Google Docs-Style Workspace & Rich-Text Editing**
   - Clean 2-view Google Docs layout (**Home Dashboard** with *My Documents* / *Shared with Me* cards + **full-width US Letter 816px editor** without a permanent sidebar, classic pill toolbar, inch ruler, and editable Page Header & Footer bands).
   - Create, rename, edit, save (autosave with safe flush on navigation + explicit `Ctrl+S` snapshots), search, and delete documents.
   - Rich-text formatting powered by **Tiptap / ProseMirror**: **Bold**, *Italic*, <u>Underline</u>, ~~Strikethrough~~, Headings (`H1`–`H4`), Font Family & Font Size (`8pt`–`36pt`), Text Color, Superscript/Subscript, Text Alignment (`Left`/`Center`/`Right`/`Justify`), Bulleted & Numbered lists, Indentation & full `Tab`/`Shift+Tab` editor trapping, Tables (with `+Row`/`+Col` and merged `colspan`/`rowspan`), Images, Blockquotes, Links, Page Dividers, and Undo/Redo.

2. **High-Fidelity File Upload & Document Processing (100% Pure Rust)**
   - **Intuitive Import Everywhere**: Upload via the top **Import (`Ctrl+O`)** button on Home, the Editor toolbar & menubar **Import** buttons, **File → Upload / Import document...**, or **drag-and-drop** any file directly onto the window (create a new document OR insert into the currently open draft).
   - Supported formats: **`.docx`**, **`.md` / `.markdown`**, and **`.txt`** (max **15 MB**).
   - Native pure-Rust `.docx` OOXML engine (`zip` + `quick-xml` + `base64`) preserving **multi-page breaks** (`<w:sectPr>`, `<w:br w:type="page"/>`, `<w:pageBreakBefore/>`, `<w:lastRenderedPageBreak/>`) rendered as distinct visual US Letter pages with live page count & `Ctrl+Enter` manual page breaks, **paragraph spacing** (`before`/`after` margins, `line-height`, `docDefaults` first-line indents), **blank spacer lines**, **multi-space runs & tabs**, **page headers & footers**, **embedded images** (`word/media/*`), **tables** (grid & borderless, `colspan`/`rowspan`, shading), **alignment**, **font sizes/families/colors**, **superscript/subscript**, **Office Math equations (`<m:oMath>`)**, **hyperlinks**, and **lists**.
   - **Document Attachments**:
     - Attach reference files to any editable document and download/delete them safely (`X-Content-Type-Options: nosniff` + `Content-Disposition: attachment`).
     - Supported attachment formats: `.txt`, `.md`, `.docx`, `.pdf`, `.png`, `.jpg`, `.jpeg`, `.webp`, `.csv`, `.json` (max **15 MB**).
   - **Export**: Export any document to `.md` (Markdown), `.html`, `.txt`, or **Print / Save as PDF** (`@media print` stylesheet).

3. **Sharing, Roles & Google Docs-Style Comments**
   - Clear visual separation on the Home Dashboard between **My Documents** (Owned) and **Shared with Me** (with Owner name, open comment count, and `Editor`/`Commenter`/`Viewer` badges).
   - Role-based permissions enforced both on the Rust backend and in the UI:
     - **Owner**: Edit, rename, delete, share/revoke, comment/reply/resolve/reopen, manage attachments, restore revisions.
     - **Editor**: Edit, rename, save snapshots, comment/reply/resolve/reopen, manage attachments, restore revisions (cannot delete doc or manage shares).
     - **Commenter**: Read-only document body; **can** select text to add anchored comments (`Ctrl+Alt+M`), reply to threads, mark comments as **Done / Resolved**, and **Re-open** resolved threads.
     - **Viewer**: Read-only document and read-only comment history (`403 Forbidden` on backend writes).
   - **Anchored Comments Workflow**:
     - Select text and click **Comment** (or `Ctrl+Alt+M`) to create an inline amber-highlighted thread via ProseMirror decorations (zero HTML mutation, works cleanly for Commenters).
     - Clicking highlighted text opens and focuses its thread; marking a thread **Done (✓)** removes the active highlight and archives it under **Resolved**; clicking **Re-open** (or replying to a resolved thread) restores it to **Open** and re-highlights the text.

4. **ACID Persistence & Real-Time Collaboration**
   - Single-file embedded pure-Rust **`redb`** ACID transactional database (`data/ajaia-docs.redb`) storing users, documents, shares, comments, revisions, and attachment blobs atomically across refreshes and server restarts.
   - Built-in **WebSocket rooms** (`/api/documents/{id}/ws`) for live active-user presence avatars, real-time edit & comment sync, live role updates, and instant session disconnection upon access revocation.
   - Built-in **Version History** snapshots with one-click restore and Google Docs font family/size selectors.

---

## Seeded Test Accounts

Use the **Account Switcher** in the top-right corner of the UI to test ownership, sharing, and comments immediately (or create new custom accounts in the same menu):

| Name | Email | Pre-seeded Access |
| :--- | :--- | :--- |
| **Alice Chen** | `alice@ajaia.dev` | Owns *Q4 Product Launch Plan*; Editor on *Rust Backend Architecture Notes* |
| **Bob Rivera** | `bob@ajaia.dev` | Owns *Rust Backend Architecture Notes*; Editor on *Q4 Product Launch Plan* |
| **Carol Kim** | `carol@ajaia.dev` | Viewer on *Q4 Product Launch Plan*; **Commenter** on *Rust Backend Architecture Notes* |

---

## Local Setup & Run Instructions

### Prerequisites
- **Rust** (stable toolchain, 1.85+) & Cargo
- **Node.js** 20+ & npm

### 1. Build the Frontend
```bash
cd frontend
npm install
npm run build
```

### 2. Run the Optimized Rust Server (Serves Both API & Frontend)
```bash
cd backend
cargo run --release
```
Open **http://127.0.0.1:3001** in your browser.

### Development Mode (Hot Reload)
In terminal 1 (Rust API on `:3001`):
```bash
cd backend
cargo run
```
In terminal 2 (Vite dev server on `:5173` proxying `/api` + WebSockets to `:3001`):
```bash
cd frontend
npm run dev
```

### Environment Variables
| Variable | Default | Description |
| :--- | :--- | :--- |
| `PORT` | `3001` | HTTP/WebSocket bind port |
| `DATA_DIR` | `./data` | Directory where `ajaia-docs.redb` is stored |
| `STATIC_DIR` | `../frontend/dist` | Path to built frontend static assets |
| `RUST_LOG` | `ajaia_docs_server=info,tower_http=info` | Structured log level |

---

## Running Automated Tests

### Rust Unit & API/WebSocket Integration Tests
```bash
cd backend
cargo test
```
Covers:
- Unit tests (`src/sanitize.rs`, `src/importer.rs`, `src/db.rs`, `src/realtime.rs`): XSS HTML5 sanitization, word/reading stats, HTML-to-Markdown conversion, `.txt`/`.md`/`.docx` parsing & validation, disk durability across DB reopen, RBAC permissions, attachments, revisions, cascade delete, and multi-tab presence deduplication.
- Integration tests (`tests/api_integration.rs`): full REST API CRUD, auth enforcement (`401`/`403`/`409`), multipart `.docx`/`.md` uploads & attachments, exports, revision restore, and live multi-client WebSocket presence tests.

### Playwright Browser End-to-End (E2E) Tests
Ensure the frontend is built (`cd frontend && npm run build`) and backend is compiled (`cd backend && cargo build`), then run:
```bash
cd e2e
npm install
npm test
```
The Playwright harness automatically launches the Rust server against a clean temporary database and runs real Chrome browser tests covering document creation/formatting/reload persistence, `.md` & `.docx` imports + attachments, Owner/Editor/Viewer sharing workflows, and real-time two-browser WebSocket collaboration.

---

## Deployment

The repository includes a multi-stage **`Dockerfile`** and **`render.yaml`** blueprint so it deploys cleanly as a single self-contained container (zero external database services required) on **Render**, **Fly.io**, or **Railway**:

```bash
docker build -t ajaia-docs .
docker run -p 3001:3001 -v ajaia_data:/app/data ajaia-docs
```
