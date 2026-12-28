use axum::http::StatusCode;
use editors_desk_backend::router;
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::support::{
    create_document, delete, get, json, json_request, send, setup, upload, wait_for_source,
};

#[tokio::test]
async fn cloud_provider_requires_consent() {
    let (state, _dir) = setup().await;
    let id = create_document(&state, "Scan").await;

    let response = router(state.clone())
        .oneshot(json_request(
            "PUT",
            "/api/settings/providers/vision",
            json!({
                "base_url": "https://api.example.com/v1",
                "model": "vision-model",
                "consent": false
            }),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(json(response).await["consent"], false);

    let image = image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
        4,
        4,
        image::Rgb([255, 255, 255]),
    ));
    let mut png = Vec::new();
    image
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();

    let response = upload(&state, &id, "scan.png", "image/png", &png).await;
    assert_eq!(response.status(), StatusCode::ACCEPTED);
    let sources = json(response).await;
    let source_id = sources[0]["id"].as_str().unwrap().to_string();

    let source = wait_for_source(&state, &source_id).await;
    assert_eq!(source["status"], "failed");
    assert!(
        source["error"]
            .as_str()
            .unwrap()
            .to_lowercase()
            .contains("consent"),
        "unexpected error: {}",
        source["error"]
    );
}

#[tokio::test]
async fn changing_provider_server_drops_key_and_consent() {
    let (state, _dir) = setup().await;
    let save = async |body: Value| {
        let request = json_request("PUT", "/api/settings/providers/chat", body);
        json(router(state.clone()).oneshot(request).await.unwrap()).await
    };
    let first = json!({
        "base_url": "https://api.first.example/v1",
        "model": "m",
        "api_key": "first-key",
        "consent": true
    });
    save(first.clone()).await;

    // Same server, different path and model: nothing to re-confirm.
    let same = save(json!({ "base_url": "https://api.first.example/v2", "model": "n" })).await;
    assert_eq!(
        (&same["has_key"], &same["consent"]),
        (&json!(true), &json!(true))
    );

    let moved = save(json!({ "base_url": "https://other.example/v1", "model": "m" })).await;
    assert_eq!(
        (&moved["has_key"], &moved["consent"]),
        (&json!(false), &json!(false))
    );

    // Consent for the new server does not bring the old key back.
    save(first).await;
    save(json!({ "base_url": "https://other.example/v1", "model": "m", "consent": true })).await;
    let config = editors_desk_backend::providers::chat_config(&state)
        .await
        .unwrap();
    assert_eq!(config.base_url, "https://other.example/v1");
    assert_eq!(config.api_key, None);
}

#[tokio::test]
async fn providers_can_be_listed_and_deleted() {
    let (state, _dir) = setup().await;
    let uri = "/api/settings/providers/chat";
    let body = json!({
        "base_url": "http://127.0.0.1:9/v1", "model": "m", "api_key": "secret-key"
    });
    send(&state, json_request("PUT", uri, body)).await;

    let (_, listed) = send(&state, get("/api/settings/providers")).await;
    assert_eq!(listed[0]["capability"], "chat");
    assert_eq!(listed[0]["has_key"], true);
    assert!(!listed.to_string().contains("secret-key"));

    assert_eq!(send(&state, delete(uri)).await.0, StatusCode::NO_CONTENT);
    let (_, listed) = send(&state, get("/api/settings/providers")).await;
    assert_eq!(listed, json!([]));
    assert_eq!(send(&state, delete(uri)).await.0, StatusCode::NOT_FOUND);

    for (uri, body) in [
        (
            uri,
            json!({ "base_url": "ftp://example.com", "model": "m" }),
        ),
        (uri, json!({ "base_url": "not a url", "model": "m" })),
        (
            uri,
            json!({ "base_url": "http://127.0.0.1/v1", "model": " " }),
        ),
        (
            "/api/settings/providers/other",
            json!({ "base_url": "http://127.0.0.1/v1", "model": "m" }),
        ),
    ] {
        let (status, _) = send(&state, json_request("PUT", uri, body.clone())).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{uri} {body}");
    }
}
