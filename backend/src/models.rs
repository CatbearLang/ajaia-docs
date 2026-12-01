use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct User {
    pub id: String,
    pub name: String,
    pub email: String,
    pub avatar_color: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ShareRole {
    Viewer,
    Commenter,
    Editor,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum AccessLevel {
    Owner,
    Editor,
    Commenter,
    Viewer,
}

impl AccessLevel {
    pub fn can_edit(self) -> bool {
        matches!(self, AccessLevel::Owner | AccessLevel::Editor)
    }

    pub fn can_comment(self) -> bool {
        matches!(
            self,
            AccessLevel::Owner | AccessLevel::Editor | AccessLevel::Commenter
        )
    }

    pub fn is_owner(self) -> bool {
        matches!(self, AccessLevel::Owner)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentRecord {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub header_html: String,
    pub content_html: String,
    #[serde(default)]
    pub footer_html: String,
    pub owner_id: String,
    pub version: u64,
    pub created_at: String,
    pub updated_at: String,
    pub updated_by: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShareRecord {
    pub doc_id: String,
    pub user_id: String,
    pub role: ShareRole,
    pub shared_by: String,
    pub shared_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttachmentRecord {
    pub id: String,
    pub doc_id: String,
    pub filename: String,
    pub content_type: String,
    pub size_bytes: u64,
    pub uploaded_by: String,
    pub uploaded_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RevisionRecord {
    pub doc_id: String,
    pub version: u64,
    pub title: String,
    #[serde(default)]
    pub header_html: String,
    pub content_html: String,
    #[serde(default)]
    pub footer_html: String,
    pub saved_by: String,
    pub saved_by_name: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommentReply {
    pub id: String,
    pub author_id: String,
    pub author_name: String,
    pub author_color: String,
    pub body: String,
    pub created_at: String,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommentThread {
    pub id: String,
    pub doc_id: String,
    pub quote: String,
    pub author_id: String,
    pub author_name: String,
    pub author_color: String,
    pub body: String,
    pub created_at: String,
    pub updated_at: Option<String>,
    pub resolved: bool,
    pub resolved_by: Option<String>,
    pub resolved_by_name: Option<String>,
    pub resolved_at: Option<String>,
    pub replies: Vec<CommentReply>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShareView {
    pub user: User,
    pub role: ShareRole,
    pub shared_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentStats {
    pub word_count: usize,
    pub char_count: usize,
    pub reading_time_min: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentSummary {
    pub id: String,
    pub title: String,
    pub excerpt: String,
    pub owner: User,
    pub access_level: AccessLevel,
    pub shared_count: usize,
    pub attachments_count: usize,
    pub open_comments_count: usize,
    pub version: u64,
    pub created_at: String,
    pub updated_at: String,
    pub updated_by_name: String,
    pub stats: DocumentStats,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentDetail {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub header_html: String,
    pub content_html: String,
    #[serde(default)]
    pub footer_html: String,
    pub owner: User,
    pub access_level: AccessLevel,
    pub shares: Vec<ShareView>,
    pub attachments: Vec<AttachmentRecord>,
    pub comments: Vec<CommentThread>,
    pub version: u64,
    pub created_at: String,
    pub updated_at: String,
    pub updated_by_name: String,
    pub stats: DocumentStats,
    pub revisions_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentListResponse {
    pub owned: Vec<DocumentSummary>,
    pub shared: Vec<DocumentSummary>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateUserRequest {
    pub name: String,
    pub email: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateDocumentRequest {
    pub title: Option<String>,
    pub header_html: Option<String>,
    pub content_html: Option<String>,
    pub footer_html: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateDocumentRequest {
    pub title: Option<String>,
    pub header_html: Option<String>,
    pub content_html: Option<String>,
    pub footer_html: Option<String>,
    #[serde(default)]
    pub create_revision: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpsertShareRequest {
    pub email: String,
    pub role: ShareRole,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateCommentRequest {
    #[serde(default)]
    pub quote: String,
    pub body: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateCommentRequest {
    pub body: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateReplyRequest {
    pub body: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ResolveCommentRequest {
    pub resolved: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PresenceUser {
    pub id: String,
    pub name: String,
    pub email: String,
    pub avatar_color: String,
}
