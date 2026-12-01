pub mod db;
pub mod error;
pub mod handlers;
pub mod importer;
pub mod models;
pub mod realtime;
pub mod sanitize;

use std::{path::PathBuf, sync::Arc};

use axum::{
    Router,
    extract::DefaultBodyLimit,
    routing::{delete, get, patch, post},
};
use tower_http::{
    cors::{Any, CorsLayer},
    services::{ServeDir, ServeFile},
    trace::TraceLayer,
};

use crate::{db::Store, realtime::RealtimeHub};

pub struct AppState {
    pub store: Store,
    pub realtime: RealtimeHub,
}

impl AppState {
    pub fn new(db_path: PathBuf) -> Result<Arc<Self>, error::AppError> {
        let store = Store::open(&db_path)?;
        Ok(Arc::new(Self {
            store,
            realtime: RealtimeHub::new(),
        }))
    }
}

pub fn create_router(state: Arc<AppState>, static_dir: Option<PathBuf>) -> Router {
    let api_routes = Router::new()
        .route("/health", get(handlers::health))
        .route("/users", get(handlers::list_users).post(handlers::create_user))
        .route("/me", get(handlers::get_me))
        .route(
            "/documents",
            get(handlers::list_documents).post(handlers::create_document),
        )
        .route("/documents/import", post(handlers::import_document))
        .route(
            "/documents/{id}",
            get(handlers::get_document)
                .patch(handlers::update_document)
                .delete(handlers::delete_document),
        )
        .route("/documents/{id}/export", get(handlers::export_document))
        .route(
            "/documents/{id}/shares",
            get(handlers::list_shares).post(handlers::upsert_share),
        )
        .route(
            "/documents/{id}/shares/{user_id}",
            delete(handlers::remove_share),
        )
        .route(
            "/documents/{id}/comments",
            get(handlers::list_comments).post(handlers::create_comment),
        )
        .route(
            "/documents/{id}/comments/{comment_id}",
            patch(handlers::update_comment).delete(handlers::delete_comment),
        )
        .route(
            "/documents/{id}/comments/{comment_id}/replies",
            post(handlers::add_comment_reply),
        )
        .route(
            "/documents/{id}/comments/{comment_id}/replies/{reply_id}",
            delete(handlers::delete_comment_reply),
        )
        .route(
            "/documents/{id}/comments/{comment_id}/resolve",
            patch(handlers::resolve_comment),
        )
        .route(
            "/documents/{id}/attachments",
            post(handlers::upload_attachment),
        )
        .route(
            "/documents/{id}/attachments/{att_id}",
            get(handlers::download_attachment).delete(handlers::delete_attachment),
        )
        .route("/documents/{id}/revisions", get(handlers::list_revisions))
        .route(
            "/documents/{id}/revisions/{version}/restore",
            post(handlers::restore_revision),
        )
        .route("/documents/{id}/ws", get(handlers::document_ws));

    let mut router = Router::new()
        .nest("/api", api_routes)
        .layer(DefaultBodyLimit::max(16 * 1024 * 1024))
        .layer(
            CorsLayer::new()
                .allow_origin(Any)
                .allow_methods(Any)
                .allow_headers(Any),
        )
        .layer(TraceLayer::new_for_http())
        .with_state(state);

    if let Some(dir) = static_dir {
        if dir.exists() {
            let index = dir.join("index.html");
            let serve_dir = ServeDir::new(dir).fallback(ServeFile::new(index));
            router = router.fallback_service(serve_dir);
        }
    }

    router
}
