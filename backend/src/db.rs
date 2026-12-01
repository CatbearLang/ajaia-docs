use std::{collections::HashMap, path::Path};

use jiff::Timestamp;

fn now_rfc3339() -> String {
    Timestamp::now().to_string()
}
use redb::{Database as RedbDatabase, ReadableTable, TableDefinition};
use uuid::Uuid;

use crate::{
    error::{AppError, AppResult},
    models::{
        AccessLevel, AttachmentRecord, CommentReply, CommentThread, DocumentDetail,
        DocumentListResponse, DocumentRecord, DocumentSummary, RevisionRecord, ShareRecord,
        ShareRole, ShareView, User,
    },
    sanitize::{
        compute_stats, html_to_plain_text, make_excerpt, sanitize_html, sanitize_optional_html,
    },
};

const USERS_TABLE: TableDefinition<&str, &str> = TableDefinition::new("users");
const DOCUMENTS_TABLE: TableDefinition<&str, &str> = TableDefinition::new("documents");
const SHARES_TABLE: TableDefinition<&str, &str> = TableDefinition::new("shares");
const ATTACHMENTS_TABLE: TableDefinition<&str, &str> = TableDefinition::new("attachments");
const ATTACHMENT_BLOBS_TABLE: TableDefinition<&str, &[u8]> =
    TableDefinition::new("attachment_blobs");
const REVISIONS_TABLE: TableDefinition<&str, &str> = TableDefinition::new("revisions");
const COMMENTS_TABLE: TableDefinition<&str, &str> = TableDefinition::new("comments");

const AVATAR_COLORS: &[&str] = &[
    "#0f766e", "#b45309", "#1d4ed8", "#be123c", "#6d28d9", "#047857", "#c2410c", "#0369a1",
];

/// Thread-safe, ACID-transactional embedded persistence layer backed by pure-Rust `redb`.
pub struct Store {
    db: RedbDatabase,
}

impl Store {
    pub fn open(path: &Path) -> AppResult<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| AppError::Internal(format!("Failed to create data dir: {e}")))?;
        }

        let db = RedbDatabase::create(path)
            .map_err(|e| AppError::Internal(format!("Failed to open redb database: {e}")))?;

        let store = Self { db };
        store.init_tables()?;
        store.seed_if_empty()?;
        Ok(store)
    }

    fn init_tables(&self) -> AppResult<()> {
        let write_txn = self.begin_write()?;
        {
            let _ = write_txn.open_table(USERS_TABLE).map_err(db_err)?;
            let _ = write_txn.open_table(DOCUMENTS_TABLE).map_err(db_err)?;
            let _ = write_txn.open_table(SHARES_TABLE).map_err(db_err)?;
            let _ = write_txn.open_table(ATTACHMENTS_TABLE).map_err(db_err)?;
            let _ = write_txn.open_table(ATTACHMENT_BLOBS_TABLE).map_err(db_err)?;
            let _ = write_txn.open_table(REVISIONS_TABLE).map_err(db_err)?;
            let _ = write_txn.open_table(COMMENTS_TABLE).map_err(db_err)?;
        }
        write_txn.commit().map_err(db_err)?;
        Ok(())
    }

    fn begin_read(&self) -> AppResult<redb::ReadTransaction> {
        self.db.begin_read().map_err(db_err)
    }

    fn begin_write(&self) -> AppResult<redb::WriteTransaction> {
        self.db.begin_write().map_err(db_err)
    }

    fn seed_if_empty(&self) -> AppResult<()> {
        if !self.list_users()?.is_empty() {
            return Ok(());
        }

        let now = now_rfc3339();
        let alice = User {
            id: "user-alice".into(),
            name: "Alice Chen".into(),
            email: "alice@ajaia.dev".into(),
            avatar_color: "#0f766e".into(),
            created_at: now.clone(),
        };
        let bob = User {
            id: "user-bob".into(),
            name: "Bob Rivera".into(),
            email: "bob@ajaia.dev".into(),
            avatar_color: "#1d4ed8".into(),
            created_at: now.clone(),
        };
        let carol = User {
            id: "user-carol".into(),
            name: "Carol Kim".into(),
            email: "carol@ajaia.dev".into(),
            avatar_color: "#c2410c".into(),
            created_at: now.clone(),
        };

        let doc1_html = sanitize_html(
            r#"<h1>Q4 Product Launch Plan</h1>
<p>Welcome to <strong>Ajaia Docs</strong> — an editorial collaborative document workspace powered by a pure-Rust engine.</p>
<h2>Core Milestones</h2>
<ul>
  <li><strong>Editor Experience:</strong> Rich formatting with <em>bold</em>, <em>italic</em>, <u>underline</u>, headings, and lists.</li>
  <li><strong>File Workflows:</strong> Import <code>.txt</code>, <code>.md</code>, or <code>.docx</code> directly into editable drafts, or attach reference files.</li>
  <li><strong>Team Sharing:</strong> Share documents with <strong>Editor</strong>, <strong>Commenter</strong>, or <strong>Viewer</strong> access and collaborate live.</li>
</ul>
<h2>Launch Checklist</h2>
<ol>
  <li>Finalize architecture decisions and run automated test suite.</li>
  <li>Verify sharing permissions and anchored comment threads across roles.</li>
  <li>Ship live production build for team review.</li>
</ol>
<blockquote><p>Tip: Select any phrase in this document and click Comment (or press Ctrl+Alt+M) to start an anchored discussion thread.</p></blockquote>"#,
        );

        let doc1 = DocumentRecord {
            id: "doc-q4-launch".into(),
            title: "Q4 Product Launch Plan".into(),
            header_html: String::new(),
            content_html: doc1_html.clone(),
            footer_html: String::new(),
            owner_id: alice.id.clone(),
            version: 1,
            created_at: now.clone(),
            updated_at: now.clone(),
            updated_by: alice.id.clone(),
        };

        let doc2_html = sanitize_html(
            r#"<h1>Rust Backend Architecture Notes</h1>
<p>This document outlines why the backend is implemented in <strong>Rust (Axum + Tokio + redb)</strong>:</p>
<ul>
  <li><strong>Zero-overhead concurrency:</strong> Tokio async runtime with WebSocket broadcast rooms for real-time presence, comments, and live sync.</li>
  <li><strong>ACID embedded persistence:</strong> Pure-Rust <code>redb</code> B-tree database stores documents, shares, comments, revisions, and attachments transactionally in a single file.</li>
  <li><strong>Safe document processing:</strong> Native <code>.docx</code> / <code>.md</code> / <code>.txt</code> parsing paired with Servo's <code>ammonia</code> HTML5 sanitizer.</li>
</ul>
<h2>Next Steps</h2>
<p>Carol has Commenter access here so you can test adding anchored feedback without edit access.</p>"#,
        );

        let doc2 = DocumentRecord {
            id: "doc-rust-arch".into(),
            title: "Rust Backend Architecture Notes".into(),
            header_html: String::new(),
            content_html: doc2_html.clone(),
            footer_html: String::new(),
            owner_id: bob.id.clone(),
            version: 1,
            created_at: now.clone(),
            updated_at: now.clone(),
            updated_by: bob.id.clone(),
        };

        let shares = vec![
            ShareRecord {
                doc_id: doc1.id.clone(),
                user_id: bob.id.clone(),
                role: ShareRole::Editor,
                shared_by: alice.id.clone(),
                shared_at: now.clone(),
            },
            ShareRecord {
                doc_id: doc1.id.clone(),
                user_id: carol.id.clone(),
                role: ShareRole::Viewer,
                shared_by: alice.id.clone(),
                shared_at: now.clone(),
            },
            ShareRecord {
                doc_id: doc2.id.clone(),
                user_id: alice.id.clone(),
                role: ShareRole::Editor,
                shared_by: bob.id.clone(),
                shared_at: now.clone(),
            },
            ShareRecord {
                doc_id: doc2.id.clone(),
                user_id: carol.id.clone(),
                role: ShareRole::Commenter,
                shared_by: bob.id.clone(),
                shared_at: now.clone(),
            },
        ];

        let rev1 = RevisionRecord {
            doc_id: doc1.id.clone(),
            version: 1,
            title: doc1.title.clone(),
            header_html: String::new(),
            content_html: doc1_html,
            footer_html: String::new(),
            saved_by: alice.id.clone(),
            saved_by_name: alice.name.clone(),
            created_at: now.clone(),
        };
        let rev2 = RevisionRecord {
            doc_id: doc2.id.clone(),
            version: 1,
            title: doc2.title.clone(),
            header_html: String::new(),
            content_html: doc2_html,
            footer_html: String::new(),
            saved_by: bob.id.clone(),
            saved_by_name: bob.name.clone(),
            created_at: now.clone(),
        };

        let cmt_open = CommentThread {
            id: "cmt-seed-open".into(),
            doc_id: doc1.id.clone(),
            quote: "Editor Experience".into(),
            author_id: bob.id.clone(),
            author_name: bob.name.clone(),
            author_color: bob.avatar_color.clone(),
            body: "Should we also mention keyboard shortcuts like Ctrl+S and Ctrl+Alt+M here?"
                .into(),
            created_at: now.clone(),
            updated_at: None,
            resolved: false,
            resolved_by: None,
            resolved_by_name: None,
            resolved_at: None,
            replies: vec![CommentReply {
                id: "rep-seed-1".into(),
                author_id: alice.id.clone(),
                author_name: alice.name.clone(),
                author_color: alice.avatar_color.clone(),
                body: "Good call — added a tip callout at the bottom of the doc!".into(),
                created_at: now.clone(),
                updated_at: None,
            }],
        };

        let cmt_resolved = CommentThread {
            id: "cmt-seed-resolved".into(),
            doc_id: doc1.id.clone(),
            quote: "Launch Checklist".into(),
            author_id: alice.id.clone(),
            author_name: alice.name.clone(),
            author_color: alice.avatar_color.clone(),
            body: "Double-checked that the automated test suite runs before deploy.".into(),
            created_at: now.clone(),
            updated_at: None,
            resolved: true,
            resolved_by: Some(alice.id.clone()),
            resolved_by_name: Some(alice.name.clone()),
            resolved_at: Some(now),
            replies: Vec::new(),
        };

        let write_txn = self.begin_write()?;
        {
            let mut users_t = write_txn.open_table(USERS_TABLE).map_err(db_err)?;
            for u in [&alice, &bob, &carol] {
                let json = to_json(u)?;
                users_t.insert(u.id.as_str(), json.as_str()).map_err(db_err)?;
            }

            let mut docs_t = write_txn.open_table(DOCUMENTS_TABLE).map_err(db_err)?;
            for d in [&doc1, &doc2] {
                let json = to_json(d)?;
                docs_t.insert(d.id.as_str(), json.as_str()).map_err(db_err)?;
            }

            let mut shares_t = write_txn.open_table(SHARES_TABLE).map_err(db_err)?;
            for s in &shares {
                let key = share_key(&s.doc_id, &s.user_id);
                let json = to_json(s)?;
                shares_t.insert(key.as_str(), json.as_str()).map_err(db_err)?;
            }

            let mut revs_t = write_txn.open_table(REVISIONS_TABLE).map_err(db_err)?;
            for r in [&rev1, &rev2] {
                let key = revision_key(&r.doc_id, r.version);
                let json = to_json(r)?;
                revs_t.insert(key.as_str(), json.as_str()).map_err(db_err)?;
            }

            let mut comments_t = write_txn.open_table(COMMENTS_TABLE).map_err(db_err)?;
            for c in [&cmt_open, &cmt_resolved] {
                let key = comment_key(&c.doc_id, &c.id);
                let json = to_json(c)?;
                comments_t
                    .insert(key.as_str(), json.as_str())
                    .map_err(db_err)?;
            }
        }
        write_txn.commit().map_err(db_err)?;
        Ok(())
    }

    // ───────────────────────────── Users ─────────────────────────────

    pub fn list_users(&self) -> AppResult<Vec<User>> {
        let read_txn = self.begin_read()?;
        let table = read_txn.open_table(USERS_TABLE).map_err(db_err)?;
        let mut users = Vec::new();
        for item in table.iter().map_err(db_err)? {
            let (_, val) = item.map_err(db_err)?;
            users.push(from_json::<User>(val.value())?);
        }
        users.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(users)
    }

    pub fn get_user(&self, user_id: &str) -> AppResult<Option<User>> {
        let read_txn = self.begin_read()?;
        let table = read_txn.open_table(USERS_TABLE).map_err(db_err)?;
        match table.get(user_id).map_err(db_err)? {
            Some(v) => Ok(Some(from_json(v.value())?)),
            None => Ok(None),
        }
    }

    pub fn find_user_by_email(&self, email: &str) -> AppResult<Option<User>> {
        let needle = email.trim().to_ascii_lowercase();
        let users = self.list_users()?;
        Ok(users
            .into_iter()
            .find(|u| u.email.to_ascii_lowercase() == needle))
    }

    pub fn create_user(&self, name: &str, email: &str) -> AppResult<User> {
        let clean_name = name.trim();
        let clean_email = email.trim().to_ascii_lowercase();
        if clean_name.is_empty() || clean_name.len() > 80 {
            return Err(AppError::BadRequest(
                "Name must be between 1 and 80 characters.".into(),
            ));
        }
        if !clean_email.contains('@') || !clean_email.contains('.') || clean_email.len() > 120 {
            return Err(AppError::BadRequest(
                "Please provide a valid email address.".into(),
            ));
        }

        if let Some(existing) = self.find_user_by_email(&clean_email)? {
            return Err(AppError::Conflict(format!(
                "An account with email '{}' already exists.",
                existing.email
            )));
        }

        let existing_count = self.list_users()?.len();
        let color = AVATAR_COLORS[existing_count % AVATAR_COLORS.len()].to_string();
        let user = User {
            id: format!("user-{}", Uuid::new_v4().simple()),
            name: clean_name.to_string(),
            email: clean_email,
            avatar_color: color,
            created_at: now_rfc3339(),
        };

        let write_txn = self.begin_write()?;
        {
            let mut table = write_txn.open_table(USERS_TABLE).map_err(db_err)?;
            let json = to_json(&user)?;
            table.insert(user.id.as_str(), json.as_str()).map_err(db_err)?;
        }
        write_txn.commit().map_err(db_err)?;
        Ok(user)
    }

    // ─────────────────────────── Documents ───────────────────────────

    pub fn get_access_level(
        &self,
        doc: &DocumentRecord,
        user_id: &str,
    ) -> AppResult<Option<AccessLevel>> {
        if doc.owner_id == user_id {
            return Ok(Some(AccessLevel::Owner));
        }
        let read_txn = self.begin_read()?;
        let table = read_txn.open_table(SHARES_TABLE).map_err(db_err)?;
        let key = share_key(&doc.id, user_id);
        match table.get(key.as_str()).map_err(db_err)? {
            Some(v) => {
                let share: ShareRecord = from_json(v.value())?;
                Ok(Some(match share.role {
                    ShareRole::Editor => AccessLevel::Editor,
                    ShareRole::Commenter => AccessLevel::Commenter,
                    ShareRole::Viewer => AccessLevel::Viewer,
                }))
            }
            None => Ok(None),
        }
    }

    pub fn get_document_record(&self, doc_id: &str) -> AppResult<DocumentRecord> {
        let read_txn = self.begin_read()?;
        let table = read_txn.open_table(DOCUMENTS_TABLE).map_err(db_err)?;
        match table.get(doc_id).map_err(db_err)? {
            Some(v) => from_json(v.value()),
            None => Err(AppError::NotFound(format!("Document '{}' not found.", doc_id))),
        }
    }

    pub fn list_documents_for_user(
        &self,
        user_id: &str,
        search_query: Option<&str>,
    ) -> AppResult<DocumentListResponse> {
        let users_map: HashMap<String, User> = self
            .list_users()?
            .into_iter()
            .map(|u| (u.id.clone(), u))
            .collect();

        let read_txn = self.begin_read()?;
        let docs_t = read_txn.open_table(DOCUMENTS_TABLE).map_err(db_err)?;
        let shares_t = read_txn.open_table(SHARES_TABLE).map_err(db_err)?;
        let atts_t = read_txn.open_table(ATTACHMENTS_TABLE).map_err(db_err)?;
        let comments_t = read_txn.open_table(COMMENTS_TABLE).map_err(db_err)?;

        let mut shares_by_doc: HashMap<String, Vec<ShareRecord>> = HashMap::new();
        for entry in shares_t.iter().map_err(db_err)? {
            let (_, v) = entry.map_err(db_err)?;
            let share: ShareRecord = from_json(v.value())?;
            shares_by_doc
                .entry(share.doc_id.clone())
                .or_default()
                .push(share);
        }

        let mut att_counts: HashMap<String, usize> = HashMap::new();
        for entry in atts_t.iter().map_err(db_err)? {
            let (_, v) = entry.map_err(db_err)?;
            let att: AttachmentRecord = from_json(v.value())?;
            *att_counts.entry(att.doc_id).or_default() += 1;
        }

        let mut open_comment_counts: HashMap<String, usize> = HashMap::new();
        for entry in comments_t.iter().map_err(db_err)? {
            let (_, v) = entry.map_err(db_err)?;
            let cmt: CommentThread = from_json(v.value())?;
            if !cmt.resolved {
                *open_comment_counts.entry(cmt.doc_id).or_default() += 1;
            }
        }

        let needle = search_query
            .map(|q| q.trim().to_ascii_lowercase())
            .filter(|q| !q.is_empty());

        let mut owned = Vec::new();
        let mut shared = Vec::new();

        for entry in docs_t.iter().map_err(db_err)? {
            let (_, v) = entry.map_err(db_err)?;
            let doc: DocumentRecord = from_json(v.value())?;

            let doc_shares = shares_by_doc.get(&doc.id);
            let access = if doc.owner_id == user_id {
                Some(AccessLevel::Owner)
            } else {
                doc_shares
                    .and_then(|list| list.iter().find(|s| s.user_id == user_id))
                    .map(|s| match s.role {
                        ShareRole::Editor => AccessLevel::Editor,
                        ShareRole::Commenter => AccessLevel::Commenter,
                        ShareRole::Viewer => AccessLevel::Viewer,
                    })
            };

            let Some(access_level) = access else {
                continue;
            };

            if let Some(ref q) = needle {
                let haystack_title = doc.title.to_ascii_lowercase();
                let haystack_body = html_to_plain_text(&doc.content_html).to_ascii_lowercase();
                if !haystack_title.contains(q) && !haystack_body.contains(q) {
                    continue;
                }
            }

            let owner = users_map
                .get(&doc.owner_id)
                .cloned()
                .unwrap_or_else(|| fallback_user(&doc.owner_id));
            let updated_by_name = users_map
                .get(&doc.updated_by)
                .map(|u| u.name.clone())
                .unwrap_or_else(|| "Unknown".into());

            let summary = DocumentSummary {
                id: doc.id.clone(),
                title: doc.title.clone(),
                excerpt: make_excerpt(&doc.content_html, 140),
                owner,
                access_level,
                shared_count: doc_shares.map(|s| s.len()).unwrap_or(0),
                attachments_count: *att_counts.get(&doc.id).unwrap_or(&0),
                open_comments_count: *open_comment_counts.get(&doc.id).unwrap_or(&0),
                version: doc.version,
                created_at: doc.created_at,
                updated_at: doc.updated_at,
                updated_by_name,
                stats: compute_stats(&doc.content_html),
            };

            if access_level.is_owner() {
                owned.push(summary);
            } else {
                shared.push(summary);
            }
        }

        owned.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        shared.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));

        Ok(DocumentListResponse { owned, shared })
    }

    pub fn get_document_detail(&self, doc_id: &str, user_id: &str) -> AppResult<DocumentDetail> {
        let doc = self.get_document_record(doc_id)?;
        let access_level = self
            .get_access_level(&doc, user_id)?
            .ok_or_else(|| AppError::Forbidden("You do not have access to this document.".into()))?;

        self.build_document_detail(doc, access_level)
    }

    fn build_document_detail(
        &self,
        doc: DocumentRecord,
        access_level: AccessLevel,
    ) -> AppResult<DocumentDetail> {
        let users_map: HashMap<String, User> = self
            .list_users()?
            .into_iter()
            .map(|u| (u.id.clone(), u))
            .collect();

        let owner = users_map
            .get(&doc.owner_id)
            .cloned()
            .unwrap_or_else(|| fallback_user(&doc.owner_id));
        let updated_by_name = users_map
            .get(&doc.updated_by)
            .map(|u| u.name.clone())
            .unwrap_or_else(|| "Unknown".into());

        let shares = self.list_shares_for_doc_with_users(&doc.id, &users_map)?;
        let attachments = self.list_attachments_for_doc(&doc.id)?;
        let comments = self.list_comments_for_doc(&doc.id)?;
        let revisions_count = self.list_revisions(&doc.id)?.len();
        let stats = compute_stats(&doc.content_html);

        Ok(DocumentDetail {
            id: doc.id,
            title: doc.title,
            header_html: doc.header_html,
            content_html: doc.content_html,
            footer_html: doc.footer_html,
            owner,
            access_level,
            shares,
            attachments,
            comments,
            version: doc.version,
            created_at: doc.created_at,
            updated_at: doc.updated_at,
            updated_by_name,
            stats,
            revisions_count,
        })
    }

    pub fn create_document(
        &self,
        owner: &User,
        title: Option<String>,
        content_html: Option<String>,
    ) -> AppResult<DocumentDetail> {
        self.create_document_with_parts(owner, title, None, content_html, None)
    }

    pub fn create_document_with_parts(
        &self,
        owner: &User,
        title: Option<String>,
        header_html: Option<String>,
        content_html: Option<String>,
        footer_html: Option<String>,
    ) -> AppResult<DocumentDetail> {
        let clean_title = title
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| "Untitled Document".to_string());
        if clean_title.chars().count() > 200 {
            return Err(AppError::BadRequest(
                "Document title must be 200 characters or fewer.".into(),
            ));
        }

        let clean_header = sanitize_optional_html(header_html.as_deref().unwrap_or(""));
        let clean_html = sanitize_html(content_html.as_deref().unwrap_or("<p></p>"));
        let clean_footer = sanitize_optional_html(footer_html.as_deref().unwrap_or(""));
        let now = now_rfc3339();
        let doc = DocumentRecord {
            id: format!("doc-{}", Uuid::new_v4().simple()),
            title: clean_title,
            header_html: clean_header.clone(),
            content_html: clean_html.clone(),
            footer_html: clean_footer.clone(),
            owner_id: owner.id.clone(),
            version: 1,
            created_at: now.clone(),
            updated_at: now.clone(),
            updated_by: owner.id.clone(),
        };

        let initial_rev = RevisionRecord {
            doc_id: doc.id.clone(),
            version: 1,
            title: doc.title.clone(),
            header_html: clean_header,
            content_html: clean_html,
            footer_html: clean_footer,
            saved_by: owner.id.clone(),
            saved_by_name: owner.name.clone(),
            created_at: now,
        };

        let write_txn = self.begin_write()?;
        {
            let mut docs_t = write_txn.open_table(DOCUMENTS_TABLE).map_err(db_err)?;
            let doc_json = to_json(&doc)?;
            docs_t
                .insert(doc.id.as_str(), doc_json.as_str())
                .map_err(db_err)?;

            let mut revs_t = write_txn.open_table(REVISIONS_TABLE).map_err(db_err)?;
            let rev_key = revision_key(&doc.id, initial_rev.version);
            let rev_json = to_json(&initial_rev)?;
            revs_t
                .insert(rev_key.as_str(), rev_json.as_str())
                .map_err(db_err)?;
        }
        write_txn.commit().map_err(db_err)?;

        self.build_document_detail(doc, AccessLevel::Owner)
    }

    pub fn update_document(
        &self,
        doc_id: &str,
        actor: &User,
        new_title: Option<String>,
        new_content_html: Option<String>,
        create_revision: bool,
    ) -> AppResult<DocumentDetail> {
        self.update_document_with_parts(
            doc_id,
            actor,
            new_title,
            None,
            new_content_html,
            None,
            create_revision,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_document_with_parts(
        &self,
        doc_id: &str,
        actor: &User,
        new_title: Option<String>,
        new_header_html: Option<String>,
        new_content_html: Option<String>,
        new_footer_html: Option<String>,
        create_revision: bool,
    ) -> AppResult<DocumentDetail> {
        let mut doc = self.get_document_record(doc_id)?;
        let access_level = self
            .get_access_level(&doc, &actor.id)?
            .ok_or_else(|| AppError::Forbidden("You do not have access to this document.".into()))?;

        if !access_level.can_edit() {
            return Err(AppError::Forbidden(
                "Only Owners and Editors can modify document content. Ask the owner for Editor access."
                    .into(),
            ));
        }

        if let Some(title) = new_title {
            let trimmed = title.trim();
            if trimmed.is_empty() {
                return Err(AppError::BadRequest(
                    "Document title cannot be empty.".into(),
                ));
            }
            if trimmed.chars().count() > 200 {
                return Err(AppError::BadRequest(
                    "Document title must be 200 characters or fewer.".into(),
                ));
            }
            doc.title = trimmed.to_string();
        }

        if let Some(header) = new_header_html {
            doc.header_html = sanitize_optional_html(&header);
        }

        if let Some(html) = new_content_html {
            doc.content_html = sanitize_html(&html);
        }

        if let Some(footer) = new_footer_html {
            doc.footer_html = sanitize_optional_html(&footer);
        }

        doc.version += 1;
        doc.updated_at = now_rfc3339();
        doc.updated_by = actor.id.clone();

        let should_snapshot = create_revision || doc.version % 10 == 0;

        let write_txn = self.begin_write()?;
        {
            let mut docs_t = write_txn.open_table(DOCUMENTS_TABLE).map_err(db_err)?;
            let doc_json = to_json(&doc)?;
            docs_t
                .insert(doc.id.as_str(), doc_json.as_str())
                .map_err(db_err)?;

            if should_snapshot {
                let mut revs_t = write_txn.open_table(REVISIONS_TABLE).map_err(db_err)?;
                let rev = RevisionRecord {
                    doc_id: doc.id.clone(),
                    version: doc.version,
                    title: doc.title.clone(),
                    header_html: doc.header_html.clone(),
                    content_html: doc.content_html.clone(),
                    footer_html: doc.footer_html.clone(),
                    saved_by: actor.id.clone(),
                    saved_by_name: actor.name.clone(),
                    created_at: doc.updated_at.clone(),
                };
                let key = revision_key(&doc.id, rev.version);
                let json = to_json(&rev)?;
                revs_t.insert(key.as_str(), json.as_str()).map_err(db_err)?;
            }
        }
        write_txn.commit().map_err(db_err)?;

        self.build_document_detail(doc, access_level)
    }

    pub fn append_content_to_document(
        &self,
        doc_id: &str,
        actor: &User,
        imported_html: &str,
    ) -> AppResult<DocumentDetail> {
        let doc = self.get_document_record(doc_id)?;
        let combined = if html_to_plain_text(&doc.content_html).trim().is_empty() {
            imported_html.to_string()
        } else {
            format!("{}<hr>{}", doc.content_html, imported_html)
        };
        self.update_document(doc_id, actor, None, Some(combined), true)
    }

    pub fn delete_document(&self, doc_id: &str, actor_id: &str) -> AppResult<()> {
        let doc = self.get_document_record(doc_id)?;
        if doc.owner_id != actor_id {
            return Err(AppError::Forbidden(
                "Only the document owner can delete this document.".into(),
            ));
        }

        let share_keys: Vec<String> = self
            .list_share_records_for_doc(doc_id)?
            .into_iter()
            .map(|s| share_key(&s.doc_id, &s.user_id))
            .collect();
        let att_ids: Vec<String> = self
            .list_attachments_for_doc(doc_id)?
            .into_iter()
            .map(|a| a.id)
            .collect();
        let rev_keys: Vec<String> = self
            .list_revisions(doc_id)?
            .into_iter()
            .map(|r| revision_key(&r.doc_id, r.version))
            .collect();
        let comment_keys: Vec<String> = self
            .list_comments_for_doc(doc_id)?
            .into_iter()
            .map(|c| comment_key(&c.doc_id, &c.id))
            .collect();

        let write_txn = self.begin_write()?;
        {
            let mut docs_t = write_txn.open_table(DOCUMENTS_TABLE).map_err(db_err)?;
            docs_t.remove(doc_id).map_err(db_err)?;

            let mut shares_t = write_txn.open_table(SHARES_TABLE).map_err(db_err)?;
            for k in &share_keys {
                shares_t.remove(k.as_str()).map_err(db_err)?;
            }

            let mut atts_t = write_txn.open_table(ATTACHMENTS_TABLE).map_err(db_err)?;
            let mut blobs_t = write_txn.open_table(ATTACHMENT_BLOBS_TABLE).map_err(db_err)?;
            for id in &att_ids {
                atts_t.remove(id.as_str()).map_err(db_err)?;
                blobs_t.remove(id.as_str()).map_err(db_err)?;
            }

            let mut revs_t = write_txn.open_table(REVISIONS_TABLE).map_err(db_err)?;
            for k in &rev_keys {
                revs_t.remove(k.as_str()).map_err(db_err)?;
            }

            let mut comments_t = write_txn.open_table(COMMENTS_TABLE).map_err(db_err)?;
            for k in &comment_keys {
                comments_t.remove(k.as_str()).map_err(db_err)?;
            }
        }
        write_txn.commit().map_err(db_err)?;
        Ok(())
    }

    // ──────────────────────────── Shares ────────────────────────────

    fn list_share_records_for_doc(&self, doc_id: &str) -> AppResult<Vec<ShareRecord>> {
        let read_txn = self.begin_read()?;
        let table = read_txn.open_table(SHARES_TABLE).map_err(db_err)?;
        let prefix = format!("{doc_id}:");
        let mut results = Vec::new();
        for entry in table.range(prefix.as_str()..).map_err(db_err)? {
            let (k, v) = entry.map_err(db_err)?;
            if !k.value().starts_with(&prefix) {
                break;
            }
            results.push(from_json(v.value())?);
        }
        Ok(results)
    }

    fn list_shares_for_doc_with_users(
        &self,
        doc_id: &str,
        users_map: &HashMap<String, User>,
    ) -> AppResult<Vec<ShareView>> {
        let records = self.list_share_records_for_doc(doc_id)?;
        let mut views = Vec::new();
        for rec in records {
            if let Some(user) = users_map.get(&rec.user_id) {
                views.push(ShareView {
                    user: user.clone(),
                    role: rec.role,
                    shared_at: rec.shared_at,
                });
            }
        }
        views.sort_by(|a, b| a.user.name.cmp(&b.user.name));
        Ok(views)
    }

    pub fn list_shares(&self, doc_id: &str, actor_id: &str) -> AppResult<Vec<ShareView>> {
        let doc = self.get_document_record(doc_id)?;
        let _ = self
            .get_access_level(&doc, actor_id)?
            .ok_or_else(|| AppError::Forbidden("You do not have access to this document.".into()))?;
        let users_map: HashMap<String, User> = self
            .list_users()?
            .into_iter()
            .map(|u| (u.id.clone(), u))
            .collect();
        self.list_shares_for_doc_with_users(doc_id, &users_map)
    }

    /// Grants or updates share access. Returns `(updated_shares, target_user_id)`.
    pub fn upsert_share(
        &self,
        doc_id: &str,
        actor_id: &str,
        target_email: &str,
        role: ShareRole,
    ) -> AppResult<(Vec<ShareView>, String)> {
        let doc = self.get_document_record(doc_id)?;
        if doc.owner_id != actor_id {
            return Err(AppError::Forbidden(
                "Only the document owner can manage sharing permissions.".into(),
            ));
        }

        let target_user = self.find_user_by_email(target_email)?.ok_or_else(|| {
            AppError::NotFound(format!(
                "No user found with email '{}'. Check the user directory or create an account first.",
                target_email.trim()
            ))
        })?;

        if target_user.id == doc.owner_id {
            return Err(AppError::BadRequest(
                "You already own this document and cannot share it with yourself.".into(),
            ));
        }

        let share = ShareRecord {
            doc_id: doc.id.clone(),
            user_id: target_user.id.clone(),
            role,
            shared_by: actor_id.to_string(),
            shared_at: now_rfc3339(),
        };

        let write_txn = self.begin_write()?;
        {
            let mut shares_t = write_txn.open_table(SHARES_TABLE).map_err(db_err)?;
            let key = share_key(&doc.id, &target_user.id);
            let json = to_json(&share)?;
            shares_t.insert(key.as_str(), json.as_str()).map_err(db_err)?;
        }
        write_txn.commit().map_err(db_err)?;

        let shares = self.list_shares(doc_id, actor_id)?;
        Ok((shares, target_user.id))
    }

    pub fn remove_share(
        &self,
        doc_id: &str,
        actor_id: &str,
        target_user_id: &str,
    ) -> AppResult<Vec<ShareView>> {
        let doc = self.get_document_record(doc_id)?;
        if doc.owner_id != actor_id && actor_id != target_user_id {
            return Err(AppError::Forbidden(
                "Only the document owner can revoke another user's access.".into(),
            ));
        }

        let write_txn = self.begin_write()?;
        {
            let mut shares_t = write_txn.open_table(SHARES_TABLE).map_err(db_err)?;
            let key = share_key(doc_id, target_user_id);
            shares_t.remove(key.as_str()).map_err(db_err)?;
        }
        write_txn.commit().map_err(db_err)?;

        if doc.owner_id == actor_id {
            self.list_shares(doc_id, actor_id)
        } else {
            Ok(Vec::new())
        }
    }

    // ─────────────────────────── Comments ───────────────────────────

    pub fn list_comments_for_doc(&self, doc_id: &str) -> AppResult<Vec<CommentThread>> {
        let read_txn = self.begin_read()?;
        let table = read_txn.open_table(COMMENTS_TABLE).map_err(db_err)?;
        let prefix = format!("{doc_id}:");
        let mut results: Vec<CommentThread> = Vec::new();
        for entry in table.range(prefix.as_str()..).map_err(db_err)? {
            let (k, v) = entry.map_err(db_err)?;
            if !k.value().starts_with(&prefix) {
                break;
            }
            results.push(from_json(v.value())?);
        }
        // Open comments first, then newest first within each group
        results.sort_by(|a, b| {
            a.resolved
                .cmp(&b.resolved)
                .then_with(|| b.created_at.cmp(&a.created_at))
        });
        Ok(results)
    }

    pub fn list_comments(&self, doc_id: &str, actor_id: &str) -> AppResult<Vec<CommentThread>> {
        let doc = self.get_document_record(doc_id)?;
        let _ = self
            .get_access_level(&doc, actor_id)?
            .ok_or_else(|| AppError::Forbidden("You do not have access to this document.".into()))?;
        self.list_comments_for_doc(doc_id)
    }

    fn get_comment_record(&self, doc_id: &str, comment_id: &str) -> AppResult<CommentThread> {
        let read_txn = self.begin_read()?;
        let table = read_txn.open_table(COMMENTS_TABLE).map_err(db_err)?;
        let key = comment_key(doc_id, comment_id);
        match table.get(key.as_str()).map_err(db_err)? {
            Some(v) => from_json(v.value()),
            None => Err(AppError::NotFound("Comment thread not found.".into())),
        }
    }

    pub fn create_comment(
        &self,
        doc_id: &str,
        actor: &User,
        quote: String,
        body: String,
    ) -> AppResult<CommentThread> {
        let doc = self.get_document_record(doc_id)?;
        let access = self
            .get_access_level(&doc, &actor.id)?
            .ok_or_else(|| AppError::Forbidden("You do not have access to this document.".into()))?;
        if !access.can_comment() {
            return Err(AppError::Forbidden(
                "Viewers cannot add comments. Ask the owner for Commenter or Editor access.".into(),
            ));
        }

        let clean_body = validate_comment_body(&body)?;
        let clean_quote: String = quote.trim().chars().take(240).collect();

        let thread = CommentThread {
            id: format!("cmt-{}", Uuid::new_v4().simple()),
            doc_id: doc_id.to_string(),
            quote: clean_quote,
            author_id: actor.id.clone(),
            author_name: actor.name.clone(),
            author_color: actor.avatar_color.clone(),
            body: clean_body,
            created_at: now_rfc3339(),
            updated_at: None,
            resolved: false,
            resolved_by: None,
            resolved_by_name: None,
            resolved_at: None,
            replies: Vec::new(),
        };

        let write_txn = self.begin_write()?;
        {
            let mut table = write_txn.open_table(COMMENTS_TABLE).map_err(db_err)?;
            let key = comment_key(doc_id, &thread.id);
            let json = to_json(&thread)?;
            table.insert(key.as_str(), json.as_str()).map_err(db_err)?;
        }
        write_txn.commit().map_err(db_err)?;
        Ok(thread)
    }

    pub fn update_comment(
        &self,
        doc_id: &str,
        comment_id: &str,
        actor: &User,
        body: String,
    ) -> AppResult<CommentThread> {
        let doc = self.get_document_record(doc_id)?;
        let access = self
            .get_access_level(&doc, &actor.id)?
            .ok_or_else(|| AppError::Forbidden("You do not have access to this document.".into()))?;
        if !access.can_comment() {
            return Err(AppError::Forbidden(
                "Viewers cannot edit comments.".into(),
            ));
        }

        let mut thread = self.get_comment_record(doc_id, comment_id)?;
        if thread.author_id != actor.id {
            return Err(AppError::Forbidden(
                "Only the comment author can edit this comment.".into(),
            ));
        }

        thread.body = validate_comment_body(&body)?;
        thread.updated_at = Some(now_rfc3339());

        let write_txn = self.begin_write()?;
        {
            let mut table = write_txn.open_table(COMMENTS_TABLE).map_err(db_err)?;
            let key = comment_key(doc_id, comment_id);
            let json = to_json(&thread)?;
            table.insert(key.as_str(), json.as_str()).map_err(db_err)?;
        }
        write_txn.commit().map_err(db_err)?;
        Ok(thread)
    }

    pub fn add_comment_reply(
        &self,
        doc_id: &str,
        comment_id: &str,
        actor: &User,
        body: String,
    ) -> AppResult<CommentThread> {
        let doc = self.get_document_record(doc_id)?;
        let access = self
            .get_access_level(&doc, &actor.id)?
            .ok_or_else(|| AppError::Forbidden("You do not have access to this document.".into()))?;
        if !access.can_comment() {
            return Err(AppError::Forbidden(
                "Viewers cannot reply to comments. Ask the owner for Commenter or Editor access."
                    .into(),
            ));
        }

        let clean_body = validate_comment_body(&body)?;
        let mut thread = self.get_comment_record(doc_id, comment_id)?;

        // Match Google Docs behavior: replying to a resolved comment reopens it automatically
        if thread.resolved {
            thread.resolved = false;
            thread.resolved_by = None;
            thread.resolved_by_name = None;
            thread.resolved_at = None;
        }

        thread.replies.push(CommentReply {
            id: format!("rep-{}", Uuid::new_v4().simple()),
            author_id: actor.id.clone(),
            author_name: actor.name.clone(),
            author_color: actor.avatar_color.clone(),
            body: clean_body,
            created_at: now_rfc3339(),
            updated_at: None,
        });

        let write_txn = self.begin_write()?;
        {
            let mut table = write_txn.open_table(COMMENTS_TABLE).map_err(db_err)?;
            let key = comment_key(doc_id, comment_id);
            let json = to_json(&thread)?;
            table.insert(key.as_str(), json.as_str()).map_err(db_err)?;
        }
        write_txn.commit().map_err(db_err)?;
        Ok(thread)
    }

    pub fn set_comment_resolved(
        &self,
        doc_id: &str,
        comment_id: &str,
        actor: &User,
        resolved: bool,
    ) -> AppResult<CommentThread> {
        let doc = self.get_document_record(doc_id)?;
        let access = self
            .get_access_level(&doc, &actor.id)?
            .ok_or_else(|| AppError::Forbidden("You do not have access to this document.".into()))?;
        if !access.can_comment() {
            return Err(AppError::Forbidden(
                "Viewers cannot resolve or reopen comments.".into(),
            ));
        }

        let mut thread = self.get_comment_record(doc_id, comment_id)?;
        thread.resolved = resolved;
        if resolved {
            thread.resolved_by = Some(actor.id.clone());
            thread.resolved_by_name = Some(actor.name.clone());
            thread.resolved_at = Some(now_rfc3339());
        } else {
            thread.resolved_by = None;
            thread.resolved_by_name = None;
            thread.resolved_at = None;
        }

        let write_txn = self.begin_write()?;
        {
            let mut table = write_txn.open_table(COMMENTS_TABLE).map_err(db_err)?;
            let key = comment_key(doc_id, comment_id);
            let json = to_json(&thread)?;
            table.insert(key.as_str(), json.as_str()).map_err(db_err)?;
        }
        write_txn.commit().map_err(db_err)?;
        Ok(thread)
    }

    pub fn delete_comment(
        &self,
        doc_id: &str,
        comment_id: &str,
        actor_id: &str,
    ) -> AppResult<()> {
        let doc = self.get_document_record(doc_id)?;
        let access = self
            .get_access_level(&doc, actor_id)?
            .ok_or_else(|| AppError::Forbidden("You do not have access to this document.".into()))?;
        let thread = self.get_comment_record(doc_id, comment_id)?;
        if thread.author_id != actor_id && !access.is_owner() {
            return Err(AppError::Forbidden(
                "Only the comment author or document owner can delete this comment.".into(),
            ));
        }

        let write_txn = self.begin_write()?;
        {
            let mut table = write_txn.open_table(COMMENTS_TABLE).map_err(db_err)?;
            let key = comment_key(doc_id, comment_id);
            table.remove(key.as_str()).map_err(db_err)?;
        }
        write_txn.commit().map_err(db_err)?;
        Ok(())
    }

    pub fn delete_comment_reply(
        &self,
        doc_id: &str,
        comment_id: &str,
        reply_id: &str,
        actor_id: &str,
    ) -> AppResult<CommentThread> {
        let doc = self.get_document_record(doc_id)?;
        let access = self
            .get_access_level(&doc, actor_id)?
            .ok_or_else(|| AppError::Forbidden("You do not have access to this document.".into()))?;
        let mut thread = self.get_comment_record(doc_id, comment_id)?;
        let pos = thread
            .replies
            .iter()
            .position(|r| r.id == reply_id)
            .ok_or_else(|| AppError::NotFound("Reply not found.".into()))?;

        if thread.replies[pos].author_id != actor_id && !access.is_owner() {
            return Err(AppError::Forbidden(
                "Only the reply author or document owner can delete this reply.".into(),
            ));
        }
        thread.replies.remove(pos);

        let write_txn = self.begin_write()?;
        {
            let mut table = write_txn.open_table(COMMENTS_TABLE).map_err(db_err)?;
            let key = comment_key(doc_id, comment_id);
            let json = to_json(&thread)?;
            table.insert(key.as_str(), json.as_str()).map_err(db_err)?;
        }
        write_txn.commit().map_err(db_err)?;
        Ok(thread)
    }

    // ───────────────────────── Attachments ─────────────────────────

    pub fn list_attachments_for_doc(&self, doc_id: &str) -> AppResult<Vec<AttachmentRecord>> {
        let read_txn = self.begin_read()?;
        let table = read_txn.open_table(ATTACHMENTS_TABLE).map_err(db_err)?;
        let mut results = Vec::new();
        for entry in table.iter().map_err(db_err)? {
            let (_, v) = entry.map_err(db_err)?;
            let att: AttachmentRecord = from_json(v.value())?;
            if att.doc_id == doc_id {
                results.push(att);
            }
        }
        results.sort_by(|a, b| b.uploaded_at.cmp(&a.uploaded_at));
        Ok(results)
    }

    pub fn add_attachment(
        &self,
        doc_id: &str,
        actor_id: &str,
        filename: String,
        content_type: String,
        bytes: &[u8],
    ) -> AppResult<AttachmentRecord> {
        let doc = self.get_document_record(doc_id)?;
        let access = self
            .get_access_level(&doc, actor_id)?
            .ok_or_else(|| AppError::Forbidden("You do not have access to this document.".into()))?;
        if !access.can_edit() {
            return Err(AppError::Forbidden(
                "Only Owners and Editors can upload attachments to this document.".into(),
            ));
        }

        let record = AttachmentRecord {
            id: format!("att-{}", Uuid::new_v4().simple()),
            doc_id: doc_id.to_string(),
            filename,
            content_type,
            size_bytes: bytes.len() as u64,
            uploaded_by: actor_id.to_string(),
            uploaded_at: now_rfc3339(),
        };

        let write_txn = self.begin_write()?;
        {
            let mut atts_t = write_txn.open_table(ATTACHMENTS_TABLE).map_err(db_err)?;
            let json = to_json(&record)?;
            atts_t
                .insert(record.id.as_str(), json.as_str())
                .map_err(db_err)?;

            let mut blobs_t = write_txn.open_table(ATTACHMENT_BLOBS_TABLE).map_err(db_err)?;
            blobs_t.insert(record.id.as_str(), bytes).map_err(db_err)?;
        }
        write_txn.commit().map_err(db_err)?;
        Ok(record)
    }

    pub fn get_attachment_with_bytes(
        &self,
        doc_id: &str,
        att_id: &str,
        actor_id: &str,
    ) -> AppResult<(AttachmentRecord, Vec<u8>)> {
        let doc = self.get_document_record(doc_id)?;
        let _ = self
            .get_access_level(&doc, actor_id)?
            .ok_or_else(|| AppError::Forbidden("You do not have access to this document.".into()))?;

        let read_txn = self.begin_read()?;
        let atts_t = read_txn.open_table(ATTACHMENTS_TABLE).map_err(db_err)?;
        let blobs_t = read_txn.open_table(ATTACHMENT_BLOBS_TABLE).map_err(db_err)?;

        let record: AttachmentRecord = match atts_t.get(att_id).map_err(db_err)? {
            Some(v) => from_json(v.value())?,
            None => return Err(AppError::NotFound("Attachment not found.".into())),
        };
        if record.doc_id != doc_id {
            return Err(AppError::NotFound(
                "Attachment does not belong to this document.".into(),
            ));
        }
        let bytes = match blobs_t.get(att_id).map_err(db_err)? {
            Some(v) => v.value().to_vec(),
            None => return Err(AppError::NotFound("Attachment payload not found.".into())),
        };

        Ok((record, bytes))
    }

    pub fn delete_attachment(
        &self,
        doc_id: &str,
        att_id: &str,
        actor_id: &str,
    ) -> AppResult<()> {
        let doc = self.get_document_record(doc_id)?;
        let access = self
            .get_access_level(&doc, actor_id)?
            .ok_or_else(|| AppError::Forbidden("You do not have access to this document.".into()))?;
        if !access.can_edit() {
            return Err(AppError::Forbidden(
                "Only Owners and Editors can delete attachments.".into(),
            ));
        }

        let write_txn = self.begin_write()?;
        {
            let mut atts_t = write_txn.open_table(ATTACHMENTS_TABLE).map_err(db_err)?;
            let existed = match atts_t.get(att_id).map_err(db_err)? {
                Some(v) => from_json::<AttachmentRecord>(v.value())?.doc_id == doc_id,
                None => false,
            };
            if !existed {
                return Err(AppError::NotFound("Attachment not found.".into()));
            }
            atts_t.remove(att_id).map_err(db_err)?;

            let mut blobs_t = write_txn.open_table(ATTACHMENT_BLOBS_TABLE).map_err(db_err)?;
            blobs_t.remove(att_id).map_err(db_err)?;
        }
        write_txn.commit().map_err(db_err)?;
        Ok(())
    }

    // ────────────────────────── Revisions ──────────────────────────

    pub fn list_revisions(&self, doc_id: &str) -> AppResult<Vec<RevisionRecord>> {
        let read_txn = self.begin_read()?;
        let table = read_txn.open_table(REVISIONS_TABLE).map_err(db_err)?;
        let prefix = format!("{doc_id}:");
        let mut results: Vec<RevisionRecord> = Vec::new();
        for entry in table.range(prefix.as_str()..).map_err(db_err)? {
            let (k, v) = entry.map_err(db_err)?;
            if !k.value().starts_with(&prefix) {
                break;
            }
            results.push(from_json(v.value())?);
        }
        results.sort_by(|a, b| b.version.cmp(&a.version));
        Ok(results)
    }

    pub fn restore_revision(
        &self,
        doc_id: &str,
        version: u64,
        actor: &User,
    ) -> AppResult<DocumentDetail> {
        let read_txn = self.begin_read()?;
        let table = read_txn.open_table(REVISIONS_TABLE).map_err(db_err)?;
        let key = revision_key(doc_id, version);
        let rev: RevisionRecord = match table.get(key.as_str()).map_err(db_err)? {
            Some(v) => from_json(v.value())?,
            None => {
                return Err(AppError::NotFound(format!(
                    "Revision v{} not found for document.",
                    version
                )));
            }
        };
        drop(table);
        drop(read_txn);

        self.update_document_with_parts(
            doc_id,
            actor,
            Some(rev.title),
            Some(rev.header_html),
            Some(rev.content_html),
            Some(rev.footer_html),
            true,
        )
    }
}

fn validate_comment_body(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::BadRequest("Comment cannot be empty.".into()));
    }
    if trimmed.chars().count() > 2000 {
        return Err(AppError::BadRequest(
            "Comment must be 2000 characters or fewer.".into(),
        ));
    }
    Ok(trimmed.to_string())
}

fn share_key(doc_id: &str, user_id: &str) -> String {
    format!("{doc_id}:{user_id}")
}

fn revision_key(doc_id: &str, version: u64) -> String {
    format!("{doc_id}:{version:010}")
}

fn comment_key(doc_id: &str, comment_id: &str) -> String {
    format!("{doc_id}:{comment_id}")
}

fn fallback_user(id: &str) -> User {
    User {
        id: id.to_string(),
        name: "Unknown User".into(),
        email: "unknown@ajaia.dev".into(),
        avatar_color: "#64748b".into(),
        created_at: String::new(),
    }
}

fn db_err(e: impl std::fmt::Display) -> AppError {
    AppError::Internal(format!("Database error: {e}"))
}

fn to_json<T: serde::Serialize>(val: &T) -> AppResult<String> {
    serde_json::to_string(val).map_err(|e| AppError::Internal(format!("Serialization error: {e}")))
}

fn from_json<T: serde::de::DeserializeOwned>(s: &str) -> AppResult<T> {
    serde_json::from_str(s).map_err(|e| AppError::Internal(format!("Deserialization error: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn temp_store() -> (TempDir, Store) {
        let dir = TempDir::new().unwrap();
        let store = Store::open(&dir.path().join("test.redb")).unwrap();
        (dir, store)
    }

    #[test]
    fn seeds_demo_users_and_documents_and_persists_across_reopen() {
        let dir = TempDir::new().unwrap();
        let db_path = dir.path().join("persist.redb");

        let created_id = {
            let store = Store::open(&db_path).unwrap();
            let users = store.list_users().unwrap();
            assert_eq!(users.len(), 3);

            let alice = store.get_user("user-alice").unwrap().unwrap();
            let doc = store
                .create_document(
                    &alice,
                    Some("Persistence Test".into()),
                    Some("<h2>Saved</h2><p>Durable content</p>".into()),
                )
                .unwrap();
            doc.id
        };

        let reopened = Store::open(&db_path).unwrap();
        let loaded = reopened
            .get_document_detail(&created_id, "user-alice")
            .unwrap();
        assert_eq!(loaded.title, "Persistence Test");
        assert!(loaded.content_html.contains("<h2>Saved</h2>"));
        assert_eq!(loaded.access_level, AccessLevel::Owner);
    }

    #[test]
    fn enforces_owner_editor_commenter_and_viewer_permissions() {
        let (_dir, store) = temp_store();
        let alice = store.get_user("user-alice").unwrap().unwrap();
        let bob = store.get_user("user-bob").unwrap().unwrap();
        let carol = store.get_user("user-carol").unwrap().unwrap();

        let doc = store
            .create_document(&alice, Some("Private Spec".into()), Some("<p>v1</p>".into()))
            .unwrap();

        assert!(store.get_document_detail(&doc.id, &bob.id).is_err());

        // Share with Bob as Viewer, Carol as Commenter
        store
            .upsert_share(&doc.id, &alice.id, &bob.email, ShareRole::Viewer)
            .unwrap();
        store
            .upsert_share(&doc.id, &alice.id, &carol.email, ShareRole::Commenter)
            .unwrap();

        // Viewer cannot edit or comment
        let bob_view = store.get_document_detail(&doc.id, &bob.id).unwrap();
        assert_eq!(bob_view.access_level, AccessLevel::Viewer);
        assert!(store
            .update_document(&doc.id, &bob, Some("Hacked".into()), None, false)
            .is_err());
        assert!(store
            .create_comment(&doc.id, &bob, "v1".into(), "Viewer note".into())
            .is_err());

        // Commenter cannot edit document text, CAN add comments, reply, and resolve
        let carol_view = store.get_document_detail(&doc.id, &carol.id).unwrap();
        assert_eq!(carol_view.access_level, AccessLevel::Commenter);
        assert!(store
            .update_document(&doc.id, &carol, Some("Hacked".into()), None, false)
            .is_err());
        let cmt = store
            .create_comment(&doc.id, &carol, "v1".into(), "Looks great!".into())
            .unwrap();
        assert!(!cmt.resolved);

        // Upgrade Carol to Editor -> now can edit, still cannot delete or manage shares
        store
            .upsert_share(&doc.id, &alice.id, &carol.email, ShareRole::Editor)
            .unwrap();
        let updated = store
            .update_document(
                &doc.id,
                &carol,
                Some("Updated Spec".into()),
                Some("<p>v2</p>".into()),
                true,
            )
            .unwrap();
        assert_eq!(updated.title, "Updated Spec");
        assert_eq!(updated.version, 2);
        assert!(store.delete_document(&doc.id, &carol.id).is_err());
        assert!(store
            .upsert_share(&doc.id, &carol.id, &bob.email, ShareRole::Editor)
            .is_err());

        let bob_list = store.list_documents_for_user(&bob.id, None).unwrap();
        assert!(bob_list.shared.iter().any(|d| d.id == doc.id));
        assert!(!bob_list.owned.iter().any(|d| d.id == doc.id));
    }

    #[test]
    fn supports_google_docs_comment_lifecycle_reply_resolve_reopen_and_delete() {
        let (_dir, store) = temp_store();
        let alice = store.get_user("user-alice").unwrap().unwrap();
        let bob = store.get_user("user-bob").unwrap().unwrap();

        let doc = store
            .create_document(
                &alice,
                Some("Editorial Draft".into()),
                Some("<p>Ship fast with confidence.</p>".into()),
            )
            .unwrap();
        store
            .upsert_share(&doc.id, &alice.id, &bob.email, ShareRole::Commenter)
            .unwrap();

        // Bob creates anchored comment
        let thread = store
            .create_comment(&doc.id, &bob, "Ship fast".into(), "Clarify target date?".into())
            .unwrap();
        assert_eq!(thread.quote, "Ship fast");
        assert!(!thread.resolved);

        // Alice replies
        let with_reply = store
            .add_comment_reply(&doc.id, &thread.id, &alice, "Targeting Friday!".into())
            .unwrap();
        assert_eq!(with_reply.replies.len(), 1);

        // Alice marks comment as Resolved (Done)
        let resolved = store
            .set_comment_resolved(&doc.id, &thread.id, &alice, true)
            .unwrap();
        assert!(resolved.resolved);
        assert_eq!(resolved.resolved_by_name.as_deref(), Some("Alice Chen"));

        // Replying to a resolved comment automatically reopens it (Google Docs behavior)
        let reopened_by_reply = store
            .add_comment_reply(&doc.id, &thread.id, &bob, "Wait — one more question.".into())
            .unwrap();
        assert!(!reopened_by_reply.resolved);
        assert!(reopened_by_reply.resolved_at.is_none());
        assert_eq!(reopened_by_reply.replies.len(), 2);

        // Explicit resolve then explicit reopen
        let resolved_again = store
            .set_comment_resolved(&doc.id, &thread.id, &bob, true)
            .unwrap();
        assert!(resolved_again.resolved);
        let reopened_explicit = store
            .set_comment_resolved(&doc.id, &thread.id, &alice, false)
            .unwrap();
        assert!(!reopened_explicit.resolved);

        // Deleting document cascades comments
        store.delete_document(&doc.id, &alice.id).unwrap();
        assert!(store.list_comments_for_doc(&doc.id).unwrap().is_empty());
    }

    #[test]
    fn supports_attachments_and_revisions_and_cascade_delete() {
        let (_dir, store) = temp_store();
        let alice = store.get_user("user-alice").unwrap().unwrap();
        let doc = store
            .create_document(&alice, Some("With Assets".into()), Some("<p>Initial</p>".into()))
            .unwrap();

        let att = store
            .add_attachment(
                &doc.id,
                &alice.id,
                "notes.txt".into(),
                "text/plain".into(),
                b"hello attachment",
            )
            .unwrap();
        let (loaded_att, bytes) = store
            .get_attachment_with_bytes(&doc.id, &att.id, &alice.id)
            .unwrap();
        assert_eq!(loaded_att.filename, "notes.txt");
        assert_eq!(bytes, b"hello attachment");

        let v2 = store
            .update_document(&doc.id, &alice, None, Some("<p>Changed</p>".into()), true)
            .unwrap();
        assert_eq!(v2.version, 2);
        let restored = store.restore_revision(&doc.id, 1, &alice).unwrap();
        assert_eq!(restored.version, 3);
        assert!(restored.content_html.contains("Initial"));

        store.delete_document(&doc.id, &alice.id).unwrap();
        assert!(store.get_document_detail(&doc.id, &alice.id).is_err());
        assert!(store.list_attachments_for_doc(&doc.id).unwrap().is_empty());
        assert!(store.list_revisions(&doc.id).unwrap().is_empty());
    }
}
