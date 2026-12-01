import { useState } from 'react';
import {
  Check,
  CheckCircle2,
  CornerDownRight,
  MessageSquarePlus,
  Pencil,
  RotateCcw,
  Trash2,
  X,
} from 'lucide-react';
import type { CommentThread, User } from '../types';

interface CommentsPanelProps {
  comments: CommentThread[];
  currentUser: User;
  isDocOwner: boolean;
  canComment: boolean;
  activeCommentId: string | null;
  draftQuote: string;
  composerOpen: boolean;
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

export function CommentsPanel({
  comments,
  currentUser,
  isDocOwner,
  canComment,
  activeCommentId,
  draftQuote,
  composerOpen,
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
}: CommentsPanelProps) {
  const [filter, setFilter] = useState<'open' | 'resolved'>('open');
  const [newBody, setNewBody] = useState('');
  const [replyDrafts, setReplyDrafts] = useState<Record<string, string>>({});
  const [editingId, setEditingId] = useState<string | null>(null);
  const [editBody, setEditBody] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const openThreads = comments.filter((c) => !c.resolved);
  const resolvedThreads = comments.filter((c) => c.resolved);
  const visibleThreads = filter === 'open' ? openThreads : resolvedThreads;

  async function handleCreate(e: React.FormEvent) {
    e.preventDefault();
    if (!newBody.trim()) return;
    setError(null);
    setBusy(true);
    try {
      await onCreateComment(draftQuote, newBody.trim());
      setNewBody('');
      setFilter('open');
      onCloseComposer();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to post comment.');
    } finally {
      setBusy(false);
    }
  }

  async function handleReply(commentId: string, e: React.FormEvent) {
    e.preventDefault();
    const text = (replyDrafts[commentId] ?? '').trim();
    if (!text) return;
    setError(null);
    setBusy(true);
    try {
      await onAddReply(commentId, text);
      setReplyDrafts((prev) => ({ ...prev, [commentId]: '' }));
      setFilter('open');
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to post reply.');
    } finally {
      setBusy(false);
    }
  }

  async function handleResolveToggle(thread: CommentThread) {
    setError(null);
    setBusy(true);
    try {
      await onSetResolved(thread.id, !thread.resolved);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to update comment status.');
    } finally {
      setBusy(false);
    }
  }

  async function handleEditSave(commentId: string, e: React.FormEvent) {
    e.preventDefault();
    if (!editBody.trim()) return;
    setError(null);
    setBusy(true);
    try {
      await onUpdateComment(commentId, editBody.trim());
      setEditingId(null);
      setEditBody('');
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to update comment.');
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="panel-body comments-panel" data-testid="comments-panel">
      {/* Filter tabs: Open vs Resolved (Google Docs Comment History) */}
      <div className="comments-filter-bar">
        <div className="filter-pills">
          <button
            type="button"
            className={`filter-pill ${filter === 'open' ? 'active' : ''}`}
            onClick={() => setFilter('open')}
            data-testid="comments-filter-open"
          >
            Open ({openThreads.length})
          </button>
          <button
            type="button"
            className={`filter-pill ${filter === 'resolved' ? 'active' : ''}`}
            onClick={() => setFilter('resolved')}
            data-testid="comments-filter-resolved"
          >
            Resolved ({resolvedThreads.length})
          </button>
        </div>

        {canComment && !composerOpen && (
          <button
            type="button"
            className="btn btn-primary btn-xs"
            onClick={onOpenComposer}
            data-testid="new-comment-btn"
          >
            <MessageSquarePlus size={13} /> New
          </button>
        )}
      </div>

      {!canComment && (
        <div className="muted-xs comment-viewer-note">
          View-only access. Ask the owner for Commenter or Editor access to add or resolve comments.
        </div>
      )}

      {error && (
        <div className="alert alert-error" role="alert">
          {error}
        </div>
      )}

      {/* New Comment Composer */}
      {canComment && composerOpen && (
        <form
          className="comment-card comment-composer"
          onSubmit={handleCreate}
          data-testid="comment-composer"
        >
          <div className="comment-author-row">
            <span className="avatar avatar-xs" style={{ backgroundColor: currentUser.avatar_color }}>
              {initials(currentUser.name)}
            </span>
            <span className="comment-author-name">{currentUser.name}</span>
          </div>

          {draftQuote && (
            <div className="comment-quote-chip" data-testid="comment-draft-quote">
              <span className="quote-text">&ldquo;{draftQuote}&rdquo;</span>
              <button
                type="button"
                className="icon-btn icon-btn-xs"
                onClick={onClearDraftQuote}
                title="Remove text anchor"
                aria-label="Remove text anchor"
              >
                <X size={12} />
              </button>
            </div>
          )}

          <textarea
            className="comment-textarea"
            rows={3}
            placeholder={
              draftQuote
                ? 'Comment on selected text...'
                : 'Add a comment (or select text in the doc first)...'
            }
            value={newBody}
            onChange={(e) => setNewBody(e.target.value)}
            onKeyDown={(e) => {
              if ((e.ctrlKey || e.metaKey) && e.key === 'Enter' && newBody.trim()) {
                e.preventDefault();
                void handleCreate(e);
              }
            }}
            autoFocus
            data-testid="comment-body-input"
          />
          <div className="comment-composer-actions">
            <button
              type="button"
              className="btn btn-ghost btn-xs"
              onClick={() => {
                setNewBody('');
                onCloseComposer();
              }}
            >
              Cancel
            </button>
            <button
              type="submit"
              className="btn btn-primary btn-xs"
              disabled={busy || !newBody.trim()}
              data-testid="comment-submit-btn"
            >
              {busy ? 'Posting...' : 'Comment'}
            </button>
          </div>
        </form>
      )}

      {/* Thread List */}
      {visibleThreads.length === 0 ? (
        <div className="panel-empty">
          <CheckCircle2 size={24} className="muted-icon" />
          <p>
            {filter === 'open'
              ? 'No open comments. Select text in the document and click Comment (Ctrl+Alt+M).'
              : 'No resolved comments yet.'}
          </p>
        </div>
      ) : (
        <div className="comments-list">
          {visibleThreads.map((thread) => {
            const isSelected = thread.id === activeCommentId;
            const canDeleteThread = thread.author_id === currentUser.id || isDocOwner;
            const canEditThread = thread.author_id === currentUser.id && canComment;

            return (
              <article
                key={thread.id}
                className={`comment-card ${isSelected ? 'selected' : ''} ${thread.resolved ? 'resolved' : ''}`}
                onClick={() => onSelectComment(thread.id)}
                data-testid={`comment-card-${thread.id}`}
              >
                {thread.resolved && (
                  <div className="resolved-ribbon" data-testid={`resolved-badge-${thread.id}`}>
                    <CheckCircle2 size={12} />
                    <span>
                      Marked done by <strong>{thread.resolved_by_name ?? 'Collaborator'}</strong>
                    </span>
                  </div>
                )}

                {thread.quote && (
                  <div className="comment-quote-preview" title="Anchored text in document">
                    &ldquo;{thread.quote}&rdquo;
                  </div>
                )}

                <div className="comment-card-header">
                  <div className="comment-author-row">
                    <span
                      className="avatar avatar-xs"
                      style={{ backgroundColor: thread.author_color }}
                    >
                      {initials(thread.author_name)}
                    </span>
                    <div>
                      <div className="comment-author-name">{thread.author_name}</div>
                      <div className="muted-xs">
                        {formatTime(thread.created_at)}
                        {thread.updated_at ? ' · edited' : ''}
                      </div>
                    </div>
                  </div>

                  <div className="comment-card-actions" onClick={(e) => e.stopPropagation()}>
                    {canComment && (
                      <button
                        type="button"
                        className={`icon-btn ${thread.resolved ? '' : 'icon-btn-resolve'}`}
                        onClick={() => void handleResolveToggle(thread)}
                        disabled={busy}
                        title={thread.resolved ? 'Re-open discussion' : 'Mark as resolved (Done)'}
                        aria-label={thread.resolved ? 'Re-open comment' : 'Resolve comment'}
                        data-testid={
                          thread.resolved
                            ? `reopen-comment-${thread.id}`
                            : `resolve-comment-${thread.id}`
                        }
                      >
                        {thread.resolved ? <RotateCcw size={14} /> : <Check size={15} />}
                      </button>
                    )}
                    {canEditThread && editingId !== thread.id && (
                      <button
                        type="button"
                        className="icon-btn"
                        onClick={() => {
                          setEditingId(thread.id);
                          setEditBody(thread.body);
                        }}
                        title="Edit comment"
                        aria-label="Edit comment"
                      >
                        <Pencil size={13} />
                      </button>
                    )}
                    {canDeleteThread && (
                      <button
                        type="button"
                        className="icon-btn icon-btn-danger"
                        onClick={async () => {
                          setError(null);
                          setBusy(true);
                          try {
                            await onDeleteComment(thread.id);
                          } catch (err) {
                            setError(err instanceof Error ? err.message : 'Delete failed.');
                          } finally {
                            setBusy(false);
                          }
                        }}
                        disabled={busy}
                        title="Delete thread"
                        aria-label="Delete comment"
                        data-testid={`delete-comment-${thread.id}`}
                      >
                        <Trash2 size={13} />
                      </button>
                    )}
                  </div>
                </div>

                {editingId === thread.id ? (
                  <form
                    className="comment-edit-form"
                    onSubmit={(e) => void handleEditSave(thread.id, e)}
                    onClick={(e) => e.stopPropagation()}
                  >
                    <textarea
                      className="comment-textarea"
                      rows={2}
                      value={editBody}
                      onChange={(e) => setEditBody(e.target.value)}
                    />
                    <div className="comment-composer-actions">
                      <button
                        type="button"
                        className="btn btn-ghost btn-xs"
                        onClick={() => setEditingId(null)}
                      >
                        Cancel
                      </button>
                      <button type="submit" className="btn btn-primary btn-xs" disabled={busy}>
                        Save
                      </button>
                    </div>
                  </form>
                ) : (
                  <p className="comment-body">{thread.body}</p>
                )}

                {/* Replies */}
                {thread.replies.length > 0 && (
                  <div className="comment-replies">
                    {thread.replies.map((rep) => {
                      const canDelRep = rep.author_id === currentUser.id || isDocOwner;
                      return (
                        <div key={rep.id} className="reply-row" data-testid={`reply-row-${rep.id}`}>
                          <span
                            className="avatar avatar-xxs"
                            style={{ backgroundColor: rep.author_color }}
                          >
                            {initials(rep.author_name)}
                          </span>
                          <div className="reply-content">
                            <div className="reply-header">
                              <span className="reply-author">{rep.author_name}</span>
                              <span className="muted-xs">{formatTime(rep.created_at)}</span>
                              {canDelRep && (
                                <button
                                  type="button"
                                  className="icon-btn icon-btn-xs icon-btn-danger"
                                  onClick={async (e) => {
                                    e.stopPropagation();
                                    setBusy(true);
                                    try {
                                      await onDeleteReply(thread.id, rep.id);
                                    } finally {
                                      setBusy(false);
                                    }
                                  }}
                                  title="Delete reply"
                                  aria-label="Delete reply"
                                >
                                  <Trash2 size={11} />
                                </button>
                              )}
                            </div>
                            <p className="reply-body">{rep.body}</p>
                          </div>
                        </div>
                      );
                    })}
                  </div>
                )}

                {/* Reply Form */}
                {canComment && (
                  <form
                    className="reply-form"
                    onSubmit={(e) => void handleReply(thread.id, e)}
                    onClick={(e) => e.stopPropagation()}
                  >
                    <input
                      type="text"
                      className="text-input input-sm reply-input"
                      placeholder={thread.resolved ? 'Reply to re-open...' : 'Reply...'}
                      value={replyDrafts[thread.id] ?? ''}
                      onChange={(e) =>
                        setReplyDrafts((prev) => ({ ...prev, [thread.id]: e.target.value }))
                      }
                      data-testid={`reply-input-${thread.id}`}
                    />
                    <button
                      type="submit"
                      className="btn btn-secondary btn-xs"
                      disabled={busy || !(replyDrafts[thread.id] ?? '').trim()}
                      title="Post reply"
                      data-testid={`reply-submit-${thread.id}`}
                    >
                      <CornerDownRight size={12} />
                      <span>Reply</span>
                    </button>
                  </form>
                )}
              </article>
            );
          })}
        </div>
      )}
    </div>
  );
}

function initials(name: string): string {
  return name
    .split(/\s+/)
    .slice(0, 2)
    .map((p) => p[0]?.toUpperCase() ?? '')
    .join('');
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
