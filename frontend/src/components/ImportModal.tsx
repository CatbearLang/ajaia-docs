import { useRef, useState } from 'react';
import { FileText, Upload, X } from 'lucide-react';

interface ImportModalProps {
  currentDocTitle: string | null;
  canInsertIntoCurrent: boolean;
  defaultMode: 'new' | 'append';
  onClose: () => void;
  onImport: (file: File, mode: 'new' | 'append') => Promise<void>;
}

export function ImportModal({
  currentDocTitle,
  canInsertIntoCurrent,
  defaultMode,
  onClose,
  onImport,
}: ImportModalProps) {
  const [mode, setMode] = useState<'new' | 'append'>(
    defaultMode === 'append' && canInsertIntoCurrent ? 'append' : 'new'
  );
  const [selectedFile, setSelectedFile] = useState<File | null>(null);
  const [dragging, setDragging] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const inputRef = useRef<HTMLInputElement>(null);

  function handleFilePick(file: File | null) {
    setError(null);
    if (!file) return;
    const lower = file.name.toLowerCase();
    if (!lower.endsWith('.txt') && !lower.endsWith('.md') && !lower.endsWith('.markdown') && !lower.endsWith('.docx')) {
      setError('Unsupported file type. Please choose a .txt, .md, or .docx file.');
      setSelectedFile(null);
      return;
    }
    if (file.size > 15 * 1024 * 1024) {
      setError('File exceeds the 15 MB limit.');
      setSelectedFile(null);
      return;
    }
    setSelectedFile(file);
  }

  async function handleSubmit(e: React.FormEvent) {
    e.preventDefault();
    if (!selectedFile) return;
    setError(null);
    setBusy(true);
    try {
      await onImport(selectedFile, mode);
      onClose();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to import file.');
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="modal-backdrop" onClick={onClose} role="dialog" aria-modal="true" aria-label="Import document">
      <div className="modal-card" onClick={(e) => e.stopPropagation()} data-testid="import-modal">
        <div className="modal-header">
          <div>
            <h2>Import File into Editor</h2>
            <p className="muted-sm">
              Parsed natively by the Rust backend into clean, editable rich text.
            </p>
          </div>
          <button type="button" className="icon-btn" onClick={onClose} aria-label="Close modal">
            <X size={18} />
          </button>
        </div>

        <form onSubmit={handleSubmit}>
          <div className="mode-toggle">
            <button
              type="button"
              className={`mode-btn ${mode === 'new' ? 'active' : ''}`}
              onClick={() => setMode('new')}
              data-testid="import-mode-new"
            >
              Create new document
            </button>
            <button
              type="button"
              className={`mode-btn ${mode === 'append' ? 'active' : ''}`}
              onClick={() => setMode('append')}
              disabled={!canInsertIntoCurrent}
              title={!canInsertIntoCurrent ? 'Open an editable document first' : undefined}
              data-testid="import-mode-append"
            >
              Insert into &ldquo;{currentDocTitle ?? 'current doc'}&rdquo;
            </button>
          </div>

          <div
            className={`dropzone ${dragging ? 'dragging' : ''}`}
            onDragOver={(e) => {
              e.preventDefault();
              setDragging(true);
            }}
            onDragLeave={() => setDragging(false)}
            onDrop={(e) => {
              e.preventDefault();
              setDragging(false);
              handleFilePick(e.dataTransfer.files?.[0] ?? null);
            }}
            onClick={() => inputRef.current?.click()}
          >
            <input
              ref={inputRef}
              type="file"
              accept=".txt,.md,.markdown,.docx"
              className="sr-only"
              onChange={(e) => handleFilePick(e.target.files?.[0] ?? null)}
              data-testid="import-file-input"
            />
            {selectedFile ? (
              <div className="selected-file">
                <FileText size={28} className="accent-icon" />
                <div className="selected-file-name">{selectedFile.name}</div>
                <div className="muted-xs">{formatBytes(selectedFile.size)}</div>
              </div>
            ) : (
              <>
                <Upload size={28} className="muted-icon" />
                <div className="dropzone-title">Drop a file here, or click to browse</div>
                <div className="muted-xs">
                  Supported formats: <strong>.docx</strong> (headers, footers, tables, images,
                  equations), <strong>.md</strong>, <strong>.txt</strong> (max 15 MB)
                </div>
              </>
            )}
          </div>

          {error && (
            <div className="alert alert-error" role="alert" data-testid="import-error">
              {error}
            </div>
          )}

          <div className="modal-footer">
            <button type="button" className="btn btn-ghost" onClick={onClose}>
              Cancel
            </button>
            <button
              type="submit"
              className="btn btn-primary"
              disabled={busy || !selectedFile}
              data-testid="import-submit-btn"
            >
              {busy ? 'Importing...' : mode === 'new' ? 'Import as New Doc' : 'Insert into Draft'}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}
