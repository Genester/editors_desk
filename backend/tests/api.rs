use axum::{
    body::Body,
    http::{Request, StatusCode, header},
};
use editors_desk_backend::{config::Config, init_state, jobs, router, state::AppState};
use http_body_util::BodyExt;
use serde_json::Value;
use tower::ServiceExt;

async fn setup() -> (AppState, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let config = Config::for_test(dir.path().join("data"));
    let state = init_state(config).await.unwrap();
    jobs::spawn_worker(state.clone());
    (state, dir)
}

async fn json(response: axum::response::Response) -> Value {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

fn get(uri: &str) -> Request<Body> {
    Request::builder()
        .method("GET")
        .uri(uri)
        .body(Body::empty())
        .unwrap()
}

fn delete(uri: &str) -> Request<Body> {
    Request::builder()
        .method("DELETE")
        .uri(uri)
        .body(Body::empty())
        .unwrap()
}

async fn create_document(state: &AppState, title: &str) -> String {
    let response = router(state.clone())
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/documents")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(format!(r#"{{"title":"{title}"}}"#)))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::CREATED);
    json(response).await["id"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn document_lifecycle() {
    let (state, _dir) = setup().await;
    let app = router(state.clone());
    let id = create_document(&state, "Draft one").await;

    let response = app
        .clone()
        .oneshot(get("/api/documents"))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let documents = json(response).await;
    assert_eq!(documents.as_array().unwrap().len(), 1);
    assert_eq!(documents[0]["title"], "Draft one");
    assert_eq!(documents[0]["source_count"], 0);

    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PATCH")
                .uri(format!("/api/documents/{id}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"title":"Renamed"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(json(response).await["title"], "Renamed");

    let response = app
        .clone()
        .oneshot(
            delete(&format!("/api/documents/{id}")),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);

    let response = app
        .oneshot(get("/api/documents"))
        .await
        .unwrap();
    assert_eq!(json(response).await.as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn upload_text_and_extract() {
    let (state, _dir) = setup().await;
    let id = create_document(&state, "Notes").await;

    let boundary = "TESTBOUNDARY";
    let body = format!(
        "--{boundary}\r\n\
         Content-Disposition: form-data; name=\"file\"; filename=\"notes.txt\"\r\n\
         Content-Type: text/plain\r\n\r\n\
         Hello from notes.\r\n\r\nSecond paragraph.\r\n\
         --{boundary}--\r\n"
    );

    let response = router(state.clone())
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/documents/{id}/sources"))
                .header(
                    header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::ACCEPTED);
    let sources = json(response).await;
    let source = &sources[0];
    assert_eq!(source["seq_no"], 1);
    assert!(matches!(
        source["status"].as_str(),
        Some("processing") | Some("ready")
    ));
    let source_id = source["id"].as_str().unwrap().to_string();

    let mut status = String::new();
    for _ in 0..50 {
        let response = router(state.clone())
            .oneshot(
                get(&format!("/api/sources/{source_id}")),
            )
            .await
            .unwrap();
        let source = json(response).await;
        status = source["status"].as_str().unwrap().to_string();
        if status != "processing" {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert_eq!(status, "ready");

    let response = router(state.clone())
        .oneshot(
            get(&format!("/api/sources/{source_id}/extraction")),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let extraction = json(response).await;
    assert_eq!(
        extraction["text"],
        "Hello from notes.\n\nSecond paragraph."
    );
    assert_eq!(extraction["method"], "text");
}

#[tokio::test]
async fn rejects_unsupported_source_types() {
    let (state, _dir) = setup().await;
    let id = create_document(&state, "Notes").await;

    let boundary = "TESTBOUNDARY";
    let body = format!(
        "--{boundary}\r\n\
         Content-Disposition: form-data; name=\"file\"; filename=\"scan.png\"\r\n\
         Content-Type: image/png\r\n\r\n\
         \x00fake png bytes\r\n\
         --{boundary}--\r\n"
    );

    let response = router(state)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/documents/{id}/sources"))
                .header(
                    header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::NOT_IMPLEMENTED);
}
