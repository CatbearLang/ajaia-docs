import { useEffect, useRef, useState } from 'react';
import { Check, ChevronDown, UserPlus } from 'lucide-react';
import type { User } from '../types';

interface UserSwitcherProps {
  users: User[];
  currentUser: User;
  onSwitchUser: (user: User) => void;
  onCreateUser: (name: string, email: string) => Promise<void>;
}

export function UserSwitcher({
  users,
  currentUser,
  onSwitchUser,
  onCreateUser,
}: UserSwitcherProps) {
  const [open, setOpen] = useState(false);
  const [creating, setCreating] = useState(false);
  const [name, setName] = useState('');
  const [email, setEmail] = useState('');
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const menuRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    function handleOutside(e: MouseEvent) {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) {
        setOpen(false);
        setCreating(false);
      }
    }
    document.addEventListener('mousedown', handleOutside);
    return () => document.removeEventListener('mousedown', handleOutside);
  }, []);

  async function handleCreate(e: React.FormEvent) {
    e.preventDefault();
    setError(null);
    setBusy(true);
    try {
      await onCreateUser(name.trim(), email.trim());
      setName('');
      setEmail('');
      setCreating(false);
      setOpen(false);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Could not create user.');
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="user-switcher" ref={menuRef}>
      <button
        type="button"
        className="user-trigger"
        onClick={() => setOpen((v) => !v)}
        aria-expanded={open}
        data-testid="user-switcher-trigger"
      >
        <span className="avatar avatar-sm" style={{ backgroundColor: currentUser.avatar_color }}>
          {initials(currentUser.name)}
        </span>
        <span className="user-trigger-text">
          <span className="user-trigger-name">{currentUser.name}</span>
          <span className="user-trigger-email">{currentUser.email}</span>
        </span>
        <ChevronDown size={14} className="muted-icon" />
      </button>

      {open && (
        <div className="dropdown-menu user-menu" data-testid="user-switcher-menu">
          <div className="dropdown-label">Switch active account (demo)</div>
          {users.map((u) => (
            <button
              key={u.id}
              type="button"
              className={`dropdown-item ${u.id === currentUser.id ? 'selected' : ''}`}
              onClick={() => {
                onSwitchUser(u);
                setOpen(false);
              }}
              data-testid={`switch-user-${u.id}`}
            >
              <span className="avatar avatar-sm" style={{ backgroundColor: u.avatar_color }}>
                {initials(u.name)}
              </span>
              <span className="dropdown-item-text">
                <span>{u.name}</span>
                <span className="muted-xs">{u.email}</span>
              </span>
              {u.id === currentUser.id && <Check size={14} className="accent-icon" />}
            </button>
          ))}

          <div className="dropdown-sep" />

          {!creating ? (
            <button
              type="button"
              className="dropdown-item dropdown-action"
              onClick={() => setCreating(true)}
              data-testid="open-create-user-btn"
            >
              <UserPlus size={14} />
              <span>Create new account</span>
            </button>
          ) : (
            <form className="create-user-form" onSubmit={handleCreate}>
              <input
                type="text"
                className="text-input input-sm"
                placeholder="Full name"
                value={name}
                onChange={(e) => setName(e.target.value)}
                required
                data-testid="new-user-name"
              />
              <input
                type="email"
                className="text-input input-sm"
                placeholder="email@ajaia.dev"
                value={email}
                onChange={(e) => setEmail(e.target.value)}
                required
                data-testid="new-user-email"
              />
              {error && <div className="form-error-xs">{error}</div>}
              <div className="create-user-actions">
                <button
                  type="button"
                  className="btn btn-ghost btn-xs"
                  onClick={() => setCreating(false)}
                >
                  Cancel
                </button>
                <button
                  type="submit"
                  className="btn btn-primary btn-xs"
                  disabled={busy}
                  data-testid="create-user-submit"
                >
                  {busy ? 'Creating...' : 'Create & Switch'}
                </button>
              </div>
            </form>
          )}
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
