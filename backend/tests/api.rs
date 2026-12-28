use axum::{
    Json, Router,
    body::Body,
    http::{Request, StatusCode, header},
    routing::post,
};
use editors_desk_backend::{config::Config, init_state, jobs, router, state::AppState};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

async fn setup() -> (AppState, tempfile::TempDir) {
    setup_with(|_| {}).await
}

async fn setup_with(mutate: impl FnOnce(&mut Config)) -> (AppState, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let mut config = Config::for_test(dir.path().join("data"));
    mutate(&mut config);
    let state = init_state(config).await.unwrap();
    jobs::spawn_worker(state.clone());
    (state, dir)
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

fn json_request(method: &str, uri: &str, body: Value) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

async fn bytes(response: axum::response::Response) -> Vec<u8> {
    response
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes()
        .to_vec()
}

async fn text(response: axum::response::Response) -> String {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    String::from_utf8(bytes.to_vec()).unwrap()
}

async fn json(response: axum::response::Response) -> Value {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

async fn create_document(state: &AppState, title: &str) -> String {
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

async fn upload(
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

async fn wait_for_source(state: &AppState, source_id: &str) -> Value {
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

async fn extraction(state: &AppState, source_id: &str) -> Value {
    let response = router(state.clone())
        .oneshot(get(&format!("/api/sources/{source_id}/extraction")))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    json(response).await
}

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
async fn draft_autosave_and_markdown_export() {
    let (state, _dir) = setup().await;
    let id = create_document(&state, "My article").await;

    let response = upload(&state, &id, "notes.txt", "text/plain", b"From notes.").await;
    assert_eq!(response.status(), StatusCode::ACCEPTED);
    let sources = json(response).await;
    let source_id = sources[0]["id"].as_str().unwrap().to_string();
    assert_eq!(wait_for_source(&state, &source_id).await["status"], "ready");

    let payload = json!({
        "blocks": [
            {
                "id": "block-1",
                "block_type": "heading",
                "content": {
                    "type": "heading",
                    "attrs": { "level": 1 },
                    "content": [ { "type": "text", "text": "My article" } ]
                },
                "origin": "new",
                "sources": []
            },
            {
                "id": "block-2",
                "block_type": "paragraph",
                "content": {
                    "type": "paragraph",
                    "content": [ { "type": "text", "text": "From notes." } ]
                },
                "origin": "source",
                "sources": [1]
            }
        ]
    });

    let response = router(state.clone())
        .oneshot(json_request(
            "PUT",
            &format!("/api/documents/{id}/draft"),
            payload,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let saved = json(response).await;
    assert_eq!(saved["blocks"].as_array().unwrap().len(), 2);
    assert_eq!(saved["blocks"][1]["sources"][0]["seq_no"], 1);
    assert_eq!(saved["blocks"][1]["sources"][0]["resolved"], true);

    let response = router(state.clone())
        .oneshot(get(&format!("/api/documents/{id}/draft")))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let draft = json(response).await;
    assert_eq!(draft["blocks"][0]["id"], "block-1");

    let response = router(state.clone())
        .oneshot(get(&format!("/api/documents/{id}/export/markdown")))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()[header::CONTENT_TYPE],
        "text/markdown; charset=utf-8"
    );
    assert_eq!(text(response).await, "# My article\n\nFrom notes.\n");

    let response = router(state.clone())
        .oneshot(get(&format!(
            "/api/documents/{id}/export/markdown?append_sources=true"
        )))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let markdown = text(response).await;
    assert!(markdown.contains("## Sources"));
    assert!(markdown.contains("[1] notes.txt"));

    let response = router(state.clone())
        .oneshot(get(&format!("/api/documents/{id}/export/docx")))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()[header::CONTENT_TYPE],
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
    );
    let docx = bytes(response).await;
    assert!(docx.starts_with(b"PK"));

    let response = router(state.clone())
        .oneshot(get(&format!("/api/documents/{id}/export/pdf")))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CONTENT_TYPE], "application/pdf");
    let pdf = bytes(response).await;
    assert!(pdf.starts_with(b"%PDF"));

    let response = router(state.clone())
        .oneshot(delete(&format!("/api/sources/{source_id}")))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);

    let response = router(state.clone())
        .oneshot(get(&format!("/api/documents/{id}/draft")))
        .await
        .unwrap();
    let draft = json(response).await;
    assert_eq!(draft["blocks"][1]["sources"][0]["resolved"], false);
}

#[tokio::test]
async fn draft_auto_tags_blocks_with_source_confidence() {
    let (state, _dir) = setup().await;
    let id = create_document(&state, "Auto tags").await;

    for (name, text) in [
        ("one.txt", "alpha beta gamma delta epsilon"),
        ("two.txt", "red green blue yellow purple"),
    ] {
        let response = upload(&state, &id, name, "text/plain", text.as_bytes()).await;
        assert_eq!(response.status(), StatusCode::ACCEPTED);
        let source_id = json(response).await[0]["id"].as_str().unwrap().to_string();
        assert_eq!(wait_for_source(&state, &source_id).await["status"], "ready");
    }

    let payload = json!({
        "blocks": [
            {
                "id": "auto-exact",
                "block_type": "paragraph",
                "content": {
                    "type": "paragraph",
                    "content": [{ "type": "text", "text": "alpha beta gamma" }]
                },
                "origin": "new",
                "sources": []
            },
            {
                "id": "auto-partial",
                "block_type": "paragraph",
                "content": {
                    "type": "paragraph",
                    "content": [{ "type": "text", "text": "alpha beta delta zeta" }]
                },
                "origin": "ai",
                "sources": []
            },
            {
                "id": "manual-new",
                "block_type": "paragraph",
                "content": {
                    "type": "paragraph",
                    "content": [{ "type": "text", "text": "alpha beta gamma" }]
                },
                "origin": "new",
                "sources": [],
                "provenance_locked": true
            }
        ]
    });

    let response = router(state.clone())
        .oneshot(json_request(
            "PUT",
            &format!("/api/documents/{id}/draft"),
            payload,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let saved = json(response).await;
    let blocks = saved["blocks"].as_array().unwrap();

    assert_eq!(blocks[0]["sources"].as_array().unwrap().len(), 1);
    assert_eq!(blocks[0]["sources"][0]["seq_no"], 1);
    assert_eq!(blocks[0]["sources"][0]["confidence"], 100.0);
    assert_eq_string(&blocks[0]["sources"][0]["source_id"]);
    assert_eq!(blocks[0]["provenance_locked"], false);

    assert_eq!(blocks[1]["sources"].as_array().unwrap().len(), 1);
    assert_eq!(blocks[1]["sources"][0]["seq_no"], 1);
    assert_eq!(blocks[1]["sources"][0]["confidence"], 75.0);

    assert!(blocks[2]["sources"].as_array().unwrap().is_empty());
    assert_eq!(blocks[2]["provenance_locked"], true);

    let response = router(state.clone())
        .oneshot(get(&format!("/api/documents/{id}/draft")))
        .await
        .unwrap();
    let fetched = json(response).await;
    assert_eq!(fetched["blocks"][0]["sources"][0]["confidence"], 100.0);
    assert_eq!(fetched["blocks"][2]["sources"].as_array().unwrap().len(), 0);
}

fn assert_eq_string(value: &Value) {
    assert!(value.as_str().is_some(), "expected string, got {value}");
}

#[tokio::test]
async fn draft_rejects_duplicate_block_ids() {
    let (state, _dir) = setup().await;
    let id = create_document(&state, "Article").await;

    let response = router(state)
        .oneshot(json_request(
            "PUT",
            &format!("/api/documents/{id}/draft"),
            json!({
                "blocks": [
                    { "id": "same", "block_type": "paragraph", "content": { "type": "paragraph" }, "origin": "new", "sources": [] },
                    { "id": "same", "block_type": "paragraph", "content": { "type": "paragraph" }, "origin": "new", "sources": [] }
                ]
            }),
        ))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn ai_organize_generate_rewrite_and_snapshot_restore() {
    let (state, _dir) = setup().await;
    let id = create_document(&state, "AI article").await;

    for (name, text) in [
        ("one.txt", "First note about the topic."),
        ("two.txt", "Second note with more detail."),
    ] {
        let response = upload(&state, &id, name, "text/plain", text.as_bytes()).await;
        assert_eq!(response.status(), StatusCode::ACCEPTED);
        let source_id = json(response).await[0]["id"].as_str().unwrap().to_string();
        assert_eq!(wait_for_source(&state, &source_id).await["status"], "ready");
    }

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let mock = Router::new().route(
        "/v1/chat/completions",
        post(|Json(body): Json<Value>| async move {
            let system = body["messages"][0]["content"].as_str().unwrap_or("");
            let content = if system.contains("propose an outline") {
                r#"{"sections":[{"title":"Opening","summary":"Set up the topic","source_numbers":[1,2]}],"duplicates":[],"notes":"Use both notes."}"#
            } else if system.contains("polished short-form article") {
                "# Generated draft\n\nFirst claim [1].\n\nUnsupported claim [9].\n\n- Point [2]\n"
            } else if system.contains("copy editor") {
                "Rewritten sentence."
            } else {
                "OK"
            };
            Json(json!({ "choices": [ { "message": { "content": content } } ] }))
        }),
    );
    tokio::spawn(async move {
        axum::serve(listener, mock).await.unwrap();
    });

    let response = router(state.clone())
        .oneshot(json_request(
            "PUT",
            "/api/settings/providers/chat",
            json!({
                "base_url": format!("http://{address}/v1"),
                "model": "mock-chat",
                "consent": true
            }),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let response = router(state.clone())
        .oneshot(json_request(
            "POST",
            &format!("/api/documents/{id}/ai/organize"),
            json!({}),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let outline = json(response).await;
    assert_eq!(outline["sections"][0]["title"], "Opening");
    assert_eq!(outline["sections"][0]["source_numbers"], json!([1, 2]));

    let response = router(state.clone())
        .oneshot(json_request(
            "POST",
            &format!("/api/documents/{id}/ai/draft"),
            json!({ "outline": outline }),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let generated = json(response).await;
    let blocks = generated["draft"]["blocks"].as_array().unwrap();
    assert!(blocks.len() >= 4);
    let footer = blocks.last().expect("attribution footer");
    assert_eq!(footer["content"]["attrs"]["attributionFooter"], true);
    let footer_text = footer["content"]["content"][0]["text"]
        .as_str()
        .expect("footer text");
    assert!(footer_text.contains("Editors' Desk"));
    assert!(footer_text.contains('%'));
    assert_eq!(generated["snapshot_id"], Value::Null);
    assert!(
        generated["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|warning| warning.as_str().unwrap().contains("[9]"))
    );

    let cited_block = blocks
        .iter()
        .find(|block| {
            block["block_type"] == "paragraph" && !block["sources"].as_array().unwrap().is_empty()
        })
        .expect("cited paragraph");
    let block_id = cited_block["id"].as_str().unwrap().to_string();

    let response = router(state.clone())
        .oneshot(json_request(
            "POST",
            &format!("/api/documents/{id}/snapshots"),
            json!({ "reason": "manual checkpoint" }),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let snapshot = json(response).await;
    let snapshot_id = snapshot["id"].as_str().unwrap().to_string();
    assert_eq!(snapshot["block_count"], blocks.len() as i64);

    let replacement = json!({
        "blocks": [{
            "id": "replacement-block",
            "block_type": "paragraph",
            "content": { "type": "paragraph", "content": [{ "type": "text", "text": "Replaced." }] },
            "origin": "new",
            "sources": []
        }]
    });
    let response = router(state.clone())
        .oneshot(json_request(
            "PUT",
            &format!("/api/documents/{id}/draft"),
            replacement,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let response = router(state.clone())
        .oneshot(json_request(
            "POST",
            &format!("/api/documents/{id}/snapshots/{snapshot_id}/restore"),
            json!({}),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let restored = json(response).await;
    assert_eq!(restored["blocks"].as_array().unwrap().len(), blocks.len());

    let response = router(state.clone())
        .oneshot(json_request(
            "POST",
            &format!("/api/documents/{id}/ai/rewrite"),
            json!({
                "block_id": block_id,
                "text": "First claim.",
                "mode": "grammar"
            }),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(json(response).await["rewritten"], "Rewritten sentence.");
}

#[tokio::test]
async fn draft_refreshes_attribution_footer_percentage() {
    let (state, _dir) = setup().await;
    let id = create_document(&state, "Attribution").await;

    let response = upload(&state, &id, "notes.txt", "text/plain", b"alpha beta gamma").await;
    assert_eq!(response.status(), StatusCode::ACCEPTED);
    let source_id = json(response).await[0]["id"].as_str().unwrap().to_string();
    assert_eq!(wait_for_source(&state, &source_id).await["status"], "ready");

    let payload = json!({
        "blocks": [
            {
                "id": "edited",
                "block_type": "paragraph",
                "content": {
                    "type": "paragraph",
                    "attrs": { "blockId": "edited", "origin": "new", "sources": [] },
                    "content": [{ "type": "text", "text": "alpha beta" }]
                },
                "origin": "new",
                "sources": []
            },
            {
                "id": "ai-block",
                "block_type": "paragraph",
                "content": {
                    "type": "paragraph",
                    "attrs": { "blockId": "ai-block", "origin": "ai", "sources": [] },
                    "content": [{ "type": "text", "text": "alpha delta" }]
                },
                "origin": "ai",
                "sources": []
            },
            {
                "id": "footer",
                "block_type": "paragraph",
                "content": {
                    "type": "paragraph",
                    "attrs": {
                        "blockId": "footer",
                        "origin": "ai",
                        "sources": [],
                        "attributionFooter": true
                    },
                    "content": [{ "type": "text", "text": "Drafted with Editors' Desk: 0%" }]
                },
                "origin": "ai",
                "sources": [],
                "provenance_locked": true
            }
        ]
    });
    let response = router(state.clone())
        .oneshot(json_request(
            "PUT",
            &format!("/api/documents/{id}/draft"),
            payload,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let saved = json(response).await;
    let footer_text = saved["blocks"][2]["content"]["content"][0]["text"]
        .as_str()
        .unwrap();
    // alpha beta (human) + alpha (matches notes) + delta (AI) = 3/4.
    assert!(
        footer_text.contains("75%"),
        "unexpected footer: {footer_text}"
    );
}

#[tokio::test]
async fn ai_questions_suggests_follow_up_questions_from_article_text() {
    let (state, _dir) = setup().await;
    let id = create_document(&state, "Questions article").await;

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let mock = Router::new().route(
        "/v1/chat/completions",
        post(|Json(body): Json<Value>| async move {
            let system = body["messages"][0]["content"].as_str().unwrap_or("");
            let user = body["messages"][1]["content"].as_str().unwrap_or("");
            assert!(system.contains("follow-up questions"));
            assert!(user.contains("The article argues for local-first tools."));
            let content = r#"{"questions":["What evidence supports the main claim?","2. Which examples would make the workflow clearer?",""]}"#;
            Json(json!({ "choices": [ { "message": { "content": content } } ] }))
        }),
    );
    tokio::spawn(async move {
        axum::serve(listener, mock).await.unwrap();
    });

    let response = router(state.clone())
        .oneshot(json_request(
            "PUT",
            "/api/settings/providers/chat",
            json!({
                "base_url": format!("http://{address}/v1"),
                "model": "mock-chat",
                "consent": true
            }),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let response = router(state.clone())
        .oneshot(json_request(
            "POST",
            &format!("/api/documents/{id}/ai/questions"),
            json!({ "text": "The article argues for local-first tools." }),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        json(response).await["questions"],
        json!([
            "What evidence supports the main claim?",
            "Which examples would make the workflow clearer?"
        ])
    );

    let response = router(state.clone())
        .oneshot(json_request(
            "PUT",
            &format!("/api/documents/{id}/draft"),
            json!({
                "blocks": [
                    {
                        "id": "article-block",
                        "block_type": "paragraph",
                        "content": {
                            "type": "paragraph",
                            "content": [
                                { "type": "text", "text": "The article argues for local-first tools." }
                            ]
                        },
                        "origin": "new",
                        "sources": []
                    }
                ]
            }),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let response = router(state.clone())
        .oneshot(json_request(
            "POST",
            &format!("/api/documents/{id}/ai/questions"),
            json!({}),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        json(response).await["questions"],
        json!([
            "What evidence supports the main claim?",
            "Which examples would make the workflow clearer?"
        ])
    );

    let response = router(state.clone())
        .oneshot(json_request(
            "POST",
            &format!("/api/documents/{id}/ai/questions"),
            json!({ "text": "   " }),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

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
async fn audio_upload_uses_local_whisper() {
    let scripts = tempfile::tempdir().unwrap();
    let script = scripts.path().join("fake-whisper.sh");
    std::fs::write(
        &script,
        "#!/bin/sh\n\
         out=\"\"\n\
         while [ $# -gt 0 ]; do\n\
           if [ \"$1\" = \"-of\" ]; then out=\"$2\"; fi\n\
           shift\n\
         done\n\
         printf '%s' '{\"transcription\":[{\"offsets\":{\"from\":0,\"to\":900},\"text\":\" Hello from audio.\"}]}' > \"$out.json\"\n",
    )
    .unwrap();

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    let model = scripts.path().join("model.bin");
    std::fs::write(&model, b"dummy").unwrap();

    let (state, _dir) = setup_with(|config| {
        config.whisper_bin = Some(script.clone());
        config.whisper_model = Some(model.clone());
    })
    .await;

    let id = create_document(&state, "Memo").await;

    let mut wav = Vec::new();
    {
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 16_000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::new(std::io::Cursor::new(&mut wav), spec).unwrap();
        for index in 0..16_000 {
            let sample = ((index as f32) * 0.05).sin() * 1000.0;
            writer.write_sample(sample as i16).unwrap();
        }
        writer.finalize().unwrap();
    }

    let response = upload(&state, &id, "memo.wav", "audio/wav", &wav).await;
    assert_eq!(response.status(), StatusCode::ACCEPTED);
    let sources = json(response).await;
    let source_id = sources[0]["id"].as_str().unwrap().to_string();

    let source = wait_for_source(&state, &source_id).await;
    assert_eq!(source["status"], "ready", "error: {}", source["error"]);

    let extraction = extraction(&state, &source_id).await;
    assert_eq!(extraction["text"], "Hello from audio.");
    assert_eq!(extraction["method"], "asr");
    assert_eq!(extraction["model"], "whisper.cpp");
}

#[tokio::test]
async fn audio_upload_can_use_remote_provider() {
    let (state, _dir) = setup().await;
    let id = create_document(&state, "Memo").await;

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let mock = Router::new().route(
        "/v1/audio/transcriptions",
        post(|| async {
            Json(json!({
                "text": "Remote transcript.",
                "segments": [ { "start": 0.0, "end": 1.2, "text": "Remote transcript." } ]
            }))
        }),
    );
    tokio::spawn(async move {
        axum::serve(listener, mock).await.unwrap();
    });

    let response = router(state.clone())
        .oneshot(json_request(
            "PUT",
            "/api/settings/providers/audio",
            json!({
                "base_url": format!("http://{address}/v1"),
                "model": "whisper-1",
                "consent": true
            }),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let mut wav = Vec::new();
    {
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 16_000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::new(std::io::Cursor::new(&mut wav), spec).unwrap();
        for index in 0..16_000 {
            let sample = ((index as f32) * 0.05).sin() * 1000.0;
            writer.write_sample(sample as i16).unwrap();
        }
        writer.finalize().unwrap();
    }

    let response = upload(&state, &id, "memo.wav", "audio/wav", &wav).await;
    assert_eq!(response.status(), StatusCode::ACCEPTED);
    let sources = json(response).await;
    let source_id = sources[0]["id"].as_str().unwrap().to_string();

    let source = wait_for_source(&state, &source_id).await;
    assert_eq!(source["status"], "ready", "error: {}", source["error"]);

    let extraction = extraction(&state, &source_id).await;
    assert_eq!(extraction["text"], "Remote transcript.");
    assert_eq!(extraction["method"], "asr");
    assert_eq!(extraction["model"], "whisper-1");
}

#[tokio::test]
async fn rejects_non_audio_file_with_audio_extension() {
    let (state, _dir) = setup().await;
    let id = create_document(&state, "Notes").await;

    let response = upload(
        &state,
        &id,
        "notes.mp3",
        "audio/mpeg",
        b"this is not audio at all",
    )
    .await;

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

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

#[tokio::test]
async fn concurrent_draft_saves_all_succeed() {
    let (state, _dir) = setup().await;
    let document = create_document(&state, "Concurrent").await;
    let uri = format!("/api/documents/{document}/draft");

    let saves: Vec<_> = (0..12)
        .map(|version| {
            let blocks: Vec<Value> = (0..40)
                .map(|index| {
                    json!({
                        "id": format!("block-{index}"),
                        "block_type": "paragraph",
                        "origin": "new",
                        "content": {
                            "type": "paragraph",
                            "content": [{ "type": "text", "text": format!("version {version}") }]
                        }
                    })
                })
                .collect();
            let request = json_request("PUT", &uri, json!({ "blocks": blocks }));
            tokio::spawn(router(state.clone()).oneshot(request))
        })
        .collect();

    for save in saves {
        assert_eq!(save.await.unwrap().unwrap().status(), StatusCode::OK);
    }

    let draft = json(router(state).oneshot(get(&uri)).await.unwrap()).await;
    let blocks = draft["blocks"].as_array().unwrap();
    assert_eq!(blocks.len(), 40);
    assert!(
        blocks
            .iter()
            .all(|block| block["content"]["content"] == blocks[0]["content"]["content"])
    );
}

#[tokio::test]
async fn truncated_ai_replies_are_not_passed_off_as_complete() {
    let app = Router::new().route(
        "/v1/chat/completions",
        post(|Json(body): Json<Value>| async move {
            // A 11,500 character block needs far more than the old 1,200 tokens.
            let is_rewrite = body["messages"].to_string().contains("Mode: grammar");
            assert!(!is_rewrite || body["max_tokens"].as_u64().unwrap() > 5_000);
            Json(json!({ "choices": [{
                "finish_reason": "length",
                "message": { "content": "Only the first half [1]" }
            }] }))
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    let (state, _dir) = setup().await;
    let provider = json!({ "base_url": format!("http://{address}/v1"), "model": "test" });
    router(state.clone())
        .oneshot(json_request(
            "PUT",
            "/api/settings/providers/chat",
            provider,
        ))
        .await
        .unwrap();

    let document = create_document(&state, "Truncated").await;
    let text_block = "word ".repeat(2_300);
    let blocks = json!({ "blocks": [{
        "id": "block-1",
        "block_type": "paragraph",
        "origin": "new",
        "content": { "type": "paragraph", "content": [{ "type": "text", "text": text_block }] }
    }] });
    router(state.clone())
        .oneshot(json_request(
            "PUT",
            &format!("/api/documents/{document}/draft"),
            blocks,
        ))
        .await
        .unwrap();

    let rewrite = router(state.clone())
        .oneshot(json_request(
            "POST",
            &format!("/api/documents/{document}/ai/rewrite"),
            json!({ "block_id": "block-1", "text": text_block, "mode": "grammar" }),
        ))
        .await
        .unwrap();
    assert_eq!(rewrite.status(), StatusCode::BAD_GATEWAY);
    assert!(text(rewrite).await.contains("output limit"));

    let source = json(upload(&state, &document, "a.txt", "text/plain", b"alpha").await).await;
    wait_for_source(&state, source[0]["id"].as_str().unwrap()).await;
    let generated = json(
        router(state)
            .oneshot(json_request(
                "POST",
                &format!("/api/documents/{document}/ai/draft"),
                json!({}),
            ))
            .await
            .unwrap(),
    )
    .await;
    assert!(generated["warnings"].to_string().contains("output limit"));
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

async fn send(state: &AppState, request: Request<Body>) -> (StatusCode, Value) {
    let response = router(state.clone()).oneshot(request).await.unwrap();
    let status = response.status();
    let body = bytes(response).await;
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

fn png() -> Vec<u8> {
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(4, 4)
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    png.into_inner()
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

#[tokio::test]
async fn excluded_sources_are_not_sent_to_ai() {
    let (state, _dir) = setup().await;
    let id = create_document(&state, "Private").await;
    let provider = json!({ "base_url": "http://127.0.0.1:9/v1", "model": "m" });
    send(
        &state,
        json_request("PUT", "/api/settings/providers/chat", provider),
    )
    .await;
    let uploaded = json(upload(&state, &id, "a.txt", "text/plain", b"private").await).await;
    let source_id = uploaded[0]["id"].as_str().unwrap().to_string();
    wait_for_source(&state, &source_id).await;

    let (_, source) = send(
        &state,
        json_request(
            "PATCH",
            &format!("/api/sources/{source_id}"),
            json!({ "include_in_ai": false }),
        ),
    )
    .await;
    assert_eq!(source["include_in_ai"], false);

    let uri = format!("/api/documents/{id}/ai/organize");
    let (status, body) = send(&state, json_request("POST", &uri, json!({}))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body.to_string().contains("No ready sources"), "{body}");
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
