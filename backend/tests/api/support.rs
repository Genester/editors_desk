//! Helpers shared by the API tests.

use axum::{
    body::Body,
    http::{Request, StatusCode, header},
};
use editors_desk_backend::{config::Config, init_state, jobs, router, state::AppState};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

pub async fn setup() -> (AppState, tempfile::TempDir) {
    setup_with(|_| {}).await
}

pub async fn setup_with(mutate: impl FnOnce(&mut Config)) -> (AppState, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let mut config = Config::for_test(dir.path().join("data"));
    mutate(&mut config);
    let state = init_state(config).await.unwrap();
    jobs::spawn_worker(state.clone());
    (state, dir)
}

pub fn get(uri: &str) -> Request<Body> {
    Request::builder()
        .method("GET")
        .uri(uri)
        .body(Body::empty())
        .unwrap()
}

pub fn delete(uri: &str) -> Request<Body> {
    Request::builder()
        .method("DELETE")
        .uri(uri)
        .body(Body::empty())
        .unwrap()
}

pub fn json_request(method: &str, uri: &str, body: Value) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

pub async fn bytes(response: axum::response::Response) -> Vec<u8> {
    response
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes()
        .to_vec()
}

pub async fn text(response: axum::response::Response) -> String {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    String::from_utf8(bytes.to_vec()).unwrap()
}

pub async fn json(response: axum::response::Response) -> Value {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

pub async fn create_document(state: &AppState, title: &str) -> String {
    let response = router(state.clone())
        .oneshot(json_request(
            "POST",
            "/api/documents",
            json!({ "title": title }),
        ))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::CREATED);
    json(response).await["id"].as_str().unwrap().to_string()
}

pub async fn upload(
    state: &AppState,
    document_id: &str,
    filename: &str,
    content_type: &str,
    bytes: &[u8],
) -> axum::response::Response {
    let boundary = "TESTBOUNDARY";
    let mut body = Vec::new();
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: {content_type}\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

    router(state.clone())
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/documents/{document_id}/sources"))
                .header(
                    header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap()
}

pub async fn wait_for_source(state: &AppState, source_id: &str) -> Value {
    for _ in 0..100 {
        let response = router(state.clone())
            .oneshot(get(&format!("/api/sources/{source_id}")))
            .await
            .unwrap();
        let source = json(response).await;
        if source["status"] != "processing" {
            return source;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    panic!("source did not finish processing");
}

pub async fn extraction(state: &AppState, source_id: &str) -> Value {
    let response = router(state.clone())
        .oneshot(get(&format!("/api/sources/{source_id}/extraction")))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    json(response).await
}

pub async fn send(state: &AppState, request: Request<Body>) -> (StatusCode, Value) {
    let response = router(state.clone()).oneshot(request).await.unwrap();
    let status = response.status();
    let body = bytes(response).await;
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

pub fn png() -> Vec<u8> {
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(4, 4)
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    png.into_inner()
}
