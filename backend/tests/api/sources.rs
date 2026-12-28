use axum::{
    Json, Router,
    http::{StatusCode, header},
    routing::post,
};
use editors_desk_backend::router;
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::support::{
    create_document, delete, extraction, get, json, json_request, png, send, setup, setup_with,
    text, upload, wait_for_source,
};

#[tokio::test]
async fn upload_text_and_extract() {
    let (state, _dir) = setup().await;
    let id = create_document(&state, "Notes").await;

    let response = upload(
        &state,
        &id,
        "notes.txt",
        "text/plain",
        b"Hello from notes.\r\n\r\nSecond paragraph.\r\n",
    )
    .await;

    assert_eq!(response.status(), StatusCode::ACCEPTED);
    let sources = json(response).await;
    let source_id = sources[0]["id"].as_str().unwrap().to_string();
    assert_eq!(sources[0]["seq_no"], 1);

    let source = wait_for_source(&state, &source_id).await;
    assert_eq!(source["status"], "ready");

    let extraction = extraction(&state, &source_id).await;
    assert_eq!(extraction["text"], "Hello from notes.\n\nSecond paragraph.");
    assert_eq!(extraction["method"], "text");
}

#[tokio::test]
async fn image_upload_uses_vision_provider() {
    let (state, _dir) = setup().await;
    let id = create_document(&state, "Scan").await;

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let mock = Router::new().route(
        "/v1/chat/completions",
        post(|Json(body): Json<Value>| async move {
            let content = &body["messages"][1]["content"];
            if let Some(parts) = content.as_array() {
                assert_eq!(parts[1]["type"], "image_url");
                assert!(
                    parts[1]["image_url"]["url"]
                        .as_str()
                        .unwrap()
                        .starts_with("data:image/jpeg;base64,")
                );
            }
            Json(json!({
                "choices": [ { "message": { "content": "Mock OCR text from image" } } ]
            }))
        }),
    );
    tokio::spawn(async move {
        axum::serve(listener, mock).await.unwrap();
    });

    let base_url = format!("http://{address}/v1");
    let response = router(state.clone())
        .oneshot(json_request(
            "PUT",
            "/api/settings/providers/vision",
            json!({
                "base_url": base_url,
                "model": "mock-vision",
                "api_key": "test-key",
                "consent": true
            }),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let provider = json(response).await;
    assert_eq!(provider["has_key"], true);
    assert_eq!(provider["consent"], true);
    assert_eq!(provider["local"], true);

    let image = image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
        8,
        8,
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
    assert_eq!(source["status"], "ready");

    let extraction = extraction(&state, &source_id).await;
    assert_eq!(extraction["text"], "Mock OCR text from image");
    assert_eq!(extraction["method"], "ocr");
    assert_eq!(extraction["model"], "mock-vision");

    let response = router(state.clone())
        .oneshot(json_request(
            "POST",
            "/api/settings/providers/vision/test",
            json!({}),
        ))
        .await
        .unwrap();
    let result = json(response).await;
    assert_eq!(result["ok"], true);
}

#[tokio::test]
async fn image_upload_without_provider_fails_clearly() {
    let (state, _dir) = setup().await;
    let id = create_document(&state, "Scan").await;

    let image =
        image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(4, 4, image::Rgb([0, 0, 0])));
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
            .contains("No vision provider"),
        "unexpected error: {}",
        source["error"]
    );
}

#[tokio::test]
async fn source_numbers_are_not_reused_after_deletion() {
    let (state, _dir) = setup().await;
    let document = create_document(&state, "Numbers").await;
    let first = json(upload(&state, &document, "a.txt", "text/plain", b"alpha beta").await).await;
    let first_id = first[0]["id"].as_str().unwrap().to_string();
    wait_for_source(&state, &first_id).await;

    let uri = format!("/api/documents/{document}/draft");
    let draft = json!({ "blocks": [{
        "id": "block-1",
        "block_type": "paragraph",
        "origin": "source",
        "sources": [1],
        "provenance_locked": true,
        "content": { "type": "paragraph", "content": [{ "type": "text", "text": "alpha beta" }] }
    }] });
    router(state.clone())
        .oneshot(json_request("PUT", &uri, draft.clone()))
        .await
        .unwrap();
    router(state.clone())
        .oneshot(delete(&format!("/api/sources/{first_id}")))
        .await
        .unwrap();

    let second = json(upload(&state, &document, "b.txt", "text/plain", b"zebra").await).await;
    assert_eq!(second[0]["seq_no"], 2);

    let saved = json(
        router(state)
            .oneshot(json_request("PUT", &uri, draft))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(saved["blocks"][0]["sources"][0]["seq_no"], 1);
    assert_eq!(saved["blocks"][0]["sources"][0]["resolved"], false);
}

#[tokio::test]
async fn text_sources_are_never_served_as_html() {
    let (state, _dir) = setup().await;
    let document = create_document(&state, "Types").await;
    let html = b"<!DOCTYPE html><script>alert(1)</script>";

    for (name, expected) in [
        ("a.txt", "text/plain; charset=utf-8"),
        ("a.md", "text/markdown; charset=utf-8"),
    ] {
        let source = json(upload(&state, &document, name, "text/html", html).await).await;
        let id = source[0]["id"].as_str().unwrap();
        // Uploads from before the fix have the sniffed type stored.
        sqlx::query("UPDATE sources SET mime = 'text/html' WHERE id = ?1")
            .bind(id)
            .execute(&state.pool)
            .await
            .unwrap();

        let response = router(state.clone())
            .oneshot(get(&format!("/api/sources/{id}/file")))
            .await
            .unwrap();
        assert_eq!(response.headers()[header::CONTENT_TYPE], expected);
        assert_eq!(response.headers()["x-content-type-options"], "nosniff");
    }
}

#[tokio::test]
async fn uploads_that_cannot_be_used_are_rejected() {
    let (state, _dir) = setup_with(|config| {
        config.max_file_bytes = 100;
        config.max_sources_per_document = 1;
    })
    .await;
    let id = create_document(&state, "Uploads").await;

    let long = [b'a'; 101];
    for (name, content, status, message) in [
        ("a.exe", &b"MZ"[..], 415, "unsupported file type"),
        ("a.pdf", b"not a pdf", 400, "look like a PDF"),
        ("a.docx", b"not a docx", 400, "look like a DOCX"),
        ("a.txt", b"nul\0byte", 400, "looks binary"),
        ("a.png", b"not an image", 400, "supported image"),
        ("a.txt", b"", 400, "empty"),
        ("a.txt", &long, 400, "larger than"),
    ] {
        let response = upload(&state, &id, name, "text/plain", content).await;
        assert_eq!(response.status().as_u16(), status, "{name}");
        let body = text(response).await;
        assert!(body.contains(message), "{name}: {body}");
    }

    let first = upload(&state, &id, "a.txt", "text/plain", b"fine").await;
    assert_eq!(first.status(), StatusCode::ACCEPTED);
    let second = upload(&state, &id, "b.txt", "text/plain", b"one too many").await;
    assert_eq!(second.status(), StatusCode::BAD_REQUEST);
    assert!(text(second).await.contains("limit of 1 sources"));

    let missing = upload(&state, "missing", "a.txt", "text/plain", b"fine").await;
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);

    let (_, sources) = send(&state, get(&format!("/api/documents/{id}/sources"))).await;
    assert_eq!(sources.as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn failed_source_can_be_retried_after_adding_a_provider() {
    let (state, _dir) = setup().await;
    let id = create_document(&state, "Retry").await;
    let uploaded = json(upload(&state, &id, "scan.png", "image/png", &png()).await).await;
    let source_id = uploaded[0]["id"].as_str().unwrap().to_string();
    assert_eq!(
        wait_for_source(&state, &source_id).await["status"],
        "failed"
    );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let mock = Router::new().route(
        "/v1/chat/completions",
        post(async || Json(json!({ "choices": [{ "message": { "content": "Scanned text" } }] }))),
    );
    tokio::spawn(async move { axum::serve(listener, mock).await.unwrap() });
    let provider = json!({ "base_url": format!("http://{address}/v1"), "model": "m" });
    send(
        &state,
        json_request("PUT", "/api/settings/providers/vision", provider),
    )
    .await;

    let retry = || {
        json_request(
            "POST",
            &format!("/api/sources/{source_id}/retry"),
            json!({}),
        )
    };
    let (status, source) = send(&state, retry()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(source["error"], Value::Null);

    assert_eq!(wait_for_source(&state, &source_id).await["status"], "ready");
    assert_eq!(extraction(&state, &source_id).await["text"], "Scanned text");
    assert_eq!(send(&state, retry()).await.0, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn image_text_that_was_cut_off_carries_a_warning() {
    let (state, _dir) = setup().await;
    let id = create_document(&state, "Long page").await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let mock = Router::new().route(
        "/v1/chat/completions",
        post(async || {
            Json(json!({ "choices": [{
                "message": { "content": "First half" }, "finish_reason": "length"
            }] }))
        }),
    );
    tokio::spawn(async move { axum::serve(listener, mock).await.unwrap() });
    let provider = json!({ "base_url": format!("http://{address}/v1"), "model": "m" });
    send(
        &state,
        json_request("PUT", "/api/settings/providers/vision", provider),
    )
    .await;

    let uploaded = json(upload(&state, &id, "scan.png", "image/png", &png()).await).await;
    let source = wait_for_source(&state, uploaded[0]["id"].as_str().unwrap()).await;
    assert_eq!(source["status"], "ready");
    assert!(source["error"].as_str().unwrap().contains("end is missing"));
}

#[tokio::test]
async fn files_over_the_limit_are_refused_with_the_limit() {
    let megabyte = 1024 * 1024;
    let (state, _dir) = setup_with(|config| config.max_file_bytes = megabyte).await;
    let id = create_document(&state, "Too large").await;
    // Just over the limit, and so far over that the request itself is cut off.
    for size in [megabyte + 1, 27 * megabyte] {
        let contents = vec![b'a'; size as usize];
        let response = upload(&state, &id, "large.txt", "text/plain", &contents).await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(
            json(response).await["error"]["message"],
            "file is larger than the 1 MB limit"
        );
    }
}

#[tokio::test]
async fn upload_limit_can_be_raised() {
    let (state, _dir) = setup_with(|config| config.max_file_bytes = 30 * 1024 * 1024).await;
    let id = create_document(&state, "Large").await;
    let mut pdf = b"%PDF-1.7\n".to_vec();
    pdf.resize(27 * 1024 * 1024, b' ');
    let response = upload(&state, &id, "large.pdf", "application/pdf", &pdf).await;
    assert_eq!(response.status(), StatusCode::ACCEPTED);
}
