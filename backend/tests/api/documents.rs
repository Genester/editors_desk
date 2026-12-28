use axum::http::StatusCode;
use editors_desk_backend::router;
use serde_json::json;
use tower::ServiceExt;

use crate::support::{create_document, delete, get, json, json_request, send, setup, upload};

#[tokio::test]
async fn document_lifecycle() {
    let (state, _dir) = setup().await;
    let app = router(state.clone());
    let id = create_document(&state, "Draft one").await;

    let response = app.clone().oneshot(get("/api/documents")).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let documents = json(response).await;
    assert_eq!(documents.as_array().unwrap().len(), 1);
    assert_eq!(documents[0]["title"], "Draft one");
    assert_eq!(documents[0]["source_count"], 0);

    let response = app
        .clone()
        .oneshot(json_request(
            "PATCH",
            &format!("/api/documents/{id}"),
            json!({ "title": "Renamed" }),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(json(response).await["title"], "Renamed");

    let response = app
        .clone()
        .oneshot(delete(&format!("/api/documents/{id}")))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);

    let response = app.oneshot(get("/api/documents")).await.unwrap();
    assert_eq!(json(response).await.as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn document_detail_snapshots_titles_and_health() {
    let (state, _dir) = setup().await;
    let id = create_document(&state, "Detail").await;
    for name in ["a.txt", "b.txt"] {
        upload(&state, &id, name, "text/plain", b"words").await;
    }
    let (_, detail) = send(&state, get(&format!("/api/documents/{id}"))).await;
    assert_eq!(detail["document"]["source_count"], 2);
    assert_eq!(detail["sources"][0]["original_name"], "a.txt");
    assert_eq!(detail["sources"][1]["original_name"], "b.txt");

    let snapshots = format!("/api/documents/{id}/snapshots");
    let create = || json_request("POST", &snapshots, json!({ "reason": "manual" }));
    assert_eq!(send(&state, create()).await.0, StatusCode::BAD_REQUEST);
    let draft = json!({ "blocks": [{
        "id": "b", "block_type": "paragraph", "origin": "new", "sources": [],
        "content": { "type": "paragraph", "content": [{ "type": "text", "text": "x" }] }
    }] });
    let uri = format!("/api/documents/{id}/draft");
    assert_eq!(
        send(&state, json_request("PUT", &uri, draft)).await.0,
        StatusCode::OK
    );
    assert!(send(&state, create()).await.0.is_success());
    let (_, listed) = send(&state, get(&snapshots)).await;
    assert_eq!(listed[0]["reason"], "manual");
    assert_eq!(listed[0]["block_count"], 1);

    for title in ["  ".to_string(), "x".repeat(201)] {
        let request = json_request(
            "PATCH",
            &format!("/api/documents/{id}"),
            json!({ "title": title }),
        );
        assert_eq!(send(&state, request).await.0, StatusCode::BAD_REQUEST);
    }
    assert_eq!(
        send(&state, get("/api/documents/missing")).await.0,
        StatusCode::NOT_FOUND
    );

    let (status, health) = send(&state, get("/api/health")).await;
    assert_eq!((status, &health["status"]), (StatusCode::OK, &json!("ok")));
    assert_eq!(health["max_file_bytes"], state.config.max_file_bytes);
}
