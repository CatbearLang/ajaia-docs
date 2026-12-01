# Architecture & Product Prioritization Note

## 1. Open-Source Landscape Research (GitHub)

Before designing Ajaia Docs, we surveyed the most widely adopted open-source collaborative document projects on GitHub to identify proven patterns and avoid reinventing fragile primitives:

| Repository | Focus | Key Takeaway Applied |
| :--- | :--- | :--- |
| **`ueberdosis/tiptap`** (~39k stars) | Headless ProseMirror rich-text editor framework | Adopted Tiptap on the frontend for reliable selection, rich formatting, undo/redo, and Markdown shortcuts without raw `contentEditable` bugs. |
| **`suitenumerique/docs`** (~16.9k stars) | Web-native collaborative Google Docs alternative | Validated clean paper-sheet editor UX, clear Owned vs. Shared navigation, and role-based sharing (`Owner`, `Editor`, `Viewer`). |
| **`AppFlowy-IO/AppFlowy`** (~78k stars) | High-performance local-first workspace with Rust core | Validated putting document storage, processing, and core business logic in Rust for speed and memory safety. |
| **`TypeCellOS/BlockNote`** (~10.4k stars) | Block editor built atop ProseMirror/Tiptap | Confirmed ProseMirror's HTML/schema pipeline pairs cleanly with structured document persistence. |
| **`y-crdt/y-crdt` (`yrs`)**, **`truespar/scriptor`**, **`openprx/sylvode`** | Rust + Axum + WebSocket collaborative backends | Informed our Axum `AppState` + per-document WebSocket room broadcast architecture and native Rust OOXML (`.docx`) parsing strategy. |

---

## 2. High-Level System Architecture

```
┌──────────────────────────────────────────────────────────┐
│                Browser (React 19 + Tiptap)               │
│  Home Dashboard · Full-Width Multi-Page Editor · WS      │
└───────────────────┬───────────────────────┬──────────────┘
                    │ REST / Multipart      │ WebSocket (/ws)
                    ▼                       ▼
┌──────────────────────────────────────────────────────────┐
│            Single Rust Binary (Axum + Tokio)             │
│  ┌─────────────┐  ┌───────────────┐  ┌────────────────┐  │
│  │ RBAC & Auth │  │ File Importer │  │  RealtimeHub   │  │
│  │ (Owner/Edit │  │ .txt / .md /  │  │ Presence + Doc │  │
│  │ /Commenter/ │  │ .docx + XSS   │  │ & Comment Sync │  │
│  │   Viewer)   │  │ (Pages/Math)  │  │ + Revocation   │  │
│  └──────┬──────┘  └───────┬───────┘  └───────┬────────┘  │
│         │    ammonia HTML5 sanitizer          │           │
│         └─────────────────┼──────────────────┘           │
│                           ▼                              │
│          redb (Pure-Rust ACID B-Tree Embedded DB)        │
│  users · documents · shares · comments · blobs · revs    │
└──────────────────────────────────────────────────────────┘
```

### Candid Tradeoff Analysis: Rust vs. Node.js/TypeScript for This Product
We chose a **pure-Rust backend (`Axum` + `Tokio` + `redb`)** paired with a **React + TypeScript + Tiptap** frontend. Evaluating that choice objectively:

- **Where Rust genuinely wins (verified by local benchmarks on our compiled binary):**
  - **Tiny footprint & zero-dependency deployment:** `5.75 MB` single release binary, `~9.8 MB` idle RSS (`~14.9 MB` after importing multiple 18-page `.docx` files), `~14.5–14.9 ms` HTTP p50 on Windows loopback, and **`~28 ms` median (`19 ms` min)** to unzip, parse XML (`styles.xml`, `numbering.xml`, `header/footer`, images, tables, Office Math, 17 section page breaks), sanitize via `ammonia`, and ACID-commit a real **579 KB / 18-page / 8,742-word `.docx`**.
  - **Memory & concurrency safety:** Zero GC pauses, compile-time data-race freedom across concurrent WebSocket rooms, and a pure-Rust stack (`axum`, `redb`, `ammonia`, `pulldown-cmark`, `zip 9` + `zlib-rs`, `quick-xml 0.42`, `jiff 1`) with **0 CVEs** across all 207 Cargo crates and all npm packages.
- **Where Node.js/TypeScript would actually be a better choice for a real 4–6 hour startup MVP:**
  - **Faster iteration & shared types:** One language across frontend and backend eliminates DTO duplication (`models.rs` ↔ `types.ts`) and Rust's ~35–40s release compile cycle.
  - **Richer off-the-shelf document & CRDT ecosystem:** Libraries like `mammoth` / `docx-preview` / `@hocuspocus/server` + `Yjs` work out of the box in JS/TS, whereas in Rust we had to author a custom ~2,000-line OOXML parser and deal with Windows toolchain (`MinGW/WinLibs`) setup.
  - **Team velocity & hiring:** Most product-engineering teams ramp faster in TypeScript than Rust when the primary bottleneck is UI/editor UX rather than server CPU.
- **Verdict:** For a pure 4–6h product MVP at an early-stage team, **TypeScript end-to-end (Node/Fastify or Hono + Postgres/SQLite + Hocuspocus/Yjs)** is usually the more pragmatic default. Rust becomes clearly superior once you scale to **heavy server-side document conversion/parsing, high-concurrency WebSockets/CRDTs (`yrs`), strict memory ceilings, or self-hosted single-binary enterprise deployments**.

### Why `redb` Instead of External Postgres?
For a 4–6 hour scoped build that reviewers need to run locally and test via a live deployment without configuring external credentials or paid add-ons, an ACID embedded B-tree database (`redb`) gives:
- True atomic transactions across multiple tables (e.g., cascade-deleting a document, its shares, comments, attachments, binary blobs, and revisions in one write transaction).
- Zero external setup and single-file durability (`ajaia-docs.redb`).
- Clean `Store` abstraction (`src/db.rs`) that can be swapped for PostgreSQL (`sqlx`) in production without changing HTTP handlers.

---

## 3. Scope Decisions & Tradeoffs

### What We Prioritized (Depth over Breadth)
1. **Google Docs-Fidelity Editing & Multi-Page UX:** Sidebar-free 2-view layout (Home Dashboard + US Letter 816px editor), rich formatting (`H1`–`H4`, font family/size, alignment, tables, images, superscript/subscript, trapped `Tab`/`Shift+Tab`), editable Page Header/Footer bands, visual multi-page breaks (`Ctrl+Enter` + live page count), server-side HTML5 sanitization, safe autosave flush on navigation, and `Ctrl+S` snapshots.
2. **Product-Relevant File Workflows (max 15 MB):** Intuitive **Import (`Ctrl+O`)** buttons in Home/Editor/File menu + global **drag-and-drop** for `.txt`/`.md`/`.docx` (preserving spaces, tabs, blank lines, Word spacing, headers/footers, embedded logos, tables, equations, and all 4 OOXML page-break types), plus document attachments and `.md`/`.html`/`.txt`/Print-PDF export.
3. **Google Docs-Style Sharing & Anchored Comments:** Full 4-tier RBAC (`Owner`, `Editor`, `Commenter`, `Viewer`), anchored comments rendered via non-destructive ProseMirror decorations (so Commenters never mutate document HTML and resolving removes highlights cleanly without polluting exports), threaded replies, **Done / Resolve** archiving, **Re-open**, and real-time WebSocket comment sync & instant access revocation.
4. **Testability & Supply-Chain Hygiene:** **26 automated tests** (15 Rust unit, 6 Rust HTTP/WS integration, 5 Playwright real-Chrome E2E) and **0 known vulnerabilities** verified against `npm audit` and OSV/RustSec.

### What We Intentionally Deprioritized
- **Character-level CRDT operational merging (`Yjs`/`Yrs`):** Implementing full offline-first CRDT syncing with shared cursors adds significant complexity around file imports and revision restores. Instead, we shipped real-time WebSocket presence, live edit/comment broadcasts, and instant revocation.
- **Full OAuth / Password Authentication:** Replaced with seeded demo accounts + custom account creation + `X-User-Id` request identity so reviewers can test all 4 roles (`Owner`/`Editor`/`Commenter`/`Viewer`) in seconds.
- **Suggestion Mode (track-changes diffing) & `@mention` task assignments:** Anchored threaded comments with Resolve/Re-open cover the primary review workflow cleanly within the timebox.
