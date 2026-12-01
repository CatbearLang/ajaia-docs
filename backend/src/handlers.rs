use std::sync::Arc;

use axum::{
    Json,
    extract::{
        Multipart, Path, Query, State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};

use crate::{
    AppState,
    error::{AppError, AppResult},
    importer::{MAX_UPLOAD_BYTES, parse_import_file, sanitize_export_stem, validate_attachment},
    models::{
        AttachmentRecord, CommentThread, CreateCommentRequest, CreateDocumentRequest,
        CreateReplyRequest, CreateUserRequest, DocumentDetail, DocumentListResponse, PresenceUser,
        ResolveCommentRequest, RevisionRecord, ShareView, UpdateCommentRequest,
        UpdateDocumentRequest, UpsertShareRequest, User,
    },
    realtime::WsServerEvent,
    sanitize::{html_to_markdown, html_to_plain_text},
};

#[derive(Debug, Serialize)]
pub struct HealthResponse {
    pub status: &'static str,
    pub engine: &'static str,
    pub version: &'static str,
}

#[derive(Debug, Deserialize)]
pub struct ListDocsQuery {
    pub q: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ExportQuery {
    pub format: Option<String>,
    pub user_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UserQuery {
    pub user_id: Option<String>,
}

fn resolve_actor(
    state: &AppState,
    headers: &HeaderMap,
    query_user_id: Option<&str>,
) -> AppResult<User> {
    let user_id = headers
        .get("x-user-id")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| query_user_id.map(str::trim).filter(|s| !s.is_empty()))
        .ok_or_else(|| {
            AppError::Unauthorized(
                "Missing user identity. Provide X-User-Id header or select a demo account.".into(),
            )
        })?;

    state
        .store
        .get_user(user_id)?
        .ok_or_else(|| AppError::Unauthorized(format!("Unknown user '{}'.", user_id)))
}

pub async fn health() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok",
        engine: "rust-axum-redb",
        version: env!("CARGO_PKG_VERSION"),
    })
}

pub async fn list_users(State(state): State<Arc<AppState>>) -> AppResult<Json<Vec<User>>> {
    Ok(Json(state.store.list_users()?))
}

pub async fn create_user(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<CreateUserRequest>,
) -> AppResult<(StatusCode, Json<User>)> {
    let user = state.store.create_user(&payload.name, &payload.email)?;
    Ok((StatusCode::CREATED, Json(user)))
}

pub async fn get_me(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> AppResult<Json<User>> {
    let actor = resolve_actor(&state, &headers, None)?;
    Ok(Json(actor))
}

pub async fn list_documents(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(query): Query<ListDocsQuery>,
) -> AppResult<Json<DocumentListResponse>> {
    let actor = resolve_actor(&state, &headers, None)?;
    let docs = state
        .store
        .list_documents_for_user(&actor.id, query.q.as_deref())?;
    Ok(Json(docs))
}

pub async fn create_document(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(payload): Json<CreateDocumentRequest>,
) -> AppResult<(StatusCode, Json<DocumentDetail>)> {
    let actor = resolve_actor(&state, &headers, None)?;
    let doc = state.store.create_document_with_parts(
        &actor,
        payload.title,
        payload.header_html,
        payload.content_html,
        payload.footer_html,
    )?;
    Ok((StatusCode::CREATED, Json(doc)))
}

pub async fn get_document(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(doc_id): Path<String>,
) -> AppResult<Json<DocumentDetail>> {
    let actor = resolve_actor(&state, &headers, None)?;
    let doc = state.store.get_document_detail(&doc_id, &actor.id)?;
    Ok(Json(doc))
}

pub async fn update_document(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(doc_id): Path<String>,
    Json(payload): Json<UpdateDocumentRequest>,
) -> AppResult<Json<DocumentDetail>> {
    let actor = resolve_actor(&state, &headers, None)?;
    let updated = state.store.update_document_with_parts(
        &doc_id,
        &actor,
        payload.title,
        payload.header_html,
        payload.content_html,
        payload.footer_html,
        payload.create_revision,
    )?;

    state
        .realtime
        .broadcast(
            &doc_id,
            WsServerEvent::DocUpdated {
                doc_id: updated.id.clone(),
                title: updated.title.clone(),
                header_html: updated.header_html.clone(),
                content_html: updated.content_html.clone(),
                footer_html: updated.footer_html.clone(),
                version: updated.version,
                updated_by: actor.id.clone(),
                updated_by_name: actor.name.clone(),
                updated_at: updated.updated_at.clone(),
            },
        )
        .await;

    Ok(Json(updated))
}

pub async fn delete_document(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(doc_id): Path<String>,
) -> AppResult<StatusCode> {
    let actor = resolve_actor(&state, &headers, None)?;
    state.store.delete_document(&doc_id, &actor.id)?;
    state
        .realtime
        .broadcast(
            &doc_id,
            WsServerEvent::DocDeleted {
                doc_id: doc_id.clone(),
            },
        )
        .await;
    Ok(StatusCode::NO_CONTENT)
}

/// Imports a `.txt`, `.md`, or `.docx` file as a new editable document,
/// or appends its parsed content into an existing document when `target_doc_id` is provided.
pub async fn import_document(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> AppResult<(StatusCode, Json<DocumentDetail>)> {
    let actor = resolve_actor(&state, &headers, None)?;

    let mut filename: Option<String> = None;
    let mut file_bytes: Option<Vec<u8>> = None;
    let mut target_doc_id: Option<String> = None;

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(format!("Invalid multipart upload: {e}")))?
    {
        let field_name = field.name().unwrap_or("").to_string();
        if field_name == "target_doc_id" {
            let text = field
                .text()
                .await
                .map_err(|e| AppError::BadRequest(format!("Failed reading target_doc_id: {e}")))?;
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                target_doc_id = Some(trimmed.to_string());
            }
        } else if field_name == "file" {
            filename = field.file_name().map(str::to_string);
            let data = field
                .bytes()
                .await
                .map_err(|e| AppError::BadRequest(format!("Failed reading uploaded file: {e}")))?;
            if data.len() > MAX_UPLOAD_BYTES {
                return Err(AppError::PayloadTooLarge(format!(
                    "File exceeds maximum allowed size of {} MB.",
                    MAX_UPLOAD_BYTES / (1024 * 1024)
                )));
            }
            file_bytes = Some(data.to_vec());
        }
    }

    let filename = filename.ok_or_else(|| {
        AppError::BadRequest("Missing 'file' upload field with filename.".into())
    })?;
    let bytes = file_bytes.ok_or_else(|| {
        AppError::BadRequest("Missing 'file' payload in upload.".into())
    })?;

    let imported = parse_import_file(&filename, &bytes)?;

    if let Some(doc_id) = target_doc_id {
        let updated =
            state
                .store
                .append_content_to_document(&doc_id, &actor, &imported.content_html)?;
        state
            .realtime
            .broadcast(
                &doc_id,
                WsServerEvent::DocUpdated {
                    doc_id: updated.id.clone(),
                    title: updated.title.clone(),
                    header_html: updated.header_html.clone(),
                    content_html: updated.content_html.clone(),
                    footer_html: updated.footer_html.clone(),
                    version: updated.version,
                    updated_by: actor.id.clone(),
                    updated_by_name: actor.name.clone(),
                    updated_at: updated.updated_at.clone(),
                },
            )
            .await;
        Ok((StatusCode::OK, Json(updated)))
    } else {
        let created = state.store.create_document_with_parts(
            &actor,
            Some(imported.suggested_title),
            if imported.header_html.is_empty() {
                None
            } else {
                Some(imported.header_html)
            },
            Some(imported.content_html),
            if imported.footer_html.is_empty() {
                None
            } else {
                Some(imported.footer_html)
            },
        )?;
        Ok((StatusCode::CREATED, Json(created)))
    }
}

pub async fn export_document(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(doc_id): Path<String>,
    Query(query): Query<ExportQuery>,
) -> AppResult<Response> {
    let actor = resolve_actor(&state, &headers, query.user_id.as_deref())?;
    let doc = state.store.get_document_detail(&doc_id, &actor.id)?;
    let fmt = query
        .format
        .as_deref()
        .unwrap_or("md")
        .to_ascii_lowercase();

    let safe_base = sanitize_export_stem(&doc.title);
    let (ext, content_type, body) = match fmt.as_str() {
        "md" | "markdown" => {
            let md = format!("# {}\n\n{}\n", doc.title, html_to_markdown(&doc.content_html));
            ("md", "text/markdown; charset=utf-8", md)
        }
        "txt" | "text" => {
            let txt = format!("{}\n\n{}\n", doc.title, html_to_plain_text(&doc.content_html));
            ("txt", "text/plain; charset=utf-8", txt)
        }
        "html" => {
            let header_part = if doc.header_html.is_empty() {
                String::new()
            } else {
                format!("<header>{}</header><hr>", doc.header_html)
            };
            let footer_part = if doc.footer_html.is_empty() {
                String::new()
            } else {
                format!("<hr><footer>{}</footer>", doc.footer_html)
            };
            let html = format!(
                "<!doctype html><html><head><meta charset=\"utf-8\"><title>{}</title></head><body>{}{}{}</body></html>",
                crate::sanitize::escape_html(&doc.title),
                header_part,
                doc.content_html,
                footer_part
            );
            ("html", "text/html; charset=utf-8", html)
        }
        other => {
            return Err(AppError::BadRequest(format!(
                "Unsupported export format '{}'. Supported: md, html, txt.",
                other
            )));
        }
    };

    let disposition = format!("attachment; filename=\"{}.{}\"", safe_base, ext);
    Ok((
        [
            (header::CONTENT_TYPE, content_type.to_string()),
            (header::CONTENT_DISPOSITION, disposition),
        ],
        body,
    )
        .into_response())
}

// ──────────────────────────── Shares ────────────────────────────

pub async fn list_shares(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(doc_id): Path<String>,
) -> AppResult<Json<Vec<ShareView>>> {
    let actor = resolve_actor(&state, &headers, None)?;
    Ok(Json(state.store.list_shares(&doc_id, &actor.id)?))
}

pub async fn upsert_share(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(doc_id): Path<String>,
    Json(payload): Json<UpsertShareRequest>,
) -> AppResult<Json<Vec<ShareView>>> {
    let actor = resolve_actor(&state, &headers, None)?;
    let (shares, target_user_id) =
        state
            .store
            .upsert_share(&doc_id, &actor.id, &payload.email, payload.role)?;

    state
        .realtime
        .broadcast(
            &doc_id,
            WsServerEvent::ShareUpdated {
                doc_id: doc_id.clone(),
                target_user_id,
                role: payload.role,
            },
        )
        .await;

    Ok(Json(shares))
}

pub async fn remove_share(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path((doc_id, target_user_id)): Path<(String, String)>,
) -> AppResult<Json<Vec<ShareView>>> {
    let actor = resolve_actor(&state, &headers, None)?;
    let shares = state
        .store
        .remove_share(&doc_id, &actor.id, &target_user_id)?;

    state
        .realtime
        .broadcast(
            &doc_id,
            WsServerEvent::AccessRevoked {
                doc_id: doc_id.clone(),
                target_user_id,
            },
        )
        .await;

    Ok(Json(shares))
}

// ─────────────────────────── Comments ───────────────────────────

pub async fn list_comments(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(doc_id): Path<String>,
) -> AppResult<Json<Vec<CommentThread>>> {
    let actor = resolve_actor(&state, &headers, None)?;
    Ok(Json(state.store.list_comments(&doc_id, &actor.id)?))
}

pub async fn create_comment(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(doc_id): Path<String>,
    Json(payload): Json<CreateCommentRequest>,
) -> AppResult<(StatusCode, Json<CommentThread>)> {
    let actor = resolve_actor(&state, &headers, None)?;
    let thread = state
        .store
        .create_comment(&doc_id, &actor, payload.quote, payload.body)?;

    state
        .realtime
        .broadcast(
            &doc_id,
            WsServerEvent::CommentsUpdated {
                doc_id: doc_id.clone(),
                actor_id: actor.id,
                actor_name: actor.name,
            },
        )
        .await;

    Ok((StatusCode::CREATED, Json(thread)))
}

pub async fn update_comment(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path((doc_id, comment_id)): Path<(String, String)>,
    Json(payload): Json<UpdateCommentRequest>,
) -> AppResult<Json<CommentThread>> {
    let actor = resolve_actor(&state, &headers, None)?;
    let updated = state
        .store
        .update_comment(&doc_id, &comment_id, &actor, payload.body)?;

    state
        .realtime
        .broadcast(
            &doc_id,
            WsServerEvent::CommentsUpdated {
                doc_id: doc_id.clone(),
                actor_id: actor.id,
                actor_name: actor.name,
            },
        )
        .await;

    Ok(Json(updated))
}

pub async fn add_comment_reply(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path((doc_id, comment_id)): Path<(String, String)>,
    Json(payload): Json<CreateReplyRequest>,
) -> AppResult<(StatusCode, Json<CommentThread>)> {
    let actor = resolve_actor(&state, &headers, None)?;
    let updated = state
        .store
        .add_comment_reply(&doc_id, &comment_id, &actor, payload.body)?;

    state
        .realtime
        .broadcast(
            &doc_id,
            WsServerEvent::CommentsUpdated {
                doc_id: doc_id.clone(),
                actor_id: actor.id,
                actor_name: actor.name,
            },
        )
        .await;

    Ok((StatusCode::CREATED, Json(updated)))
}

pub async fn resolve_comment(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path((doc_id, comment_id)): Path<(String, String)>,
    Json(payload): Json<ResolveCommentRequest>,
) -> AppResult<Json<CommentThread>> {
    let actor = resolve_actor(&state, &headers, None)?;
    let updated =
        state
            .store
            .set_comment_resolved(&doc_id, &comment_id, &actor, payload.resolved)?;

    state
        .realtime
        .broadcast(
            &doc_id,
            WsServerEvent::CommentsUpdated {
                doc_id: doc_id.clone(),
                actor_id: actor.id,
                actor_name: actor.name,
            },
        )
        .await;

    Ok(Json(updated))
}

pub async fn delete_comment(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path((doc_id, comment_id)): Path<(String, String)>,
) -> AppResult<StatusCode> {
    let actor = resolve_actor(&state, &headers, None)?;
    state.store.delete_comment(&doc_id, &comment_id, &actor.id)?;

    state
        .realtime
        .broadcast(
            &doc_id,
            WsServerEvent::CommentsUpdated {
                doc_id: doc_id.clone(),
                actor_id: actor.id,
                actor_name: actor.name,
            },
        )
        .await;

    Ok(StatusCode::NO_CONTENT)
}

pub async fn delete_comment_reply(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path((doc_id, comment_id, reply_id)): Path<(String, String, String)>,
) -> AppResult<Json<CommentThread>> {
    let actor = resolve_actor(&state, &headers, None)?;
    let updated =
        state
            .store
            .delete_comment_reply(&doc_id, &comment_id, &reply_id, &actor.id)?;

    state
        .realtime
        .broadcast(
            &doc_id,
            WsServerEvent::CommentsUpdated {
                doc_id: doc_id.clone(),
                actor_id: actor.id,
                actor_name: actor.name,
            },
        )
        .await;

    Ok(Json(updated))
}

// ───────────────────────── Attachments ─────────────────────────

pub async fn upload_attachment(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(doc_id): Path<String>,
    mut multipart: Multipart,
) -> AppResult<(StatusCode, Json<AttachmentRecord>)> {
    let actor = resolve_actor(&state, &headers, None)?;

    let mut filename: Option<String> = None;
    let mut bytes: Option<Vec<u8>> = None;

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(format!("Invalid multipart upload: {e}")))?
    {
        if field.name() == Some("file") {
            filename = field.file_name().map(str::to_string);
            let data = field
                .bytes()
                .await
                .map_err(|e| AppError::BadRequest(format!("Failed reading attachment: {e}")))?;
            bytes = Some(data.to_vec());
            break;
        }
    }

    let raw_name = filename.ok_or_else(|| AppError::BadRequest("Missing 'file' field.".into()))?;
    let payload = bytes.ok_or_else(|| AppError::BadRequest("Missing file payload.".into()))?;

    let (safe_name, content_type) = validate_attachment(&raw_name, &payload)?;
    let record = state
        .store
        .add_attachment(&doc_id, &actor.id, safe_name, content_type, &payload)?;
    Ok((StatusCode::CREATED, Json(record)))
}

pub async fn download_attachment(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path((doc_id, att_id)): Path<(String, String)>,
    Query(query): Query<UserQuery>,
) -> AppResult<Response> {
    let actor = resolve_actor(&state, &headers, query.user_id.as_deref())?;
    let (record, bytes) =
        state
            .store
            .get_attachment_with_bytes(&doc_id, &att_id, &actor.id)?;
    let disposition = format!("attachment; filename=\"{}\"", record.filename);

    Ok((
        [
            (header::CONTENT_TYPE, record.content_type),
            (header::CONTENT_DISPOSITION, disposition),
            (
                header::HeaderName::from_static("x-content-type-options"),
                "nosniff".to_string(),
            ),
        ],
        bytes,
    )
        .into_response())
}

pub async fn delete_attachment(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path((doc_id, att_id)): Path<(String, String)>,
) -> AppResult<StatusCode> {
    let actor = resolve_actor(&state, &headers, None)?;
    state.store.delete_attachment(&doc_id, &att_id, &actor.id)?;
    Ok(StatusCode::NO_CONTENT)
}

// ────────────────────────── Revisions ──────────────────────────

pub async fn list_revisions(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(doc_id): Path<String>,
) -> AppResult<Json<Vec<RevisionRecord>>> {
    let actor = resolve_actor(&state, &headers, None)?;
    let _ = state.store.get_document_detail(&doc_id, &actor.id)?;
    Ok(Json(state.store.list_revisions(&doc_id)?))
}

pub async fn restore_revision(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path((doc_id, version)): Path<(String, u64)>,
) -> AppResult<Json<DocumentDetail>> {
    let actor = resolve_actor(&state, &headers, None)?;
    let restored = state.store.restore_revision(&doc_id, version, &actor)?;

    state
        .realtime
        .broadcast(
            &doc_id,
            WsServerEvent::DocUpdated {
                doc_id: restored.id.clone(),
                title: restored.title.clone(),
                header_html: restored.header_html.clone(),
                content_html: restored.content_html.clone(),
                footer_html: restored.footer_html.clone(),
                version: restored.version,
                updated_by: actor.id.clone(),
                updated_by_name: actor.name.clone(),
                updated_at: restored.updated_at.clone(),
            },
        )
        .await;

    Ok(Json(restored))
}

// ────────────────────────── WebSocket ──────────────────────────

pub async fn document_ws(
    ws: WebSocketUpgrade,
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(doc_id): Path<String>,
    Query(query): Query<UserQuery>,
) -> AppResult<Response> {
    let actor = resolve_actor(&state, &headers, query.user_id.as_deref())?;
    let _ = state.store.get_document_detail(&doc_id, &actor.id)?;

    let presence = PresenceUser {
        id: actor.id,
        name: actor.name,
        email: actor.email,
        avatar_color: actor.avatar_color,
    };

    Ok(ws.on_upgrade(move |socket| handle_ws_connection(socket, state, doc_id, presence)))
}

async fn handle_ws_connection(
    socket: WebSocket,
    state: Arc<AppState>,
    doc_id: String,
    user: PresenceUser,
) {
    let user_id = user.id.clone();
    let (conn_id, mut rx, initial_users) = state.realtime.join(&doc_id, user).await;
    let (mut ws_tx, mut ws_rx) = socket.split();

    let init_event = WsServerEvent::Presence {
        doc_id: doc_id.clone(),
        users: initial_users,
    };
    if let Ok(payload) = serde_json::to_string(&init_event) {
        let _ = ws_tx.send(Message::Text(payload.into())).await;
    }

    let send_task = tokio::spawn(async move {
        while let Ok(event) = rx.recv().await {
            let is_self_revoked = matches!(
                &event,
                WsServerEvent::AccessRevoked { target_user_id, .. } if target_user_id == &user_id
            );

            if let Ok(payload) = serde_json::to_string(&event) {
                if ws_tx.send(Message::Text(payload.into())).await.is_err() {
                    break;
                }
            }

            if is_self_revoked {
                let _ = ws_tx.send(Message::Close(None)).await;
                break;
            }
        }
    });

    let mut recv_task = tokio::spawn(async move {
        while let Some(msg) = ws_rx.next().await {
            match msg {
                Ok(Message::Close(_)) | Err(_) => break,
                Ok(_) => {}
            }
        }
    });

    tokio::select! {
        _ = send_task => {
            recv_task.abort();
        }
        _ = &mut recv_task => {}
    }

    state.realtime.leave(&doc_id, &conn_id).await;
}
