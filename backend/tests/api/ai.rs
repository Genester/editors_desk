use axum::{Json, Router, http::StatusCode, routing::post};
use editors_desk_backend::router;
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::support::{
    create_document, json, json_request, send, setup, text, upload, wait_for_source,
};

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
