use std::{net::SocketAddr, path::PathBuf};

use ajaia_docs_server::{AppState, create_router};
use tracing_subscriber::{EnvFilter, fmt};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("ajaia_docs_server=info,tower_http=info")),
        )
        .init();

    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(3001);

    let data_dir = std::env::var("DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("./data"));
    let db_path = data_dir.join("ajaia-docs.redb");

    let static_dir = std::env::var("STATIC_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("../frontend/dist"));

    let state = AppState::new(db_path.clone())?;
    let static_opt = if static_dir.exists() {
        tracing::info!("Serving frontend static bundle from {:?}", static_dir);
        Some(static_dir)
    } else {
        tracing::info!(
            "Static frontend directory {:?} not found; running in API-only mode.",
            static_dir
        );
        None
    };

    let app = create_router(state, static_opt);
    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    tracing::info!(
        "Ajaia Docs Rust server listening on http://127.0.0.1:{} (DB: {:?})",
        port,
        db_path
    );

    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}
