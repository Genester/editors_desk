use axum::{
    Router,
    extract::DefaultBodyLimit,
    http::{HeaderValue, Method, header},
    middleware,
    routing::{get, post, put},
};
use tower_http::{cors::CorsLayer, trace::TraceLayer};

use crate::state::AppState;

pub mod ai;
pub mod documents;
pub mod draft;
pub mod export;
mod guard;
pub mod health;
pub mod settings;
pub mod sources;
#[cfg(feature = "embed-ui")]
pub mod ui;

pub fn router(state: AppState) -> Router {
    let cors = CorsLayer::new()
        .allow_origin([
            HeaderValue::from_static("http://localhost:5173"),
            HeaderValue::from_static("http://127.0.0.1:5173"),
            HeaderValue::from_static("http://localhost:3000"),
            HeaderValue::from_static("http://127.0.0.1:3000"),
        ])
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([header::CONTENT_TYPE, header::ACCEPT]);

    let router = Router::new()
        .route("/api/health", get(health::health))
        .route(
            "/api/documents",
            get(documents::list).post(documents::create),
        )
        .route(
            "/api/documents/{id}",
            get(documents::get_one)
                .patch(documents::rename)
                .delete(documents::delete_one),
        )
        .route(
            "/api/documents/{id}/sources",
            get(sources::list).post(sources::upload),
        )
        .route(
            "/api/sources/{id}",
            get(sources::get_one)
                .patch(sources::update)
                .delete(sources::delete_one),
        )
        .route("/api/sources/{id}/file", get(sources::file))
        .route("/api/sources/{id}/extraction", get(sources::extraction))
        .route("/api/sources/{id}/retry", post(sources::retry))
        .route(
            "/api/documents/{id}/draft",
            get(draft::get_draft).put(draft::save_draft),
        )
        .route(
            "/api/documents/{id}/export/markdown",
            get(export::markdown_export),
        )
        .route("/api/documents/{id}/export/docx", get(export::docx_export))
        .route("/api/documents/{id}/export/pdf", get(export::pdf_export))
        .route(
            "/api/documents/{id}/snapshots",
            get(draft::list_snapshots).post(draft::create_snapshot),
        )
        .route(
            "/api/documents/{id}/snapshots/{snapshot_id}/restore",
            post(draft::restore_snapshot),
        )
        .route("/api/documents/{id}/ai/organize", post(ai::organize))
        .route("/api/documents/{id}/ai/draft", post(ai::generate))
        .route("/api/documents/{id}/ai/questions", post(ai::questions))
        .route("/api/documents/{id}/ai/rewrite", post(ai::rewrite))
        .route("/api/settings/providers", get(settings::list_providers))
        .route(
            "/api/settings/providers/{capability}",
            put(settings::upsert_provider).delete(settings::delete_provider),
        )
        .route(
            "/api/settings/providers/{capability}/test",
            post(settings::test_provider),
        )
        .route("/api/settings/media", get(settings::media_status));

    #[cfg(feature = "embed-ui")]
    let router = router.fallback(get(ui::serve));

    router
        .layer(DefaultBodyLimit::max(25 * 1024 * 1024))
        .layer(cors)
        .layer(middleware::from_fn_with_state(state.clone(), guard::check))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}
