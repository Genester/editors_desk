use axum::{
    body::Body,
    http::{StatusCode, Uri, header},
    response::{IntoResponse, Response},
};

#[derive(rust_embed::RustEmbed)]
#[folder = "static/"]
struct Assets;

/// Serve the embedded frontend; unknown non-API paths fall back to index.html
/// so client-side routing works.
pub async fn serve(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    if path == "api" || path.starts_with("api/") {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    }

    let asset_path = if path.is_empty() { "index.html" } else { path };
    let served_path = if Assets::get(asset_path).is_some() {
        asset_path
    } else {
        "index.html"
    };

    match Assets::get(served_path) {
        Some(file) => {
            let mime = mime_guess::from_path(served_path)
                .first_or_octet_stream()
                .to_string();
            let mut response = (
                [(header::CONTENT_TYPE, mime)],
                Body::from(file.data.to_vec()),
            )
                .into_response();
            response
                .headers_mut()
                .insert(header::CACHE_CONTROL, "no-cache".parse().unwrap());
            response
        }
        None => (StatusCode::NOT_FOUND, "UI assets are missing").into_response(),
    }
}
