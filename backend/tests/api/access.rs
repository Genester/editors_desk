use axum::{
    body::Body,
    http::{Request, StatusCode, header},
};
use editors_desk_backend::router;
use serde_json::json;
use tower::ServiceExt;

use crate::support::{get, json, json_request, setup, setup_with};

#[tokio::test]
async fn rejects_requests_from_other_websites() {
    let (state, _dir) = setup().await;

    let rebound = Request::builder()
        .uri("/api/documents")
        .header(header::HOST, "evil.example")
        .body(Body::empty())
        .unwrap();
    let response = router(state.clone()).oneshot(rebound).await.unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);

    let mut cross_site = json_request("POST", "/api/documents", json!({ "title": "x" }));
    cross_site
        .headers_mut()
        .insert(header::HOST, "127.0.0.1:8080".parse().unwrap());
    cross_site
        .headers_mut()
        .insert(header::ORIGIN, "https://evil.example".parse().unwrap());
    let response = router(state.clone()).oneshot(cross_site).await.unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);

    let documents = json(router(state).oneshot(get("/api/documents")).await.unwrap()).await;
    assert_eq!(documents.as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn accepts_configured_host() {
    let (state, _dir) =
        setup_with(|config| config.allowed_hosts = vec!["desk.example.ts.net".to_string()]).await;
    let request = Request::builder()
        .uri("/api/documents")
        .header(header::HOST, "desk.example.ts.net")
        .header(header::ORIGIN, "https://desk.example.ts.net")
        .body(Body::empty())
        .unwrap();
    let response = router(state).oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}
