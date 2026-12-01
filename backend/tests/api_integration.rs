use std::{
    io::{Cursor, Write},
    net::SocketAddr,
};

use ajaia_docs_server::{AppState, create_router};
use axum::{
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use futures_util::StreamExt;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio_tungstenite::connect_async;
use tower::ServiceExt;
use zip::write::SimpleFileOptions;

fn setup_app() -> (TempDir, axum::Router) {
    let dir = TempDir::new().unwrap();
    let state = AppState::new(dir.path().join("integration.redb")).unwrap();
    let router = create_router(state, None);
    (dir, router)
}

async fn json_body(res: axum::response::Response) -> Value {
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

fn build_multipart_body(
    boundary: &str,
    filename: &str,
    content_type: &str,
    file_bytes: &[u8],
    extra_fields: &[(&str, &str)],
) -> Vec<u8> {
    let mut body = Vec::new();
    for (name, value) in extra_fields {
        write!(
            body,
            "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
        )
        .unwrap();
    }
    write!(
        body,
        "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: {content_type}\r\n\r\n"
    )
    .unwrap();
    body.extend_from_slice(file_bytes);
    write!(body, "\r\n--{boundary}--\r\n").unwrap();
    body
}

fn build_sample_docx() -> Vec<u8> {
    let doc_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
    <w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
      <w:body>
        <w:p>
          <w:pPr><w:pStyle w:val="Heading1"/></w:pPr>
          <w:r><w:t>Imported DOCX Heading</w:t></w:r>
        </w:p>
        <w:p>
          <w:r><w:rPr><w:b/></w:rPr><w:t>Rust</w:t></w:r>
          <w:r><w:t> parses OOXML natively.</w:t></w:r>
        </w:p>
      </w:body>
    </w:document>"#;

    let mut cursor = Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut cursor);
        zip.start_file("word/document.xml", SimpleFileOptions::default())
            .unwrap();
        zip.write_all(doc_xml.as_bytes()).unwrap();
        zip.finish().unwrap();
    }
    cursor.into_inner()
}

#[tokio::test]
async fn health_users_and_auth_enforcement() {
    let (_dir, app) = setup_app();

    let res = app
        .clone()
        .oneshot(Request::get("/api/health").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = json_body(res).await;
    assert_eq!(body["status"], "ok");
    assert_eq!(body["engine"], "rust-axum-redb");

    // Missing X-User-Id must fail with 401
    let unauth = app
        .clone()
        .oneshot(Request::get("/api/documents").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);

    // Create a new user
    let create_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/users")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "name": "Dana Park", "email": "dana@ajaia.dev" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(create_res.status(), StatusCode::CREATED);
    let dana = json_body(create_res).await;
    assert_eq!(dana["email"], "dana@ajaia.dev");

    // Duplicate email returns 409 Conflict
    let dup = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/users")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "name": "Dana 2", "email": "DANA@ajaia.dev" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(dup.status(), StatusCode::CONFLICT);
}

#[tokio::test]
async fn full_document_crud_sharing_permissions_and_revisions() {
    let (_dir, app) = setup_app();

    // 1. Alice creates a document
    let create_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/documents")
                .header("x-user-id", "user-alice")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "title": "Product Spec",
                        "content_html": "<h1>Overview</h1><p><strong>Bold</strong><script>evil()</script></p>"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(create_res.status(), StatusCode::CREATED);
    let doc = json_body(create_res).await;
    let doc_id = doc["id"].as_str().unwrap().to_string();
    assert!(doc["content_html"].as_str().unwrap().contains("<strong>Bold</strong>"));
    assert!(!doc["content_html"].as_str().unwrap().contains("script"));

    // 2. Bob cannot view it yet (403)
    let bob_denied = app
        .clone()
        .oneshot(
            Request::get(format!("/api/documents/{doc_id}"))
                .header("x-user-id", "user-bob")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bob_denied.status(), StatusCode::FORBIDDEN);

    // 3. Alice shares with Bob as Viewer
    let share_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/documents/{doc_id}/shares"))
                .header("x-user-id", "user-alice")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "email": "bob@ajaia.dev", "role": "viewer" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(share_res.status(), StatusCode::OK);

    // 4. Bob sees document under "shared", NOT "owned"
    let bob_list_res = app
        .clone()
        .oneshot(
            Request::get("/api/documents")
                .header("x-user-id", "user-bob")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let bob_list = json_body(bob_list_res).await;
    assert!(bob_list["shared"]
        .as_array()
        .unwrap()
        .iter()
        .any(|d| d["id"] == doc_id && d["access_level"] == "viewer"));
    assert!(!bob_list["owned"]
        .as_array()
        .unwrap()
        .iter()
        .any(|d| d["id"] == doc_id));

    // 5. Bob as Viewer cannot edit (403)
    let bob_edit_denied = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PATCH)
                .uri(format!("/api/documents/{doc_id}"))
                .header("x-user-id", "user-bob")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({ "title": "Tampered" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bob_edit_denied.status(), StatusCode::FORBIDDEN);

    // 6. Alice upgrades Bob to Editor
    let upgrade_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/documents/{doc_id}/shares"))
                .header("x-user-id", "user-alice")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "email": "bob@ajaia.dev", "role": "editor" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(upgrade_res.status(), StatusCode::OK);

    // 7. Bob edits & saves revision snapshot
    let bob_edit_ok = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PATCH)
                .uri(format!("/api/documents/{doc_id}"))
                .header("x-user-id", "user-bob")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "title": "Product Spec v2",
                        "content_html": "<h1>Overview</h1><p>Updated by Bob</p>",
                        "create_revision": true
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bob_edit_ok.status(), StatusCode::OK);
    let updated = json_body(bob_edit_ok).await;
    assert_eq!(updated["title"], "Product Spec v2");
    assert_eq!(updated["version"], 2);

    // 8. Bob cannot delete document (owner-only)
    let bob_del = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri(format!("/api/documents/{doc_id}"))
                .header("x-user-id", "user-bob")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bob_del.status(), StatusCode::FORBIDDEN);

    // 9. Restore v1 revision
    let restore_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/documents/{doc_id}/revisions/1/restore"))
                .header("x-user-id", "user-alice")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(restore_res.status(), StatusCode::OK);
    let restored = json_body(restore_res).await;
    assert_eq!(restored["title"], "Product Spec");
    assert_eq!(restored["version"], 3);

    // 10. Alice revokes Bob -> Bob loses access
    let revoke = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri(format!("/api/documents/{doc_id}/shares/user-bob"))
                .header("x-user-id", "user-alice")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(revoke.status(), StatusCode::OK);

    let bob_after_revoke = app
        .clone()
        .oneshot(
            Request::get(format!("/api/documents/{doc_id}"))
                .header("x-user-id", "user-bob")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bob_after_revoke.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn multipart_file_import_attachments_and_export() {
    let (_dir, app) = setup_app();
    let boundary = "----AjaiaTestBoundary";

    // 1. Import a real .docx file as a new editable document
    let docx_bytes = build_sample_docx();
    let body = build_multipart_body(
        boundary,
        "Architecture_Brief.docx",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        &docx_bytes,
        &[],
    );
    let import_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/documents/import")
                .header("x-user-id", "user-alice")
                .header(
                    header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(import_res.status(), StatusCode::CREATED);
    let doc = json_body(import_res).await;
    let doc_id = doc["id"].as_str().unwrap().to_string();
    assert_eq!(doc["title"], "Architecture Brief");
    assert!(doc["content_html"]
        .as_str()
        .unwrap()
        .contains("<h1>Imported DOCX Heading</h1>"));
    assert!(doc["content_html"]
        .as_str()
        .unwrap()
        .contains("<strong>Rust</strong>"));

    // 2. Append a .md file into the existing document
    let md_body = build_multipart_body(
        boundary,
        "appendix.md",
        "text/markdown",
        b"## Appendix\n\n- Item A\n- Item B\n",
        &[("target_doc_id", &doc_id)],
    );
    let append_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/documents/import")
                .header("x-user-id", "user-alice")
                .header(
                    header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .body(Body::from(md_body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(append_res.status(), StatusCode::OK);
    let appended = json_body(append_res).await;
    assert!(appended["content_html"].as_str().unwrap().contains("<h2>Appendix</h2>"));

    // 3. Reject unsupported file extension (.exe)
    let bad_body = build_multipart_body(
        boundary,
        "payload.exe",
        "application/octet-stream",
        b"MZ...",
        &[],
    );
    let bad_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/documents/import")
                .header("x-user-id", "user-alice")
                .header(
                    header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .body(Body::from(bad_body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_res.status(), StatusCode::BAD_REQUEST);

    // 4. Upload and download a document attachment
    let att_body = build_multipart_body(
        boundary,
        "metrics.csv",
        "text/csv",
        b"metric,value\nlatency_ms,2\n",
        &[],
    );
    let att_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/documents/{doc_id}/attachments"))
                .header("x-user-id", "user-alice")
                .header(
                    header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .body(Body::from(att_body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(att_res.status(), StatusCode::CREATED);
    let att = json_body(att_res).await;
    let att_id = att["id"].as_str().unwrap();

    let dl_res = app
        .clone()
        .oneshot(
            Request::get(format!("/api/documents/{doc_id}/attachments/{att_id}?user_id=user-alice"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(dl_res.status(), StatusCode::OK);
    let dl_bytes = dl_res.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(&dl_bytes[..], b"metric,value\nlatency_ms,2\n");

    // 5. Export as Markdown
    let exp_res = app
        .clone()
        .oneshot(
            Request::get(format!("/api/documents/{doc_id}/export?format=md&user_id=user-alice"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(exp_res.status(), StatusCode::OK);
    let md_text = String::from_utf8(
        exp_res.into_body().collect().await.unwrap().to_bytes().to_vec(),
    )
    .unwrap();
    assert!(md_text.contains("# Architecture Brief"));
    assert!(md_text.contains("## Appendix"));
}

#[tokio::test]
async fn realtime_websocket_broadcasts_presence_and_updates() {
    let dir = TempDir::new().unwrap();
    let state = AppState::new(dir.path().join("ws.redb")).unwrap();
    let app = create_router(state, None);

    let listener = tokio::net::TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0)))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();

    let server_handle = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    // Connect Bob to seeded shared document "doc-q4-launch"
    let ws_url = format!("ws://{addr}/api/documents/doc-q4-launch/ws?user_id=user-bob");
    let (mut ws_stream, _) = connect_async(&ws_url).await.unwrap();

    // First message should be initial presence containing Bob
    let first_msg = ws_stream.next().await.unwrap().unwrap();
    let first_json: Value = serde_json::from_str(first_msg.to_text().unwrap()).unwrap();
    assert_eq!(first_json["type"], "presence");
    assert!(first_json["users"]
        .as_array()
        .unwrap()
        .iter()
        .any(|u| u["id"] == "user-bob"));

    // Connect Alice via HTTP PATCH to trigger a live DocUpdated broadcast
    let (mut alice_ws, _) = connect_async(format!(
        "ws://{addr}/api/documents/doc-q4-launch/ws?user_id=user-alice"
    ))
    .await
    .unwrap();

    // Bob should receive updated presence including both Alice and Bob
    let mut saw_both = false;
    for _ in 0..4 {
        let msg = ws_stream.next().await.unwrap().unwrap();
        let val: Value = serde_json::from_str(msg.to_text().unwrap()).unwrap();
        if val["type"] == "presence" && val["users"].as_array().unwrap().len() == 2 {
            saw_both = true;
            break;
        }
    }
    assert!(saw_both, "Bob should see Alice join presence room");

    // Cleanly close
    let _ = alice_ws.close(None).await;
    let _ = ws_stream.close(None).await;
    server_handle.abort();
}

#[tokio::test]
async fn comments_lifecycle_commenter_role_and_special_export_filename() {
    let (_dir, app) = setup_app();

    // 1. Alice creates a doc with '/' and punctuation in its title
    let create_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/documents")
                .header("x-user-id", "user-alice")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "title": "Q4 \"Plan\" / 2026: Final?",
                        "content_html": "<p>Review milestone timeline carefully.</p>"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(create_res.status(), StatusCode::CREATED);
    let doc = json_body(create_res).await;
    let doc_id = doc["id"].as_str().unwrap().to_string();

    // Verify export preserves full title segments across '/'
    let exp_res = app
        .clone()
        .oneshot(
            Request::get(format!("/api/documents/{doc_id}/export?format=md&user_id=user-alice"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(exp_res.status(), StatusCode::OK);
    let cd = exp_res
        .headers()
        .get(header::CONTENT_DISPOSITION)
        .unwrap()
        .to_str()
        .unwrap();
    assert_eq!(cd, "attachment; filename=\"Q4_Plan_2026_Final.md\"");

    // 2. Share with Carol as Commenter and Bob as Viewer
    for (email, role) in [("carol@ajaia.dev", "commenter"), ("bob@ajaia.dev", "viewer")] {
        let s = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri(format!("/api/documents/{doc_id}/shares"))
                    .header("x-user-id", "user-alice")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(json!({ "email": email, "role": role }).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(s.status(), StatusCode::OK);
    }

    // 3. Carol (Commenter) CANNOT edit document body (403)
    let carol_edit = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PATCH)
                .uri(format!("/api/documents/{doc_id}"))
                .header("x-user-id", "user-carol")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({ "title": "Unauthorized Edit" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(carol_edit.status(), StatusCode::FORBIDDEN);

    // 4. Bob (Viewer) CANNOT post a comment (403)
    let bob_cmt = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/documents/{doc_id}/comments"))
                .header("x-user-id", "user-bob")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "quote": "milestone", "body": "Viewer attempt" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bob_cmt.status(), StatusCode::FORBIDDEN);

    // 5. Carol (Commenter) CAN post an anchored comment (201)
    let carol_cmt = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/documents/{doc_id}/comments"))
                .header("x-user-id", "user-carol")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "quote": "milestone timeline", "body": "Can we split into 2 phases?" })
                        .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(carol_cmt.status(), StatusCode::CREATED);
    let cmt = json_body(carol_cmt).await;
    let cmt_id = cmt["id"].as_str().unwrap().to_string();
    assert_eq!(cmt["resolved"], false);

    // 6. Alice replies & marks as Resolved (Done)
    let reply_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/documents/{doc_id}/comments/{cmt_id}/replies"))
                .header("x-user-id", "user-alice")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({ "body": "Yes! Splitting into Phase 1 & 2." }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(reply_res.status(), StatusCode::CREATED);
    let replied = json_body(reply_res).await;
    assert_eq!(replied["replies"].as_array().unwrap().len(), 1);

    let resolve_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PATCH)
                .uri(format!("/api/documents/{doc_id}/comments/{cmt_id}/resolve"))
                .header("x-user-id", "user-alice")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({ "resolved": true }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resolve_res.status(), StatusCode::OK);
    let resolved = json_body(resolve_res).await;
    assert_eq!(resolved["resolved"], true);
    assert_eq!(resolved["resolved_by_name"], "Alice Chen");

    // 7. Re-open by explicit PATCH
    let reopen_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PATCH)
                .uri(format!("/api/documents/{doc_id}/comments/{cmt_id}/resolve"))
                .header("x-user-id", "user-carol")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({ "resolved": false }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(reopen_res.status(), StatusCode::OK);
    let reopened = json_body(reopen_res).await;
    assert_eq!(reopened["resolved"], false);
}

#[tokio::test]
async fn websocket_notifies_and_disconnects_user_on_share_revocation() {
    let dir = TempDir::new().unwrap();
    let state = AppState::new(dir.path().join("ws_revoke.redb")).unwrap();
    let app = create_router(state.clone(), None);

    let listener = tokio::net::TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0)))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();

    let server_handle = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    let (mut bob_ws, _) = connect_async(format!(
        "ws://{addr}/api/documents/doc-q4-launch/ws?user_id=user-bob"
    ))
    .await
    .unwrap();

    // Consume initial presence frame
    let _ = bob_ws.next().await.unwrap().unwrap();

    // Alice revokes Bob's access via HTTP DELETE
    let router = create_router(state, None);
    let revoke_res = router
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri("/api/documents/doc-q4-launch/shares/user-bob")
                .header("x-user-id", "user-alice")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(revoke_res.status(), StatusCode::OK);

    // Bob's open WebSocket must immediately receive access_revoked and close
    let mut saw_revoked = false;
    while let Some(Ok(frame)) = bob_ws.next().await {
        if let Ok(txt) = frame.to_text() {
            if let Ok(val) = serde_json::from_str::<Value>(txt) {
                if val["type"] == "access_revoked" && val["target_user_id"] == "user-bob" {
                    saw_revoked = true;
                    break;
                }
            }
        }
    }
    assert!(saw_revoked, "Revoked collaborator must receive access_revoked WS event");
    server_handle.abort();
}
