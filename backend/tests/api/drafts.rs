use axum::http::{StatusCode, header};
use editors_desk_backend::router;
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::support::{
    bytes, create_document, delete, get, json, json_request, setup, text, upload, wait_for_source,
};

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
