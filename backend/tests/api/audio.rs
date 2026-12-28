use axum::{Json, Router, http::StatusCode, routing::post};
use editors_desk_backend::router;
use serde_json::json;
use tower::ServiceExt;

use crate::support::{
    create_document, extraction, json, json_request, setup, setup_with, upload, wait_for_source,
};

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
