import { useRef, useState } from 'react';
import {
  Clock,
  Download,
  MessageSquare,
  Paperclip,
  RotateCcw,
  Trash2,
  Upload,
  X,
} from 'lucide-react';
import { api } from '../api';
import { CommentsPanel } from './CommentsPanel';
import type { AttachmentRecord, CommentThread, RevisionRecord, User } from '../types';

export type SidePanelTab = 'comments' | 'attachments' | 'history';

interface SidePanelProps {
  tab: SidePanelTab;
  docId: string;
  currentUser: User;
  isDocOwner: boolean;
  canEdit: boolean;
  canComment: boolean;
  attachments: AttachmentRecord[];
  revisions: RevisionRecord[];
  loadingRevisions: boolean;
  comments: CommentThread[];
  activeCommentId: string | null;
  draftQuote: string;
  composerOpen: boolean;
  onClose: () => void;
  onTabChange: (tab: SidePanelTab) => void;
  onUploadAttachment: (file: File) => Promise<void>;
  onDeleteAttachment: (attId: string) => Promise<void>;
  onRestoreRevision: (version: number) => Promise<void>;
  onSelectComment: (commentId: string | null) => void;
  onClearDraftQuote: () => void;
  onOpenComposer: () => void;
  onCloseComposer: () => void;
  onCreateComment: (quote: string, body: string) => Promise<void>;
  onUpdateComment: (commentId: string, body: string) => Promise<void>;
  onAddReply: (commentId: string, body: string) => Promise<void>;
  onSetResolved: (commentId: string, resolved: boolean) => Promise<void>;
  onDeleteComment: (commentId: string) => Promise<void>;
  onDeleteReply: (commentId: string, replyId: string) => Promise<void>;
}

export function SidePanel({
  tab,
  docId,
  currentUser,
  isDocOwner,
  canEdit,
  canComment,
  attachments,
  revisions,
  loadingRevisions,
  comments,
  activeCommentId,
  draftQuote,
  composerOpen,
  onClose,
  onTabChange,
  onUploadAttachment,
  onDeleteAttachment,
  onRestoreRevision,
  onSelectComment,
  onClearDraftQuote,
  onOpenComposer,
  onCloseComposer,
  onCreateComment,
  onUpdateComment,
  onAddReply,
  onSetResolved,
  onDeleteComment,
  onDeleteReply,
}: SidePanelProps) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const fileRef = useRef<HTMLInputElement>(null);

  const openCommentsCount = comments.filter((c) => !c.resolved).length;

  async function handleFileSelect(e: React.ChangeEvent<HTMLInputElement>) {
    const file = e.target.files?.[0];
    e.target.value = '';
    if (!file) return;
    setError(null);
    setBusy(true);
    try {
      await onUploadAttachment(file);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to upload attachment.');
    } finally {
      setBusy(false);
    }
  }

  return (
    <aside className="right-panel" data-testid="side-panel">
      <div className="right-panel-header">
        <div className="panel-tabs">
          <button
            type="button"
            className={`panel-tab ${tab === 'comments' ? 'active' : ''}`}
            onClick={() => onTabChange('comments')}
            data-testid="panel-tab-comments"
          >
            <MessageSquare size={14} /> Comments ({openCommentsCount})
          </button>
          <button
            type="button"
            className={`panel-tab ${tab === 'attachments' ? 'active' : ''}`}
            onClick={() => onTabChange('attachments')}
            data-testid="panel-tab-attachments"
          >
            <Paperclip size={14} /> Files ({attachments.length})
          </button>
          <button
            type="button"
            className={`panel-tab ${tab === 'history' ? 'active' : ''}`}
            onClick={() => onTabChange('history')}
            data-testid="panel-tab-history"
          >
            <Clock size={14} /> History
          </button>
        </div>
        <button type="button" className="icon-btn" onClick={onClose} aria-label="Close panel">
          <X size={16} />
        </button>
      </div>

      {error && (
        <div className="alert alert-error panel-alert" role="alert">
          {error}
        </div>
      )}

      {tab === 'comments' ? (
        <CommentsPanel
          comments={comments}
          currentUser={currentUser}
          isDocOwner={isDocOwner}
          canComment={canComment}
          activeCommentId={activeCommentId}
          draftQuote={draftQuote}
          composerOpen={composerOpen}
          onSelectComment={onSelectComment}
          onClearDraftQuote={onClearDraftQuote}
          onOpenComposer={onOpenComposer}
          onCloseComposer={onCloseComposer}
          onCreateComment={onCreateComment}
          onUpdateComment={onUpdateComment}
          onAddReply={onAddReply}
          onSetResolved={onSetResolved}
          onDeleteComment={onDeleteComment}
          onDeleteReply={onDeleteReply}
        />
      ) : tab === 'attachments' ? (
        <div className="panel-body">
          {canEdit && (
            <div className="attachment-upload-box">
              <input
                ref={fileRef}
                type="file"
                accept=".txt,.md,.markdown,.docx,.pdf,.png,.jpg,.jpeg,.webp,.csv,.json"
                className="sr-only"
                onChange={handleFileSelect}
                data-testid="attachment-file-input"
              />
              <button
                type="button"
                className="btn btn-secondary btn-full"
                onClick={() => fileRef.current?.click()}
                disabled={busy}
                data-testid="upload-attachment-btn"
              >
                <Upload size={15} />
                <span>{busy ? 'Uploading...' : 'Attach a file'}</span>
              </button>
              <p className="muted-xs">
                Allowed: .txt, .md, .docx, .pdf, .png, .jpg, .webp, .csv, .json (max 5 MB)
              </p>
            </div>
          )}

          {attachments.length === 0 ? (
            <div className="panel-empty">
              <Paperclip size={24} className="muted-icon" />
              <p>No files attached to this document yet.</p>
            </div>
          ) : (
            <ul className="panel-list">
              {attachments.map((att) => (
                <li
                  key={att.id}
                  className="panel-item"
                  data-testid={`attachment-item-${att.filename}`}
                >
                  <div className="panel-item-info">
                    <div className="panel-item-title">{att.filename}</div>
                    <div className="muted-xs">
                      {formatSize(att.size_bytes)} · {formatTime(att.uploaded_at)}
                    </div>
                  </div>
                  <div className="panel-item-actions">
                    <a
                      href={api.attachmentDownloadUrl(currentUser.id, docId, att.id)}
                      className="icon-btn"
                      title="Download"
                      aria-label={`Download ${att.filename}`}
                    >
                      <Download size={15} />
                    </a>
                    {canEdit && (
                      <button
                        type="button"
                        className="icon-btn icon-btn-danger"
                        onClick={async () => {
                          setError(null);
                          setBusy(true);
                          try {
                            await onDeleteAttachment(att.id);
                          } catch (err) {
                            setError(err instanceof Error ? err.message : 'Delete failed.');
                          } finally {
                            setBusy(false);
                          }
                        }}
                        disabled={busy}
                        title="Delete attachment"
                        aria-label={`Delete ${att.filename}`}
                      >
                        <Trash2 size={15} />
                      </button>
                    )}
                  </div>
                </li>
              ))}
            </ul>
          )}
        </div>
      ) : (
        <div className="panel-body">
          <p className="muted-xs panel-hint">
            Snapshots are recorded on manual saves (Ctrl+S), file imports, restores, and every 10th
            edit.
          </p>
          {loadingRevisions ? (
            <p className="panel-empty">Loading history...</p>
          ) : revisions.length === 0 ? (
            <p className="panel-empty">No saved snapshots yet.</p>
          ) : (
            <ul className="panel-list">
              {revisions.map((rev) => (
                <li key={rev.version} className="panel-item">
                  <div className="panel-item-info">
                    <div className="panel-item-title">
                      Version {rev.version} — {rev.title}
                    </div>
                    <div className="muted-xs">
                      Saved by {rev.saved_by_name} · {formatTime(rev.created_at)}
                    </div>
                  </div>
                  {canEdit && (
                    <button
                      type="button"
                      className="btn btn-ghost btn-xs"
                      onClick={async () => {
                        setError(null);
                        setBusy(true);
                        try {
                          await onRestoreRevision(rev.version);
                        } catch (err) {
                          setError(err instanceof Error ? err.message : 'Restore failed.');
                        } finally {
                          setBusy(false);
                        }
                      }}
                      disabled={busy}
                      title="Restore this snapshot"
                    >
                      <RotateCcw size={13} /> Restore
                    </button>
                  )}
                </li>
              ))}
            </ul>
          )}
        </div>
      )}
    </aside>
  );
}

function formatSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

function formatTime(iso: string): string {
  try {
    return new Date(iso).toLocaleString(undefined, {
      month: 'short',
      day: 'numeric',
      hour: '2-digit',
      minute: '2-digit',
    });
  } catch {
    return iso;
  }
}
