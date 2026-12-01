export type ShareRole = 'viewer' | 'commenter' | 'editor';
export type AccessLevel = 'owner' | 'editor' | 'commenter' | 'viewer';

export interface User {
  id: string;
  name: string;
  email: string;
  avatar_color: string;
  created_at: string;
}

export interface ShareView {
  user: User;
  role: ShareRole;
  shared_at: string;
}

export interface AttachmentRecord {
  id: string;
  doc_id: string;
  filename: string;
  content_type: string;
  size_bytes: number;
  uploaded_by: string;
  uploaded_at: string;
}

export interface CommentReply {
  id: string;
  author_id: string;
  author_name: string;
  author_color: string;
  body: string;
  created_at: string;
  updated_at?: string | null;
}

export interface CommentThread {
  id: string;
  doc_id: string;
  quote: string;
  author_id: string;
  author_name: string;
  author_color: string;
  body: string;
  created_at: string;
  updated_at?: string | null;
  resolved: boolean;
  resolved_by?: string | null;
  resolved_by_name?: string | null;
  resolved_at?: string | null;
  replies: CommentReply[];
}

export interface DocumentStats {
  word_count: number;
  char_count: number;
  reading_time_min: number;
}

export interface DocumentSummary {
  id: string;
  title: string;
  excerpt: string;
  owner: User;
  access_level: AccessLevel;
  shared_count: number;
  attachments_count: number;
  open_comments_count: number;
  version: number;
  created_at: string;
  updated_at: string;
  updated_by_name: string;
  stats: DocumentStats;
}

export interface DocumentDetail {
  id: string;
  title: string;
  header_html: string;
  content_html: string;
  footer_html: string;
  owner: User;
  access_level: AccessLevel;
  shares: ShareView[];
  attachments: AttachmentRecord[];
  comments: CommentThread[];
  version: number;
  created_at: string;
  updated_at: string;
  updated_by_name: string;
  stats: DocumentStats;
  revisions_count: number;
}

export interface DocumentListResponse {
  owned: DocumentSummary[];
  shared: DocumentSummary[];
}

export interface RevisionRecord {
  doc_id: string;
  version: number;
  title: string;
  content_html: string;
  saved_by: string;
  saved_by_name: string;
  created_at: string;
}

export interface PresenceUser {
  id: string;
  name: string;
  email: string;
  avatar_color: string;
}

export type WsServerEvent =
  | { type: 'presence'; doc_id: string; users: PresenceUser[] }
  | {
      type: 'doc_updated';
      doc_id: string;
      title: string;
      header_html: string;
      content_html: string;
      footer_html: string;
      version: number;
      updated_by: string;
      updated_by_name: string;
      updated_at: string;
    }
  | { type: 'doc_deleted'; doc_id: string }
  | { type: 'comments_updated'; doc_id: string; actor_id: string; actor_name: string }
  | { type: 'share_updated'; doc_id: string; target_user_id: string; role: ShareRole }
  | { type: 'access_revoked'; doc_id: string; target_user_id: string };
