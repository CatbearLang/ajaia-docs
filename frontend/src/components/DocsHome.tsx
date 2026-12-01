import { useState } from 'react';
import {
  FileText,
  FileUp,
  MessageSquare,
  Paperclip,
  Plus,
  Search,
  Trash2,
  Users,
} from 'lucide-react';
import { UserSwitcher } from './UserSwitcher';
import type { DocumentListResponse, DocumentSummary, User } from '../types';

interface DocsHomeProps {
  users: User[];
  currentUser: User | null;
  docsList: DocumentListResponse;
  loading: boolean;
  searchQuery: string;
  onSearchChange: (q: string) => void;
  onOpenDoc: (docId: string) => void;
  onCreateDoc: () => void;
  onOpenImport: () => void;
  onDeleteDoc: (doc: DocumentSummary) => void;
  onSwitchUser: (user: User) => void;
  onCreateUser: (name: string, email: string) => Promise<void>;
}

export function DocsHome({
  users,
  currentUser,
  docsList,
  loading,
  searchQuery,
  onSearchChange,
  onOpenDoc,
  onCreateDoc,
  onOpenImport,
  onDeleteDoc,
  onSwitchUser,
  onCreateUser,
}: DocsHomeProps) {
  const [filter, setFilter] = useState<'all' | 'owned' | 'shared'>('all');

  const showOwned = filter === 'all' || filter === 'owned';
  const showShared = filter === 'all' || filter === 'shared';

  return (
    <div className="home-shell" data-testid="docs-home">
      {/* Classic Google Docs Home Topbar */}
      <header className="home-header">
        <div className="home-brand">
          <span className="docs-logo-mark" aria-hidden="true">
            <DocsIcon />
          </span>
          <span className="home-brand-title">Ajaia Docs</span>
        </div>

        <div className="home-search-wrap">
          <Search size={18} className="home-search-icon" />
          <input
            type="search"
            className="home-search-input"
            placeholder="Search documents..."
            value={searchQuery}
            onChange={(e) => onSearchChange(e.target.value)}
            aria-label="Search documents"
            data-testid="search-docs-input"
          />
        </div>

        <div className="home-header-right">
          <button
            type="button"
            className="home-import-btn"
            onClick={onOpenImport}
            disabled={!currentUser}
            title="Upload / Import .docx, .md, or .txt (Ctrl+O)"
            data-testid="home-header-import-btn"
          >
            <FileUp size={16} />
            <span>Import</span>
            <kbd className="kbd-hint">Ctrl+O</kbd>
          </button>
          {currentUser && (
            <UserSwitcher
              users={users}
              currentUser={currentUser}
              onSwitchUser={onSwitchUser}
              onCreateUser={onCreateUser}
            />
          )}
        </div>
      </header>

      {/* Start a new document gallery band (classic Google Docs #f1f3f4 ribbon) */}
      <section className="template-band" aria-label="Start a new document">
        <div className="home-container">
          <div className="template-band-title">Start a new document</div>
          <div className="template-grid">
            <button
              type="button"
              className="template-card"
              onClick={onCreateDoc}
              disabled={!currentUser}
              data-testid="new-doc-btn"
            >
              <div className="template-preview template-blank">
                <span className="gdocs-plus" aria-hidden="true">
                  <Plus size={38} strokeWidth={2.4} />
                </span>
              </div>
              <div className="template-label">Blank document</div>
              <div className="template-sub">Start from scratch</div>
            </button>

            <button
              type="button"
              className="template-card template-card-import"
              onClick={onOpenImport}
              disabled={!currentUser}
              data-testid="import-doc-btn"
            >
              <div className="template-preview template-import">
                <FileUp size={32} className="import-preview-icon" />
                <span className="import-preview-ext">.docx · .md · .txt</span>
              </div>
              <div className="template-label">Upload / Import file</div>
              <div className="template-sub">Click, press Ctrl+O, or drag &amp; drop</div>
            </button>
          </div>
        </div>
      </section>

      {/* Document Lists: Owned vs Shared with Me */}
      <main className="home-main">
        <div className="home-container">
          <div className="home-filter-bar">
            <div className="home-filter-tabs" role="tablist">
              <button
                type="button"
                role="tab"
                aria-selected={filter === 'all'}
                className={`home-tab ${filter === 'all' ? 'active' : ''}`}
                onClick={() => setFilter('all')}
              >
                All ({docsList.owned.length + docsList.shared.length})
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={filter === 'owned'}
                className={`home-tab ${filter === 'owned' ? 'active' : ''}`}
                onClick={() => setFilter('owned')}
              >
                Owned by me ({docsList.owned.length})
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={filter === 'shared'}
                className={`home-tab ${filter === 'shared' ? 'active' : ''}`}
                onClick={() => setFilter('shared')}
              >
                Shared with me ({docsList.shared.length})
              </button>
            </div>
            <span className="muted-xs">Rust · redb ACID engine</span>
          </div>

          {loading ? (
            <div className="home-empty">Loading documents...</div>
          ) : (
            <>
              {showOwned && (
                <section className="home-doc-section" data-testid="owned-docs-section">
                  <div className="home-section-header">
                    <h2>My Documents</h2>
                    <span className="count-pill">{docsList.owned.length}</span>
                  </div>
                  {docsList.owned.length === 0 ? (
                    <div className="home-empty-card">
                      No owned documents yet. Click <strong>Blank document</strong> or{' '}
                      <strong>Import document</strong> above.
                    </div>
                  ) : (
                    <div className="doc-cards-grid">
                      {docsList.owned.map((doc) => (
                        <DocPreviewCard
                          key={doc.id}
                          doc={doc}
                          onOpen={() => onOpenDoc(doc.id)}
                          onDelete={() => onDeleteDoc(doc)}
                        />
                      ))}
                    </div>
                  )}
                </section>
              )}

              {showShared && (
                <section className="home-doc-section" data-testid="shared-docs-section">
                  <div className="home-section-header">
                    <h2>Shared with Me</h2>
                    <span className="count-pill">{docsList.shared.length}</span>
                  </div>
                  {docsList.shared.length === 0 ? (
                    <div className="home-empty-card">
                      No documents shared with you yet. Switch accounts in the top-right to test
                      sharing flows.
                    </div>
                  ) : (
                    <div className="doc-cards-grid">
                      {docsList.shared.map((doc) => (
                        <DocPreviewCard
                          key={doc.id}
                          doc={doc}
                          onOpen={() => onOpenDoc(doc.id)}
                        />
                      ))}
                    </div>
                  )}
                </section>
              )}
            </>
          )}
        </div>
      </main>
    </div>
  );
}

function DocPreviewCard({
  doc,
  onOpen,
  onDelete,
}: {
  doc: DocumentSummary;
  onOpen: () => void;
  onDelete?: () => void;
}) {
  return (
    <div
      className="doc-card"
      role="button"
      tabIndex={0}
      onClick={onOpen}
      onKeyDown={(e) => {
        if (e.key === 'Enter' || e.key === ' ') {
          e.preventDefault();
          onOpen();
        }
      }}
      data-testid={`doc-item-${doc.id}`}
    >
      <div className="doc-card-thumb">
        <div className="doc-card-thumb-title">{doc.title}</div>
        <p className="doc-card-thumb-excerpt">
          {doc.excerpt || 'Empty document — click to start writing.'}
        </p>
      </div>

      <div className="doc-card-footer">
        <div className="doc-card-title-row">
          <FileText size={16} className="doc-blue-icon" />
          <span className="doc-card-title" title={doc.title}>
            {doc.title}
          </span>
          {onDelete && (
            <button
              type="button"
              className="icon-btn icon-btn-xs icon-btn-danger doc-card-del"
              onClick={(e) => {
                e.stopPropagation();
                onDelete();
              }}
              title="Delete document"
              aria-label={`Delete ${doc.title}`}
            >
              <Trash2 size={13} />
            </button>
          )}
        </div>

        <div className="doc-card-meta-row">
          <span className="doc-card-sub">
            {doc.access_level === 'owner'
              ? `${doc.stats.word_count} words · ${formatShortDate(doc.updated_at)}`
              : `By ${doc.owner.name}`}
          </span>

          <div className="doc-card-badges">
            {doc.open_comments_count > 0 && (
              <span className="mini-stat" title={`${doc.open_comments_count} open comments`}>
                <MessageSquare size={11} /> {doc.open_comments_count}
              </span>
            )}
            {doc.attachments_count > 0 && (
              <span className="mini-stat" title={`${doc.attachments_count} attachments`}>
                <Paperclip size={11} /> {doc.attachments_count}
              </span>
            )}
            {doc.access_level === 'owner' ? (
              doc.shared_count > 0 ? (
                <span className="mini-badge mini-shared" title={`Shared with ${doc.shared_count}`}>
                  <Users size={10} /> {doc.shared_count}
                </span>
              ) : null
            ) : (
              <span className={`mini-badge mini-${doc.access_level}`}>
                {doc.access_level === 'editor'
                  ? 'Editor'
                  : doc.access_level === 'commenter'
                    ? 'Commenter'
                    : 'Viewer'}
              </span>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}

export function DocsIcon() {
  return (
    <svg width="24" height="24" viewBox="0 0 24 24" fill="none">
      <path
        d="M6 2h8l6 6v12a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2Z"
        fill="#2684fc"
      />
      <path d="M14 2l6 6h-4a2 2 0 0 1-2-2V2Z" fill="#0066da" />
      <path
        d="M7.5 11.5h9M7.5 14.5h9M7.5 17.5h6"
        stroke="#ffffff"
        strokeWidth="1.6"
        strokeLinecap="round"
      />
    </svg>
  );
}

function formatShortDate(iso: string): string {
  try {
    return new Date(iso).toLocaleDateString(undefined, { month: 'short', day: 'numeric' });
  } catch {
    return '';
  }
}
