import { useCallback, useEffect, useRef, useState } from 'react';
import { EditorContent, useEditor } from '@tiptap/react';
import StarterKit from '@tiptap/starter-kit';
import Underline from '@tiptap/extension-underline';
import Placeholder from '@tiptap/extension-placeholder';
import CharacterCount from '@tiptap/extension-character-count';
import TextAlign from '@tiptap/extension-text-align';
import TextStyle from '@tiptap/extension-text-style';
import Color from '@tiptap/extension-color';
import FontFamily from '@tiptap/extension-font-family';
import Superscript from '@tiptap/extension-superscript';
import Subscript from '@tiptap/extension-subscript';
import Link from '@tiptap/extension-link';
import TableRow from '@tiptap/extension-table-row';
import {
  CheckCircle2,
  Clock,
  Download,
  FilePlus2,
  FileUp,
  Loader2,
  Lock,
  MessageSquare,
  MessageSquarePlus,
  MessageSquareText,
  PanelTop,
  Paperclip,
  Printer,
  Save,
  SeparatorHorizontal,
  Share2,
  Table as TableIcon,
  Trash2,
} from 'lucide-react';
import { api } from './api';
import { DocsHome, DocsIcon } from './components/DocsHome';
import { EditorToolbar } from './components/EditorToolbar';
import { ImportModal } from './components/ImportModal';
import { PageRegionEditor } from './components/PageRegionEditor';
import { ShareModal } from './components/ShareModal';
import { SidePanel, type SidePanelTab } from './components/SidePanel';
import { UserSwitcher } from './components/UserSwitcher';
import {
  CommentHighlightExtension,
  commentHighlightPluginKey,
} from './extensions/commentHighlight';
import {
  DocxImage,
  DocxLayoutExtension,
  DocxTable,
  DocxTableCell,
  DocxTableHeader,
} from './extensions/docxCompat';
import { FontSize } from './extensions/fontSize';
import { TabIndentExtension } from './extensions/tabIndent';
import type {
  DocumentDetail,
  DocumentListResponse,
  PresenceUser,
  RevisionRecord,
  ShareRole,
  User,
  WsServerEvent,
} from './types';

type SaveState = 'saved' | 'saving' | 'dirty' | 'error';

interface Toast {
  id: number;
  message: string;
  tone: 'info' | 'success' | 'error';
}

const STORAGE_USER_KEY = 'ajaia_docs_active_user_id';

function hasMeaningfulHtml(html: string): boolean {
  if (!html) return false;
  return html.includes('<img') || html.replace(/<[^>]+>/g, '').trim().length > 0;
}

function readDocIdFromUrl(): string | null {
  const params = new URLSearchParams(window.location.search);
  const id = params.get('doc')?.trim();
  return id || null;
}

function setUrlDocId(docId: string | null) {
  const url = new URL(window.location.href);
  if (docId) {
    url.searchParams.set('doc', docId);
  } else {
    url.searchParams.delete('doc');
  }
  if (url.toString() !== window.location.href) {
    window.history.pushState({ docId }, '', url.toString());
  }
}

export function App() {
  const [users, setUsers] = useState<User[]>([]);
  const [currentUser, setCurrentUser] = useState<User | null>(null);
  const [docsList, setDocsList] = useState<DocumentListResponse>({ owned: [], shared: [] });
  const [searchQuery, setSearchQuery] = useState('');
  const [activeDoc, setActiveDoc] = useState<DocumentDetail | null>(null);
  const [titleInput, setTitleInput] = useState('');
  const [headerHtml, setHeaderHtml] = useState('');
  const [footerHtml, setFooterHtml] = useState('');
  const [showHeaderFooter, setShowHeaderFooter] = useState(false);

  const [saveState, setSaveState] = useState<SaveState>('saved');
  const [loadingDocs, setLoadingDocs] = useState(true);
  const [loadingDoc, setLoadingDoc] = useState(false);

  const [shareOpen, setShareOpen] = useState(false);
  const [importModal, setImportModal] = useState<{ open: boolean; mode: 'new' | 'append' }>({
    open: false,
    mode: 'new',
  });
  const [openMenu, setOpenMenu] = useState<'file' | 'insert' | null>(null);
  const [sidePanel, setSidePanel] = useState<SidePanelTab | null>(null);
  const [revisions, setRevisions] = useState<RevisionRecord[]>([]);
  const [loadingRevisions, setLoadingRevisions] = useState(false);
  const [presence, setPresence] = useState<PresenceUser[]>([]);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [globalDragging, setGlobalDragging] = useState(false);

  // Comments state
  const [activeCommentId, setActiveCommentId] = useState<string | null>(null);
  const [draftQuote, setDraftQuote] = useState('');
  const [composerOpen, setComposerOpen] = useState(false);

  // Refs to avoid stale closures and prevent false-dirty or dropped edits
  const activeDocRef = useRef<DocumentDetail | null>(null);
  const currentUserRef = useRef<User | null>(null);
  const titleRef = useRef('');
  const headerHtmlRef = useRef('');
  const footerHtmlRef = useRef('');
  const suppressEditorUpdateRef = useRef(false);
  const lastSavedHtmlRef = useRef('');
  const lastSavedTitleRef = useRef('');
  const isDirtyRef = useRef(false);
  const autosaveTimerRef = useRef<number | null>(null);
  const toastSeqRef = useRef(1);
  const menuBarRef = useRef<HTMLDivElement>(null);

  activeDocRef.current = activeDoc;
  currentUserRef.current = currentUser;
  titleRef.current = titleInput;
  headerHtmlRef.current = headerHtml;
  footerHtmlRef.current = footerHtml;

  const pushToast = useCallback((message: string, tone: Toast['tone'] = 'info') => {
    const id = toastSeqRef.current++;
    setToasts((prev) => [...prev, { id, message, tone }]);
    window.setTimeout(() => {
      setToasts((prev) => prev.filter((t) => t.id !== id));
    }, 3600);
  }, []);

  const canEdit = activeDoc
    ? activeDoc.access_level === 'owner' || activeDoc.access_level === 'editor'
    : false;
  const canComment = activeDoc ? activeDoc.access_level !== 'viewer' : false;
  const isOwner = activeDoc ? activeDoc.access_level === 'owner' : false;

  const refreshDocList = useCallback(
    async (userId: string, q?: string) => {
      try {
        const list = await api.listDocuments(userId, q);
        setDocsList(list);
        return list;
      } catch (err) {
        pushToast(err instanceof Error ? err.message : 'Failed to load documents.', 'error');
        return null;
      }
    },
    [pushToast]
  );

  const handleAnchorClick = useCallback((commentId: string) => {
    setActiveCommentId(commentId);
    setSidePanel('comments');
  }, []);

  const scheduleAutosave = useCallback(() => {
    isDirtyRef.current = true;
    setSaveState('dirty');
    if (autosaveTimerRef.current) {
      window.clearTimeout(autosaveTimerRef.current);
    }
    autosaveTimerRef.current = window.setTimeout(() => {
      void saveCurrentDocRef.current(false);
    }, 900);
  }, []);

  const editor = useEditor({
    extensions: [
      StarterKit.configure({
        heading: { levels: [1, 2, 3, 4] },
      }),
      Underline,
      TextStyle,
      FontSize,
      Color,
      FontFamily,
      Superscript,
      Subscript,
      Link.configure({
        openOnClick: true,
        autolink: true,
        HTMLAttributes: { target: '_blank', rel: 'noopener noreferrer' },
      }),
      TextAlign.configure({
        types: ['heading', 'paragraph'],
      }),
      DocxTable.configure({
        resizable: false,
      }),
      TableRow,
      DocxTableHeader,
      DocxTableCell,
      DocxImage.configure({
        allowBase64: true,
        inline: true,
      }),
      DocxLayoutExtension,
      TabIndentExtension,
      Placeholder.configure({
        placeholder: 'Start typing, press Tab to indent, or import a .docx / .md / .txt file...',
      }),
      CharacterCount,
      CommentHighlightExtension.configure({
        onSelectComment: handleAnchorClick,
      }),
    ],
    content: '<p></p>',
    editable: false,
    onUpdate: ({ editor: ed }) => {
      if (suppressEditorUpdateRef.current) return;
      const doc = activeDocRef.current;
      if (!doc || (doc.access_level !== 'owner' && doc.access_level !== 'editor')) return;

      const currentHtml = ed.getHTML();
      if (
        currentHtml === lastSavedHtmlRef.current &&
        titleRef.current.trim() === lastSavedTitleRef.current
      ) {
        return;
      }
      scheduleAutosave();
    },
  });

  const saveCurrentDoc = useCallback(
    async (createRevision: boolean) => {
      const doc = activeDocRef.current;
      const user = currentUserRef.current;
      if (
        !doc ||
        !user ||
        !editor ||
        (doc.access_level !== 'owner' && doc.access_level !== 'editor')
      ) {
        return;
      }

      if (autosaveTimerRef.current) {
        window.clearTimeout(autosaveTimerRef.current);
        autosaveTimerRef.current = null;
      }

      const nextTitle = titleRef.current.trim() || 'Untitled Document';
      const nextHtml = editor.getHTML();

      setSaveState('saving');
      try {
        const updated = await api.updateDocument(user.id, doc.id, {
          title: nextTitle,
          header_html: headerHtmlRef.current,
          content_html: nextHtml,
          footer_html: footerHtmlRef.current,
          create_revision: createRevision,
        });
        lastSavedHtmlRef.current = editor.getHTML();
        lastSavedTitleRef.current = updated.title;
        isDirtyRef.current = false;
        setActiveDoc(updated);
        setTitleInput(updated.title);
        setSaveState('saved');
        await refreshDocList(user.id, searchQuery);
        if (createRevision) {
          pushToast(`Saved snapshot v${updated.version}`, 'success');
        }
      } catch (err) {
        setSaveState('error');
        pushToast(err instanceof Error ? err.message : 'Failed to save document.', 'error');
      }
    },
    [editor, pushToast, refreshDocList, searchQuery]
  );

  const saveCurrentDocRef = useRef(saveCurrentDoc);
  saveCurrentDocRef.current = saveCurrentDoc;

  const flushPendingChanges = useCallback(async () => {
    if (isDirtyRef.current || autosaveTimerRef.current !== null) {
      await saveCurrentDoc(false);
    }
  }, [saveCurrentDoc]);

  const applyDocumentToEditor = useCallback(
    (detail: DocumentDetail, pushUrl = true) => {
      setActiveDoc(detail);
      setTitleInput(detail.title);
      setHeaderHtml(detail.header_html || '');
      setFooterHtml(detail.footer_html || '');
      setShowHeaderFooter(
        hasMeaningfulHtml(detail.header_html) || hasMeaningfulHtml(detail.footer_html)
      );
      lastSavedTitleRef.current = detail.title;
      isDirtyRef.current = false;
      setSaveState('saved');
      if (pushUrl) {
        setUrlDocId(detail.id);
      }
      if (editor) {
        suppressEditorUpdateRef.current = true;
        editor.commands.setContent(detail.content_html || '<p></p>', false);
        editor.setEditable(detail.access_level === 'owner' || detail.access_level === 'editor');
        lastSavedHtmlRef.current = editor.getHTML();
        suppressEditorUpdateRef.current = false;
      }
    },
    [editor]
  );

  const openDocument = useCallback(
    async (userId: string, docId: string, skipFlush = false, pushUrl = true) => {
      if (!skipFlush && activeDocRef.current && activeDocRef.current.id !== docId) {
        await flushPendingChanges();
      }
      if (autosaveTimerRef.current) {
        window.clearTimeout(autosaveTimerRef.current);
        autosaveTimerRef.current = null;
      }
      setLoadingDoc(true);
      setActiveCommentId(null);
      setDraftQuote('');
      setComposerOpen(false);
      setOpenMenu(null);
      try {
        const detail = await api.getDocument(userId, docId);
        applyDocumentToEditor(detail, pushUrl);
      } catch (err) {
        pushToast(err instanceof Error ? err.message : 'Could not open document.', 'error');
        setActiveDoc(null);
        setUrlDocId(null);
      } finally {
        setLoadingDoc(false);
      }
    },
    [applyDocumentToEditor, flushPendingChanges, pushToast]
  );

  const goHome = useCallback(async () => {
    await flushPendingChanges();
    setActiveDoc(null);
    setTitleInput('');
    setHeaderHtml('');
    setFooterHtml('');
    setSidePanel(null);
    setActiveCommentId(null);
    setComposerOpen(false);
    setOpenMenu(null);
    setPresence([]);
    setUrlDocId(null);
    if (currentUserRef.current) {
      await refreshDocList(currentUserRef.current.id, searchQuery);
    }
  }, [flushPendingChanges, refreshDocList, searchQuery]);

  // Sync editor content once Tiptap finishes initializing if activeDoc arrived first
  useEffect(() => {
    if (!editor || !activeDoc) return;
    suppressEditorUpdateRef.current = true;
    editor.setEditable(activeDoc.access_level === 'owner' || activeDoc.access_level === 'editor');
    if (!isDirtyRef.current) {
      editor.commands.setContent(activeDoc.content_html || '<p></p>', false);
      lastSavedHtmlRef.current = editor.getHTML();
      lastSavedTitleRef.current = activeDoc.title;
      setSaveState('saved');
    }
    suppressEditorUpdateRef.current = false;
  }, [editor, activeDoc?.id, activeDoc?.access_level]);

  // Push live comment highlight decorations into ProseMirror without mutating doc HTML
  useEffect(() => {
    if (!editor || !editor.view) return;
    const comments = activeDoc?.comments ?? [];
    const tr = editor.state.tr.setMeta(commentHighlightPluginKey, {
      comments,
      activeCommentId,
    });
    editor.view.dispatch(tr);
  }, [editor, activeDoc?.id, activeDoc?.comments, activeCommentId]);

  // Initial bootstrap: load users & select initial active user
  useEffect(() => {
    let cancelled = false;
    (async () => {
      try {
        const fetchedUsers = await api.listUsers();
        if (cancelled) return;
        setUsers(fetchedUsers);
        const savedUserId = window.localStorage.getItem(STORAGE_USER_KEY);
        const chosen = fetchedUsers.find((u) => u.id === savedUserId) ?? fetchedUsers[0] ?? null;
        setCurrentUser(chosen);
      } catch (err) {
        pushToast(
          err instanceof Error ? err.message : 'Failed to connect to Rust backend.',
          'error'
        );
        setLoadingDocs(false);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [pushToast]);

  // Load document list whenever active user or search changes; honor `?doc=<id>` URL param
  useEffect(() => {
    if (!currentUser) return;
    let cancelled = false;
    setLoadingDocs(true);
    const timer = window.setTimeout(
      async () => {
        const list = await refreshDocList(currentUser.id, searchQuery);
        if (cancelled) return;
        setLoadingDocs(false);
        if (!list) return;

        const urlDocId = readDocIdFromUrl();
        const allDocs = [...list.owned, ...list.shared];

        if (urlDocId && allDocs.some((d) => d.id === urlDocId)) {
          if (
            activeDocRef.current?.id !== urlDocId ||
            activeDocRef.current?.access_level !==
              allDocs.find((d) => d.id === urlDocId)?.access_level
          ) {
            await openDocument(currentUser.id, urlDocId, true, false);
          }
        } else if (urlDocId) {
          // User doesn't have access to URL doc -> return cleanly to Home Dashboard
          setActiveDoc(null);
          setUrlDocId(null);
        }
      },
      searchQuery ? 180 : 0
    );

    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [currentUser?.id, searchQuery]);

  // Handle browser Back / Forward navigation between Home and Editor
  useEffect(() => {
    function onPopState() {
      const user = currentUserRef.current;
      if (!user) return;
      const docId = readDocIdFromUrl();
      if (docId) {
        void openDocument(user.id, docId, false, false);
      } else {
        setActiveDoc(null);
        setSidePanel(null);
        setPresence([]);
      }
    }
    window.addEventListener('popstate', onPopState);
    return () => window.removeEventListener('popstate', onPopState);
  }, [openDocument]);

  // Real-time WebSocket connection for live presence, edits, comments, and revocation
  useEffect(() => {
    if (!currentUser || !activeDoc?.id) {
      setPresence([]);
      return;
    }

    const docId = activeDoc.id;
    const ws = new WebSocket(api.wsUrl(currentUser.id, docId));

    ws.onmessage = (event) => {
      try {
        const msg = JSON.parse(event.data) as WsServerEvent;
        if (msg.type === 'presence') {
          setPresence(msg.users);
        } else if (msg.type === 'doc_updated') {
          if (msg.updated_by === currentUserRef.current?.id) return;
          setActiveDoc((prev) =>
            prev && prev.id === msg.doc_id
              ? {
                  ...prev,
                  title: msg.title,
                  header_html: msg.header_html,
                  content_html: msg.content_html,
                  footer_html: msg.footer_html,
                  version: msg.version,
                  updated_at: msg.updated_at,
                  updated_by_name: msg.updated_by_name,
                }
              : prev
          );
          setTitleInput(msg.title);
          setHeaderHtml(msg.header_html || '');
          setFooterHtml(msg.footer_html || '');
          if (msg.header_html || msg.footer_html) {
            setShowHeaderFooter(true);
          }
          lastSavedTitleRef.current = msg.title;
          if (editor) {
            suppressEditorUpdateRef.current = true;
            editor.commands.setContent(msg.content_html || '<p></p>', false);
            lastSavedHtmlRef.current = editor.getHTML();
            suppressEditorUpdateRef.current = false;
          }
          isDirtyRef.current = false;
          setSaveState('saved');
          pushToast(`${msg.updated_by_name} updated this document`, 'info');
          if (currentUserRef.current) {
            void refreshDocList(currentUserRef.current.id, searchQuery);
          }
        } else if (msg.type === 'comments_updated') {
          const user = currentUserRef.current;
          if (!user) return;
          api
            .listComments(user.id, msg.doc_id)
            .then((freshComments) => {
              setActiveDoc((prev) =>
                prev && prev.id === msg.doc_id ? { ...prev, comments: freshComments } : prev
              );
              void refreshDocList(user.id, searchQuery);
            })
            .catch(() => {});
          if (msg.actor_id !== user.id) {
            pushToast(`${msg.actor_name} updated comments`, 'info');
          }
        } else if (msg.type === 'share_updated') {
          const user = currentUserRef.current;
          if (user && msg.target_user_id === user.id) {
            pushToast(`Your access level was updated to ${msg.role}`, 'info');
            void openDocument(user.id, msg.doc_id, true, false);
            void refreshDocList(user.id, searchQuery);
          }
        } else if (msg.type === 'access_revoked') {
          const user = currentUserRef.current;
          if (user && msg.target_user_id === user.id) {
            pushToast('Your access to this document was revoked by its owner.', 'error');
            setActiveDoc(null);
            setTitleInput('');
            setSidePanel(null);
            setPresence([]);
            setUrlDocId(null);
            void refreshDocList(user.id, searchQuery);
          }
        } else if (msg.type === 'doc_deleted') {
          pushToast('This document was deleted by its owner.', 'info');
          setActiveDoc(null);
          setTitleInput('');
          setSidePanel(null);
          setUrlDocId(null);
          if (currentUserRef.current) {
            void refreshDocList(currentUserRef.current.id, searchQuery);
          }
        }
      } catch {
        // ignore malformed frames
      }
    };

    return () => {
      ws.close();
    };
  }, [currentUser?.id, activeDoc?.id, editor]);

  const getSelectedEditorText = useCallback((): string => {
    if (editor) {
      const { from, to } = editor.state.selection;
      if (to > from) {
        const text = editor.state.doc.textBetween(from, to, ' ').trim();
        if (text) return text.slice(0, 240);
      }
    }
    const domSel = window.getSelection()?.toString().trim() ?? '';
    return domSel.slice(0, 240);
  }, [editor]);

  const handleStartComment = useCallback(() => {
    if (!activeDocRef.current || activeDocRef.current.access_level === 'viewer') return;
    const selected = getSelectedEditorText();
    setDraftQuote(selected);
    setComposerOpen(true);
    setSidePanel('comments');
  }, [getSelectedEditorText]);

  // Global keyboard shortcuts: Ctrl+S (save snapshot), Ctrl+O (Import file), Ctrl+Alt+M (Add Comment)
  useEffect(() => {
    function onKeyDown(e: KeyboardEvent) {
      if ((e.ctrlKey || e.metaKey) && !e.altKey && e.key.toLowerCase() === 's') {
        e.preventDefault();
        void saveCurrentDoc(true);
      } else if ((e.ctrlKey || e.metaKey) && !e.altKey && e.key.toLowerCase() === 'o') {
        e.preventDefault();
        setOpenMenu(null);
        setImportModal({ open: true, mode: 'new' });
      } else if ((e.ctrlKey || e.metaKey) && e.altKey && e.key.toLowerCase() === 'm') {
        e.preventDefault();
        handleStartComment();
      }
    }
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [saveCurrentDoc, handleStartComment]);

  // Global drag-and-drop import anywhere in Home or Editor
  const handleImportRef = useRef<(file: File, mode: 'new' | 'append') => Promise<void>>(
    async () => {}
  );
  useEffect(() => {
    let dragDepth = 0;

    function hasFiles(e: DragEvent): boolean {
      return Boolean(e.dataTransfer && Array.from(e.dataTransfer.types).includes('Files'));
    }

    function onDragEnter(e: DragEvent) {
      if (!hasFiles(e)) return;
      e.preventDefault();
      dragDepth += 1;
      setGlobalDragging(true);
    }

    function onDragOver(e: DragEvent) {
      if (!hasFiles(e)) return;
      e.preventDefault();
    }

    function onDragLeave(e: DragEvent) {
      if (!hasFiles(e)) return;
      dragDepth = Math.max(0, dragDepth - 1);
      if (dragDepth === 0) {
        setGlobalDragging(false);
      }
    }

    function onDrop(e: DragEvent) {
      if (!hasFiles(e)) return;
      e.preventDefault();
      dragDepth = 0;
      setGlobalDragging(false);
      // Let modal dropzone handle drops if ImportModal is open
      if (importModal.open) return;
      const file = e.dataTransfer?.files?.[0];
      if (!file) return;
      const lower = file.name.toLowerCase();
      if (
        !lower.endsWith('.docx') &&
        !lower.endsWith('.md') &&
        !lower.endsWith('.markdown') &&
        !lower.endsWith('.txt')
      ) {
        pushToast('Unsupported file type. Drop a .docx, .md, or .txt file.', 'error');
        return;
      }
      handleImportRef.current(file, 'new').catch((err) => {
        pushToast(err instanceof Error ? err.message : 'Failed to import file.', 'error');
      });
    }

    window.addEventListener('dragenter', onDragEnter);
    window.addEventListener('dragover', onDragOver);
    window.addEventListener('dragleave', onDragLeave);
    window.addEventListener('drop', onDrop);
    return () => {
      window.removeEventListener('dragenter', onDragEnter);
      window.removeEventListener('dragover', onDragOver);
      window.removeEventListener('dragleave', onDragLeave);
      window.removeEventListener('drop', onDrop);
    };
  }, [importModal.open, pushToast]);

  // Close File / Insert dropdowns on outside click
  useEffect(() => {
    function onDocClick(e: MouseEvent) {
      if (menuBarRef.current && !menuBarRef.current.contains(e.target as Node)) {
        setOpenMenu(null);
      }
    }
    document.addEventListener('mousedown', onDocClick);
    return () => document.removeEventListener('mousedown', onDocClick);
  }, []);

  // Load revisions when history panel opens
  useEffect(() => {
    if (sidePanel !== 'history' || !currentUser || !activeDoc) return;
    setLoadingRevisions(true);
    api
      .listRevisions(currentUser.id, activeDoc.id)
      .then(setRevisions)
      .catch((err) =>
        pushToast(err instanceof Error ? err.message : 'Failed to load history.', 'error')
      )
      .finally(() => setLoadingRevisions(false));
  }, [sidePanel, currentUser?.id, activeDoc?.id, activeDoc?.version, pushToast]);

  async function handleSwitchUser(user: User) {
    await flushPendingChanges();
    if (autosaveTimerRef.current) {
      window.clearTimeout(autosaveTimerRef.current);
      autosaveTimerRef.current = null;
    }
    isDirtyRef.current = false;
    window.localStorage.setItem(STORAGE_USER_KEY, user.id);
    setActiveDoc(null);
    setSidePanel(null);
    setActiveCommentId(null);
    setComposerOpen(false);
    setOpenMenu(null);
    setUrlDocId(null);
    setCurrentUser(user);
    pushToast(`Switched account to ${user.name}`, 'info');
  }

  async function handleCreateUser(name: string, email: string) {
    const created = await api.createUser(name, email);
    setUsers((prev) => [...prev, created].sort((a, b) => a.name.localeCompare(b.name)));
    await handleSwitchUser(created);
    pushToast(`Created account for ${created.name}`, 'success');
  }

  async function handleCreateDoc() {
    if (!currentUser) return;
    await flushPendingChanges();
    try {
      const created = await api.createDocument(currentUser.id, 'Untitled Document', '<p></p>');
      await refreshDocList(currentUser.id, searchQuery);
      applyDocumentToEditor(created, true);
      pushToast('Created new document', 'success');
    } catch (err) {
      pushToast(err instanceof Error ? err.message : 'Failed to create document.', 'error');
    }
  }

  async function handleDeleteDocById(docId: string, docTitle: string) {
    if (!currentUser) return;
    if (!window.confirm(`Delete "${docTitle}" permanently? This cannot be undone.`)) {
      return;
    }
    try {
      await api.deleteDocument(currentUser.id, docId);
      pushToast(`Deleted "${docTitle}"`, 'info');
      if (activeDocRef.current?.id === docId) {
        isDirtyRef.current = false;
        setActiveDoc(null);
        setSidePanel(null);
        setUrlDocId(null);
      }
      await refreshDocList(currentUser.id, searchQuery);
    } catch (err) {
      pushToast(err instanceof Error ? err.message : 'Failed to delete document.', 'error');
    }
  }

  async function handleImport(file: File, mode: 'new' | 'append') {
    if (!currentUser) return;
    if (mode === 'append') {
      await flushPendingChanges();
    }
    const targetId = mode === 'append' && activeDoc && canEdit ? activeDoc.id : undefined;
    const doc = await api.importFile(currentUser.id, file, targetId);
    await refreshDocList(currentUser.id, searchQuery);
    applyDocumentToEditor(doc, true);
    pushToast(
      mode === 'append'
        ? `Inserted "${file.name}" into "${doc.title}"`
        : `Imported "${file.name}" as "${doc.title}"`,
      'success'
    );
  }
  handleImportRef.current = handleImport;

  async function handleUpsertShare(email: string, role: ShareRole) {
    if (!currentUser || !activeDoc) return;
    const updatedShares = await api.upsertShare(currentUser.id, activeDoc.id, email, role);
    setActiveDoc((prev) => (prev ? { ...prev, shares: updatedShares } : prev));
    await refreshDocList(currentUser.id, searchQuery);
    pushToast(`Updated access for ${email}`, 'success');
  }

  async function handleRemoveShare(targetUserId: string) {
    if (!currentUser || !activeDoc) return;
    const updatedShares = await api.removeShare(currentUser.id, activeDoc.id, targetUserId);
    setActiveDoc((prev) => (prev ? { ...prev, shares: updatedShares } : prev));
    await refreshDocList(currentUser.id, searchQuery);
    pushToast('Revoked document access', 'info');
  }

  // ── Comment Handlers ──
  async function handleCreateComment(quote: string, body: string) {
    if (!currentUser || !activeDoc) return;
    const created = await api.createComment(currentUser.id, activeDoc.id, quote, body);
    setActiveDoc((prev) => (prev ? { ...prev, comments: [created, ...prev.comments] } : prev));
    setActiveCommentId(created.id);
    setDraftQuote('');
    await refreshDocList(currentUser.id, searchQuery);
    pushToast('Comment added', 'success');
  }

  async function handleUpdateComment(commentId: string, body: string) {
    if (!currentUser || !activeDoc) return;
    const updated = await api.updateComment(currentUser.id, activeDoc.id, commentId, body);
    setActiveDoc((prev) =>
      prev
        ? { ...prev, comments: prev.comments.map((c) => (c.id === commentId ? updated : c)) }
        : prev
    );
    pushToast('Comment updated', 'success');
  }

  async function handleAddReply(commentId: string, body: string) {
    if (!currentUser || !activeDoc) return;
    const updated = await api.addCommentReply(currentUser.id, activeDoc.id, commentId, body);
    setActiveDoc((prev) =>
      prev
        ? { ...prev, comments: prev.comments.map((c) => (c.id === commentId ? updated : c)) }
        : prev
    );
    await refreshDocList(currentUser.id, searchQuery);
  }

  async function handleSetCommentResolved(commentId: string, resolved: boolean) {
    if (!currentUser || !activeDoc) return;
    const updated = await api.setCommentResolved(currentUser.id, activeDoc.id, commentId, resolved);
    setActiveDoc((prev) =>
      prev
        ? { ...prev, comments: prev.comments.map((c) => (c.id === commentId ? updated : c)) }
        : prev
    );
    if (resolved && activeCommentId === commentId) {
      setActiveCommentId(null);
    }
    await refreshDocList(currentUser.id, searchQuery);
    pushToast(resolved ? 'Marked comment as done' : 'Re-opened comment', 'info');
  }

  async function handleDeleteComment(commentId: string) {
    if (!currentUser || !activeDoc) return;
    await api.deleteComment(currentUser.id, activeDoc.id, commentId);
    setActiveDoc((prev) =>
      prev ? { ...prev, comments: prev.comments.filter((c) => c.id !== commentId) } : prev
    );
    if (activeCommentId === commentId) {
      setActiveCommentId(null);
    }
    await refreshDocList(currentUser.id, searchQuery);
    pushToast('Deleted comment thread', 'info');
  }

  async function handleDeleteReply(commentId: string, replyId: string) {
    if (!currentUser || !activeDoc) return;
    const updated = await api.deleteCommentReply(currentUser.id, activeDoc.id, commentId, replyId);
    setActiveDoc((prev) =>
      prev
        ? { ...prev, comments: prev.comments.map((c) => (c.id === commentId ? updated : c)) }
        : prev
    );
  }

  // ── Attachment & Revision Handlers ──
  async function handleUploadAttachment(file: File) {
    if (!currentUser || !activeDoc) return;
    const att = await api.uploadAttachment(currentUser.id, activeDoc.id, file);
    setActiveDoc((prev) => (prev ? { ...prev, attachments: [att, ...prev.attachments] } : prev));
    await refreshDocList(currentUser.id, searchQuery);
    pushToast(`Attached "${att.filename}"`, 'success');
  }

  async function handleDeleteAttachment(attId: string) {
    if (!currentUser || !activeDoc) return;
    await api.deleteAttachment(currentUser.id, activeDoc.id, attId);
    setActiveDoc((prev) =>
      prev ? { ...prev, attachments: prev.attachments.filter((a) => a.id !== attId) } : prev
    );
    await refreshDocList(currentUser.id, searchQuery);
    pushToast('Removed attachment', 'info');
  }

  async function handleRestoreRevision(version: number) {
    if (!currentUser || !activeDoc) return;
    const restored = await api.restoreRevision(currentUser.id, activeDoc.id, version);
    applyDocumentToEditor(restored, false);
    await refreshDocList(currentUser.id, searchQuery);
    pushToast(`Restored version ${version}`, 'success');
  }

  function handleTitleBlur() {
    if (!activeDoc || !canEdit) return;
    if (titleInput.trim() !== activeDoc.title) {
      void saveCurrentDoc(false);
    }
  }

  const wordCount = editor?.storage.characterCount.words() ?? activeDoc?.stats.word_count ?? 0;
  const charCount = editor?.storage.characterCount.characters() ?? activeDoc?.stats.char_count ?? 0;
  const readingMin = wordCount === 0 ? 0 : Math.ceil(wordCount / 200);
  const openCommentsCount = activeDoc ? activeDoc.comments.filter((c) => !c.resolved).length : 0;
  const pageCount = countEditorPages(editor?.state.doc);

  return (
    <>
      {!activeDoc && !loadingDoc ? (
        <DocsHome
          users={users}
          currentUser={currentUser}
          docsList={docsList}
          loading={loadingDocs}
          searchQuery={searchQuery}
          onSearchChange={setSearchQuery}
          onOpenDoc={(id) => currentUser && void openDocument(currentUser.id, id)}
          onCreateDoc={() => void handleCreateDoc()}
          onOpenImport={() => setImportModal({ open: true, mode: 'new' })}
          onDeleteDoc={(doc) => void handleDeleteDocById(doc.id, doc.title)}
          onSwitchUser={(u) => void handleSwitchUser(u)}
          onCreateUser={handleCreateUser}
        />
      ) : (
        <div className="gdocs-shell" data-testid="docs-editor-shell">
          {saveState === 'saving' && <div className="save-progress-bar" aria-hidden="true" />}

          {/* Authentic Non-Overlapping Google Docs Header */}
          <header className="gdocs-header" data-testid="docs-header">
            <div className="gdocs-header-left">
              <button
                type="button"
                className="docs-home-btn"
                onClick={() => void goHome()}
                title="Docs home"
                aria-label="Docs home"
                data-testid="docs-home-btn"
              >
                <DocsIcon />
              </button>

              <div className="gdocs-title-block">
                <div className="gdocs-title-row">
                  <input
                    type="text"
                    className="doc-title-input"
                    value={titleInput}
                    onChange={(e) => {
                      setTitleInput(e.target.value);
                      isDirtyRef.current = true;
                      setSaveState('dirty');
                    }}
                    onBlur={handleTitleBlur}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter') e.currentTarget.blur();
                    }}
                    disabled={!canEdit}
                    aria-label="Document title"
                    data-testid="doc-title-input"
                  />
                  {activeDoc && (
                    <span
                      className={`badge badge-${activeDoc.access_level}`}
                      data-testid="doc-access-badge"
                    >
                      {accessBadgeLabel(activeDoc.access_level)}
                    </span>
                  )}
                  <span className={`save-indicator save-${saveState}`} data-testid="save-status">
                    {saveState === 'saving' && (
                      <>
                        <Loader2 size={13} className="spin" /> Saving...
                      </>
                    )}
                    {saveState === 'saved' && (
                      <>
                        <CheckCircle2 size={13} /> Saved
                      </>
                    )}
                    {saveState === 'dirty' && 'Unsaved'}
                    {saveState === 'error' && 'Save error'}
                  </span>
                </div>

                {/* Classic Google Docs Menu Strip */}
                <div className="gdocs-menubar" ref={menuBarRef}>
                  <div className="menu-wrapper">
                    <button
                      type="button"
                      className={`menu-btn ${openMenu === 'file' ? 'active' : ''}`}
                      onClick={() => setOpenMenu((m) => (m === 'file' ? null : 'file'))}
                      data-testid="menu-file"
                    >
                      File
                    </button>
                    {openMenu === 'file' && activeDoc && currentUser && (
                      <div className="dropdown-menu menu-dropdown menu-dropdown-wide">
                        <button
                          type="button"
                          className="dropdown-item dropdown-item-featured"
                          onClick={() => {
                            setOpenMenu(null);
                            setImportModal({ open: true, mode: 'new' });
                          }}
                          data-testid="menu-file-import"
                        >
                          <FileUp size={15} className="accent-icon" />
                          <span className="dropdown-item-body">
                            <span className="dropdown-item-title">Upload / Import document...</span>
                            <span className="dropdown-item-sub">
                              Open .docx, .md, or .txt as a new doc
                            </span>
                          </span>
                          <kbd className="menu-shortcut">Ctrl+O</kbd>
                        </button>
                        {canEdit && (
                          <button
                            type="button"
                            className="dropdown-item"
                            onClick={() => {
                              setOpenMenu(null);
                              setImportModal({ open: true, mode: 'append' });
                            }}
                          >
                            <FileUp size={14} />
                            <span className="dropdown-item-label">Insert file into current doc...</span>
                          </button>
                        )}
                        <button
                          type="button"
                          className="dropdown-item"
                          onClick={() => {
                            setOpenMenu(null);
                            void handleCreateDoc();
                          }}
                        >
                          <FilePlus2 size={14} />
                          <span className="dropdown-item-label">New blank document</span>
                        </button>
                        {canEdit && (
                          <button
                            type="button"
                            className="dropdown-item"
                            onClick={() => {
                              setOpenMenu(null);
                              void saveCurrentDoc(true);
                            }}
                          >
                            <Save size={14} />
                            <span className="dropdown-item-label">Save version snapshot</span>
                            <kbd className="menu-shortcut">Ctrl+S</kbd>
                          </button>
                        )}
                        <div className="dropdown-sep" />
                        <div className="dropdown-label">Download / Export</div>
                        <a
                          className="dropdown-item"
                          href={api.exportUrl(currentUser.id, activeDoc.id, 'md')}
                          onClick={() => setOpenMenu(null)}
                        >
                          <Download size={14} /> Markdown (.md)
                        </a>
                        <a
                          className="dropdown-item"
                          href={api.exportUrl(currentUser.id, activeDoc.id, 'html')}
                          onClick={() => setOpenMenu(null)}
                        >
                          <Download size={14} /> Web Page (.html)
                        </a>
                        <a
                          className="dropdown-item"
                          href={api.exportUrl(currentUser.id, activeDoc.id, 'txt')}
                          onClick={() => setOpenMenu(null)}
                        >
                          <Download size={14} /> Plain Text (.txt)
                        </a>
                        <button
                          type="button"
                          className="dropdown-item"
                          onClick={() => {
                            setOpenMenu(null);
                            window.print();
                          }}
                        >
                          <Printer size={14} />
                          <span className="dropdown-item-label">Print / Save as PDF</span>
                          <kbd className="menu-shortcut">Ctrl+P</kbd>
                        </button>
                        <div className="dropdown-sep" />
                        <button
                          type="button"
                          className="dropdown-item"
                          onClick={() => {
                            setOpenMenu(null);
                            setShowHeaderFooter((v) => !v);
                          }}
                          data-testid="menu-toggle-header-footer"
                        >
                          <PanelTop size={14} />{' '}
                          {showHeaderFooter ? 'Hide Header & Footer' : 'Show Header & Footer'}
                        </button>
                        {isOwner && (
                          <>
                            <div className="dropdown-sep" />
                            <button
                              type="button"
                              className="dropdown-item dropdown-danger"
                              onClick={() => {
                                setOpenMenu(null);
                                void handleDeleteDocById(activeDoc.id, activeDoc.title);
                              }}
                              data-testid="delete-doc-btn"
                            >
                              <Trash2 size={14} /> Delete document
                            </button>
                          </>
                        )}
                      </div>
                    )}
                  </div>

                  <div className="menu-wrapper">
                    <button
                      type="button"
                      className={`menu-btn ${openMenu === 'insert' ? 'active' : ''}`}
                      onClick={() => setOpenMenu((m) => (m === 'insert' ? null : 'insert'))}
                      data-testid="menu-insert"
                    >
                      Insert
                    </button>
                    {openMenu === 'insert' && (
                      <div className="dropdown-menu menu-dropdown menu-dropdown-wide">
                        <button
                          type="button"
                          className="dropdown-item"
                          disabled={!canEdit}
                          onClick={() => {
                            setOpenMenu(null);
                            editor
                              ?.chain()
                              .focus()
                              .insertTable({ rows: 3, cols: 3, withHeaderRow: true })
                              .run();
                          }}
                        >
                          <TableIcon size={14} />
                          <span className="dropdown-item-label">Table (3 × 3)</span>
                        </button>
                        <button
                          type="button"
                          className="dropdown-item"
                          disabled={!canEdit}
                          onClick={() => {
                            setOpenMenu(null);
                            editor?.chain().focus().setHorizontalRule().run();
                          }}
                        >
                          <SeparatorHorizontal size={14} />
                          <span className="dropdown-item-label">Page break</span>
                          <kbd className="menu-shortcut">Ctrl+Enter</kbd>
                        </button>
                        <button
                          type="button"
                          className="dropdown-item"
                          disabled={!canEdit}
                          onClick={() => {
                            setOpenMenu(null);
                            setImportModal({ open: true, mode: 'append' });
                          }}
                        >
                          <FileUp size={14} />
                          <span className="dropdown-item-label">Insert from file (.docx / .md / .txt)...</span>
                        </button>
                        <button
                          type="button"
                          className="dropdown-item"
                          disabled={!canComment}
                          onClick={() => {
                            setOpenMenu(null);
                            handleStartComment();
                          }}
                        >
                          <MessageSquarePlus size={14} />
                          <span className="dropdown-item-label">Comment</span>
                          <kbd className="menu-shortcut">Ctrl+Alt+M</kbd>
                        </button>
                      </div>
                    )}
                  </div>

                  <button
                    type="button"
                    className="menu-btn menu-btn-import"
                    onClick={() => {
                      setOpenMenu(null);
                      setImportModal({ open: true, mode: 'new' });
                    }}
                    title="Upload / Import .docx, .md, or .txt (Ctrl+O)"
                    data-testid="menubar-import-btn"
                  >
                    <FileUp size={13} /> Import
                  </button>

                  {canEdit && (
                    <button
                      type="button"
                      className="menu-btn"
                      onClick={() => void saveCurrentDoc(true)}
                      disabled={saveState === 'saving'}
                      title="Save version snapshot (Ctrl+S)"
                      data-testid="save-doc-btn"
                    >
                      <Save size={12} /> Save
                    </button>
                  )}
                </div>
              </div>
            </div>

            <div className="gdocs-header-right">
              {presence.length > 0 && (
                <div
                  className="presence-group"
                  title="Currently viewing this document"
                  data-testid="presence-avatars"
                >
                  {presence.map((p) => (
                    <span
                      key={p.id}
                      className="avatar avatar-xs presence-avatar"
                      style={{ backgroundColor: p.avatar_color }}
                      title={`${p.name} (${p.email})`}
                    >
                      {initials(p.name)}
                    </span>
                  ))}
                </div>
              )}

              {activeDoc && (
                <>
                  <button
                    type="button"
                    className={`gdocs-icon-btn ${sidePanel === 'history' ? 'active' : ''}`}
                    onClick={() => setSidePanel((p) => (p === 'history' ? null : 'history'))}
                    title="Version history"
                    aria-label="Version history"
                    data-testid="toggle-history-btn"
                  >
                    <Clock size={18} />
                  </button>

                  <button
                    type="button"
                    className={`gdocs-icon-btn ${sidePanel === 'comments' ? 'active' : ''}`}
                    onClick={() => setSidePanel((p) => (p === 'comments' ? null : 'comments'))}
                    title="Open comment history"
                    aria-label="Comments"
                    data-testid="toggle-comments-btn"
                  >
                    <MessageSquare size={18} />
                    {openCommentsCount > 0 && (
                      <span className="icon-counter">{openCommentsCount}</span>
                    )}
                  </button>

                  <button
                    type="button"
                    className={`gdocs-icon-btn ${sidePanel === 'attachments' ? 'active' : ''}`}
                    onClick={() =>
                      setSidePanel((p) => (p === 'attachments' ? null : 'attachments'))
                    }
                    title="Attachments"
                    aria-label="Attachments"
                    data-testid="toggle-attachments-btn"
                  >
                    <Paperclip size={18} />
                    {activeDoc.attachments.length > 0 && (
                      <span className="icon-counter">{activeDoc.attachments.length}</span>
                    )}
                  </button>

                  <button
                    type="button"
                    className="gdocs-share-btn"
                    onClick={() => setShareOpen(true)}
                    data-testid="share-doc-btn"
                  >
                    <Share2 size={15} />
                    <span>Share</span>
                    {activeDoc.shares.length > 0 && (
                      <span className="share-pill-count">{activeDoc.shares.length}</span>
                    )}
                  </button>
                </>
              )}

              {currentUser && (
                <UserSwitcher
                  users={users}
                  currentUser={currentUser}
                  onSwitchUser={(u) => void handleSwitchUser(u)}
                  onCreateUser={handleCreateUser}
                />
              )}
            </div>
          </header>

          {/* Pill Formatting Toolbar */}
          {activeDoc && (
            <>
              <EditorToolbar
                editor={editor}
                disabled={!canEdit}
                canComment={canComment}
                onAddComment={handleStartComment}
                onImport={() => setImportModal({ open: true, mode: 'new' })}
                onPrint={() => window.print()}
              />

              {activeDoc.access_level === 'viewer' && (
                <div className="readonly-banner" data-testid="readonly-banner">
                  <Lock size={14} />
                  <span>
                    You have <strong>View-only</strong> access to this document owned by{' '}
                    <strong>{activeDoc.owner.name}</strong>.
                  </span>
                </div>
              )}

              {activeDoc.access_level === 'commenter' && (
                <div className="commenter-banner" data-testid="commenter-banner">
                  <MessageSquareText size={14} />
                  <span>
                    You have <strong>Comment-only</strong> access — select any text and click{' '}
                    <strong>Comment</strong> (or press <code>Ctrl+Alt+M</code>) to leave feedback or
                    resolve threads.
                  </span>
                </div>
              )}

              {/* Subtle Google Docs Inch Ruler */}
              <div className="gdocs-ruler-bar" aria-hidden="true">
                <div className="gdocs-ruler-track">
                  {[1, 2, 3, 4, 5, 6, 7].map((inch) => (
                    <span key={inch} className="ruler-mark" style={{ left: `${inch * 96}px` }}>
                      {inch}
                    </span>
                  ))}
                </div>
              </div>
            </>
          )}

          {/* Full-Width Document Canvas + Optional Right Side Panel */}
          <div className="workspace-body">
            <main className="editor-canvas">
              {loadingDoc ? (
                <div className="canvas-empty">
                  <Loader2 size={24} className="spin muted-icon" />
                  <p>Loading document...</p>
                </div>
              ) : activeDoc ? (
                <div className="paper-sheet" data-testid="editor-paper">
                  <PageRegionEditor
                    kind="header"
                    html={headerHtml}
                    editable={canEdit}
                    visible={showHeaderFooter || hasMeaningfulHtml(headerHtml)}
                    onChange={(next) => {
                      setHeaderHtml(next);
                      headerHtmlRef.current = next;
                      scheduleAutosave();
                    }}
                  />

                  <EditorContent editor={editor} className="tiptap-wrapper" />

                  <PageRegionEditor
                    kind="footer"
                    html={footerHtml}
                    editable={canEdit}
                    visible={showHeaderFooter || hasMeaningfulHtml(footerHtml)}
                    onChange={(next) => {
                      setFooterHtml(next);
                      footerHtmlRef.current = next;
                      scheduleAutosave();
                    }}
                  />
                </div>
              ) : null}
            </main>

            {sidePanel && activeDoc && currentUser && (
              <SidePanel
                tab={sidePanel}
                docId={activeDoc.id}
                currentUser={currentUser}
                isDocOwner={isOwner}
                canEdit={canEdit}
                canComment={canComment}
                attachments={activeDoc.attachments}
                revisions={revisions}
                loadingRevisions={loadingRevisions}
                comments={activeDoc.comments}
                activeCommentId={activeCommentId}
                draftQuote={draftQuote}
                composerOpen={composerOpen}
                onClose={() => setSidePanel(null)}
                onTabChange={setSidePanel}
                onUploadAttachment={handleUploadAttachment}
                onDeleteAttachment={handleDeleteAttachment}
                onRestoreRevision={handleRestoreRevision}
                onSelectComment={setActiveCommentId}
                onClearDraftQuote={() => setDraftQuote('')}
                onOpenComposer={handleStartComment}
                onCloseComposer={() => {
                  setComposerOpen(false);
                  setDraftQuote('');
                }}
                onCreateComment={handleCreateComment}
                onUpdateComment={handleUpdateComment}
                onAddReply={handleAddReply}
                onSetResolved={handleSetCommentResolved}
                onDeleteComment={handleDeleteComment}
                onDeleteReply={handleDeleteReply}
              />
            )}
          </div>

          {/* Subtle Bottom Status Bar */}
          {activeDoc && (
            <footer className="statusbar">
              <div className="statusbar-left">
                <span data-testid="page-count">
                  {pageCount} {pageCount === 1 ? 'page' : 'pages'}
                </span>
                <span>·</span>
                <span>{wordCount} words</span>
                <span>·</span>
                <span>{charCount} chars</span>
                <span>·</span>
                <span>{readingMin} min read</span>
                {openCommentsCount > 0 && (
                  <>
                    <span>·</span>
                    <span>
                      {openCommentsCount} open {openCommentsCount === 1 ? 'comment' : 'comments'}
                    </span>
                  </>
                )}
              </div>
              <div className="statusbar-right">
                <span>v{activeDoc.version}</span>
                <span>·</span>
                <span>
                  Last edited by <strong>{activeDoc.updated_by_name}</strong>
                </span>
              </div>
            </footer>
          )}
        </div>
      )}

      {/* Modals */}
      {shareOpen && activeDoc && currentUser && (
        <ShareModal
          doc={activeDoc}
          allUsers={users}
          currentUser={currentUser}
          onClose={() => setShareOpen(false)}
          onUpsertShare={handleUpsertShare}
          onRemoveShare={handleRemoveShare}
        />
      )}

      {importModal.open && (
        <ImportModal
          currentDocTitle={activeDoc?.title ?? null}
          canInsertIntoCurrent={Boolean(activeDoc && canEdit)}
          defaultMode={importModal.mode}
          onClose={() => setImportModal({ open: false, mode: 'new' })}
          onImport={handleImport}
        />
      )}

      {/* Global Drag & Drop Import Overlay */}
      {globalDragging && !importModal.open && (
        <div className="global-drop-overlay" aria-hidden="true">
          <div className="global-drop-card">
            <FileUp size={40} className="accent-icon" />
            <div className="global-drop-title">Drop file to import into Ajaia Docs</div>
            <div className="muted-sm">Supports .docx, .md, and .txt (up to 15 MB)</div>
          </div>
        </div>
      )}

      {/* Toasts */}
      <div className="toast-container" aria-live="polite">
        {toasts.map((t) => (
          <div key={t.id} className={`toast toast-${t.tone}`}>
            {t.message}
          </div>
        ))}
      </div>
    </>
  );
}

function countEditorPages(doc: { descendants: (cb: (node: { type: { name: string } }) => void) => void } | undefined): number {
  if (!doc) return 1;
  let breaks = 0;
  doc.descendants((node) => {
    if (node.type.name === 'horizontalRule') {
      breaks += 1;
    }
  });
  return breaks + 1;
}

function accessBadgeLabel(level: DocumentDetail['access_level']): string {
  if (level === 'owner') return 'Owner';
  if (level === 'editor') return 'Editor';
  if (level === 'commenter') return 'Commenter';
  return 'Viewer';
}

function initials(name: string): string {
  return name
    .split(/\s+/)
    .slice(0, 2)
    .map((p) => p[0]?.toUpperCase() ?? '')
    .join('');
}
