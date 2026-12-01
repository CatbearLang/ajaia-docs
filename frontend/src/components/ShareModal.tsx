import { useState } from 'react';
import { Crown, Shield, Trash2, UserPlus, X } from 'lucide-react';
import type { DocumentDetail, ShareRole, ShareView, User } from '../types';

interface ShareModalProps {
  doc: DocumentDetail;
  allUsers: User[];
  currentUser: User;
  onClose: () => void;
  onUpsertShare: (email: string, role: ShareRole) => Promise<void>;
  onRemoveShare: (targetUserId: string) => Promise<void>;
}

export function ShareModal({
  doc,
  allUsers,
  currentUser,
  onClose,
  onUpsertShare,
  onRemoveShare,
}: ShareModalProps) {
  const [email, setEmail] = useState('');
  const [role, setRole] = useState<ShareRole>('editor');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const isOwner = doc.access_level === 'owner';

  const suggestedUsers = allUsers.filter(
    (u) => u.id !== doc.owner.id && !doc.shares.some((s) => s.user.id === u.id)
  );

  async function handleSubmit(e: React.FormEvent) {
    e.preventDefault();
    if (!email.trim()) return;
    setError(null);
    setBusy(true);
    try {
      await onUpsertShare(email.trim(), role);
      setEmail('');
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to share document.');
    } finally {
      setBusy(false);
    }
  }

  async function handleRoleChange(share: ShareView, nextRole: ShareRole) {
    setError(null);
    setBusy(true);
    try {
      await onUpsertShare(share.user.email, nextRole);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to update permission.');
    } finally {
      setBusy(false);
    }
  }

  async function handleRemove(targetUserId: string) {
    setError(null);
    setBusy(true);
    try {
      await onRemoveShare(targetUserId);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to revoke access.');
    } finally {
      setBusy(false);
    }
  }

  return (
    <div
      className="modal-backdrop"
      onClick={onClose}
      role="dialog"
      aria-modal="true"
      aria-label="Share document"
    >
      <div className="modal-card" onClick={(e) => e.stopPropagation()} data-testid="share-modal">
        <div className="modal-header">
          <div>
            <h2>Share &ldquo;{doc.title}&rdquo;</h2>
            <p className="muted-sm">
              {isOwner
                ? 'Grant teammates Editor, Commenter, or Viewer access.'
                : 'View who has access to this shared document.'}
            </p>
          </div>
          <button type="button" className="icon-btn" onClick={onClose} aria-label="Close modal">
            <X size={18} />
          </button>
        </div>

        {isOwner && (
          <form className="share-form" onSubmit={handleSubmit}>
            <div className="share-form-row">
              <input
                type="email"
                className="text-input"
                placeholder="Enter teammate email (e.g. bob@ajaia.dev)"
                value={email}
                onChange={(e) => setEmail(e.target.value)}
                required
                data-testid="share-email-input"
              />
              <select
                className="select-input"
                value={role}
                onChange={(e) => setRole(e.target.value as ShareRole)}
                aria-label="Access role"
                data-testid="share-role-select"
              >
                <option value="editor">Editor</option>
                <option value="commenter">Commenter</option>
                <option value="viewer">Viewer</option>
              </select>
              <button
                type="submit"
                className="btn btn-primary"
                disabled={busy || !email.trim()}
                data-testid="share-submit-btn"
              >
                <UserPlus size={15} />
                <span>Share</span>
              </button>
            </div>

            {suggestedUsers.length > 0 && (
              <div className="suggested-users">
                <span className="muted-xs">Quick select:</span>
                {suggestedUsers.map((u) => (
                  <button
                    key={u.id}
                    type="button"
                    className="chip-btn"
                    onClick={() => setEmail(u.email)}
                    data-testid={`quick-select-${u.id}`}
                  >
                    <span className="dot" style={{ backgroundColor: u.avatar_color }} />
                    {u.name}
                  </button>
                ))}
              </div>
            )}
          </form>
        )}

        {error && (
          <div className="alert alert-error" role="alert">
            {error}
          </div>
        )}

        <div className="people-list">
          <h3>People with access</h3>

          <div className="person-row">
            <div className="person-info">
              <span className="avatar" style={{ backgroundColor: doc.owner.avatar_color }}>
                {initials(doc.owner.name)}
              </span>
              <div>
                <div className="person-name">
                  {doc.owner.name}{' '}
                  {doc.owner.id === currentUser.id && <span className="muted-xs">(you)</span>}
                </div>
                <div className="muted-xs">{doc.owner.email}</div>
              </div>
            </div>
            <span className="badge badge-owner">
              <Crown size={12} /> Owner
            </span>
          </div>

          {doc.shares.length === 0 ? (
            <p className="empty-inline">Only the owner can access this document right now.</p>
          ) : (
            doc.shares.map((share) => (
              <div
                key={share.user.id}
                className="person-row"
                data-testid={`share-row-${share.user.id}`}
              >
                <div className="person-info">
                  <span className="avatar" style={{ backgroundColor: share.user.avatar_color }}>
                    {initials(share.user.name)}
                  </span>
                  <div>
                    <div className="person-name">
                      {share.user.name}{' '}
                      {share.user.id === currentUser.id && <span className="muted-xs">(you)</span>}
                    </div>
                    <div className="muted-xs">{share.user.email}</div>
                  </div>
                </div>
                <div className="person-actions">
                  {isOwner ? (
                    <>
                      <select
                        className="select-input select-sm"
                        value={share.role}
                        onChange={(e) => handleRoleChange(share, e.target.value as ShareRole)}
                        disabled={busy}
                        aria-label={`Role for ${share.user.name}`}
                      >
                        <option value="editor">Editor</option>
                        <option value="commenter">Commenter</option>
                        <option value="viewer">Viewer</option>
                      </select>
                      <button
                        type="button"
                        className="icon-btn icon-btn-danger"
                        onClick={() => handleRemove(share.user.id)}
                        disabled={busy}
                        title="Revoke access"
                        aria-label={`Revoke access for ${share.user.name}`}
                        data-testid={`revoke-share-${share.user.id}`}
                      >
                        <Trash2 size={15} />
                      </button>
                    </>
                  ) : (
                    <span className={`badge badge-${share.role}`}>
                      <Shield size={12} /> {roleLabel(share.role)}
                    </span>
                  )}
                </div>
              </div>
            ))
          )}
        </div>
      </div>
    </div>
  );
}

function roleLabel(role: ShareRole): string {
  if (role === 'editor') return 'Editor';
  if (role === 'commenter') return 'Commenter';
  return 'Viewer';
}

function initials(name: string): string {
  return name
    .split(/\s+/)
    .slice(0, 2)
    .map((p) => p[0]?.toUpperCase() ?? '')
    .join('');
}
