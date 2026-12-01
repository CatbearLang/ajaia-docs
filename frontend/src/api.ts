import type {
  AttachmentRecord,
  CommentThread,
  DocumentDetail,
  DocumentListResponse,
  RevisionRecord,
  ShareRole,
  ShareView,
  User,
} from './types';

export class ApiError extends Error {
  status: number;
  code?: string;

  constructor(message: string, status: number, code?: string) {
    super(message);
    this.name = 'ApiError';
    this.status = status;
    this.code = code;
  }
}

async function request<T>(
  path: string,
  userId?: string,
  options: RequestInit = {}
): Promise<T> {
  const headers = new Headers(options.headers);
  if (userId) {
    headers.set('X-User-Id', userId);
  }
  if (options.body && !(options.body instanceof FormData) && !headers.has('Content-Type')) {
    headers.set('Content-Type', 'application/json');
  }

  const res = await fetch(path, { ...options, headers });
  if (!res.ok) {
    let message = `Request failed (${res.status})`;
    let code: string | undefined;
    try {
      const data = await res.json();
      if (data?.error) message = data.error;
      if (data?.code) code = data.code;
    } catch {
      // ignore non-json error bodies
    }
    throw new ApiError(message, res.status, code);
  }

  if (res.status === 204) {
    return undefined as T;
  }
  return res.json() as Promise<T>;
}

export const api = {
  listUsers: () => request<User[]>('/api/users'),

  createUser: (name: string, email: string) =>
    request<User>('/api/users', undefined, {
      method: 'POST',
      body: JSON.stringify({ name, email }),
    }),

  listDocuments: (userId: string, q?: string) => {
    const query = q && q.trim() ? `?q=${encodeURIComponent(q.trim())}` : '';
    return request<DocumentListResponse>(`/api/documents${query}`, userId);
  },

  createDocument: (userId: string, title?: string, content_html?: string) =>
    request<DocumentDetail>('/api/documents', userId, {
      method: 'POST',
      body: JSON.stringify({ title, content_html }),
    }),

  getDocument: (userId: string, docId: string) =>
    request<DocumentDetail>(`/api/documents/${encodeURIComponent(docId)}`, userId),

  updateDocument: (
    userId: string,
    docId: string,
    payload: {
      title?: string;
      header_html?: string;
      content_html?: string;
      footer_html?: string;
      create_revision?: boolean;
    }
  ) =>
    request<DocumentDetail>(`/api/documents/${encodeURIComponent(docId)}`, userId, {
      method: 'PATCH',
      body: JSON.stringify(payload),
    }),

  deleteDocument: (userId: string, docId: string) =>
    request<void>(`/api/documents/${encodeURIComponent(docId)}`, userId, {
      method: 'DELETE',
    }),

  importFile: (userId: string, file: File, targetDocId?: string) => {
    const form = new FormData();
    form.append('file', file);
    if (targetDocId) {
      form.append('target_doc_id', targetDocId);
    }
    return request<DocumentDetail>('/api/documents/import', userId, {
      method: 'POST',
      body: form,
    });
  },

  upsertShare: (userId: string, docId: string, email: string, role: ShareRole) =>
    request<ShareView[]>(`/api/documents/${encodeURIComponent(docId)}/shares`, userId, {
      method: 'POST',
      body: JSON.stringify({ email, role }),
    }),

  removeShare: (userId: string, docId: string, targetUserId: string) =>
    request<ShareView[]>(
      `/api/documents/${encodeURIComponent(docId)}/shares/${encodeURIComponent(targetUserId)}`,
      userId,
      { method: 'DELETE' }
    ),

  listComments: (userId: string, docId: string) =>
    request<CommentThread[]>(`/api/documents/${encodeURIComponent(docId)}/comments`, userId),

  createComment: (userId: string, docId: string, quote: string, body: string) =>
    request<CommentThread>(`/api/documents/${encodeURIComponent(docId)}/comments`, userId, {
      method: 'POST',
      body: JSON.stringify({ quote, body }),
    }),

  updateComment: (userId: string, docId: string, commentId: string, body: string) =>
    request<CommentThread>(
      `/api/documents/${encodeURIComponent(docId)}/comments/${encodeURIComponent(commentId)}`,
      userId,
      {
        method: 'PATCH',
        body: JSON.stringify({ body }),
      }
    ),

  addCommentReply: (userId: string, docId: string, commentId: string, body: string) =>
    request<CommentThread>(
      `/api/documents/${encodeURIComponent(docId)}/comments/${encodeURIComponent(commentId)}/replies`,
      userId,
      {
        method: 'POST',
        body: JSON.stringify({ body }),
      }
    ),

  setCommentResolved: (userId: string, docId: string, commentId: string, resolved: boolean) =>
    request<CommentThread>(
      `/api/documents/${encodeURIComponent(docId)}/comments/${encodeURIComponent(commentId)}/resolve`,
      userId,
      {
        method: 'PATCH',
        body: JSON.stringify({ resolved }),
      }
    ),

  deleteComment: (userId: string, docId: string, commentId: string) =>
    request<void>(
      `/api/documents/${encodeURIComponent(docId)}/comments/${encodeURIComponent(commentId)}`,
      userId,
      { method: 'DELETE' }
    ),

  deleteCommentReply: (userId: string, docId: string, commentId: string, replyId: string) =>
    request<CommentThread>(
      `/api/documents/${encodeURIComponent(docId)}/comments/${encodeURIComponent(commentId)}/replies/${encodeURIComponent(replyId)}`,
      userId,
      { method: 'DELETE' }
    ),

  uploadAttachment: (userId: string, docId: string, file: File) => {
    const form = new FormData();
    form.append('file', file);
    return request<AttachmentRecord>(
      `/api/documents/${encodeURIComponent(docId)}/attachments`,
      userId,
      {
        method: 'POST',
        body: form,
      }
    );
  },

  deleteAttachment: (userId: string, docId: string, attId: string) =>
    request<void>(
      `/api/documents/${encodeURIComponent(docId)}/attachments/${encodeURIComponent(attId)}`,
      userId,
      { method: 'DELETE' }
    ),

  attachmentDownloadUrl: (userId: string, docId: string, attId: string) =>
    `/api/documents/${encodeURIComponent(docId)}/attachments/${encodeURIComponent(attId)}?user_id=${encodeURIComponent(userId)}`,

  exportUrl: (userId: string, docId: string, format: 'md' | 'html' | 'txt') =>
    `/api/documents/${encodeURIComponent(docId)}/export?format=${format}&user_id=${encodeURIComponent(userId)}`,

  listRevisions: (userId: string, docId: string) =>
    request<RevisionRecord[]>(`/api/documents/${encodeURIComponent(docId)}/revisions`, userId),

  restoreRevision: (userId: string, docId: string, version: number) =>
    request<DocumentDetail>(
      `/api/documents/${encodeURIComponent(docId)}/revisions/${version}/restore`,
      userId,
      { method: 'POST' }
    ),

  wsUrl: (userId: string, docId: string) => {
    const protocol = window.location.protocol === 'https:' ? 'wss:' : 'ws:';
    return `${protocol}//${window.location.host}/api/documents/${encodeURIComponent(docId)}/ws?user_id=${encodeURIComponent(userId)}`;
  },
};
