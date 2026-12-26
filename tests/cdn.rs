//! Mock-server tests for the `/cdn` routes, using the examples of `openapi.yaml`.

mod common;

use common::{mock, setup};
use discloud_rs::{CdnListQuery, CdnMultipart, Error};
use serde_json::json;
use wiremock::matchers::{body_json, body_string_contains, method, path, query_param};
use wiremock::{Mock, ResponseTemplate};

const URL: &str = "https://cdn.discloud.com/1/images/logo.png";

#[tokio::test]
async fn usage_list_and_files() {
    let (server, client) = setup().await;
    mock(
        &server,
        "GET",
        "/cdn/usage",
        200,
        json!({
            "status": "ok", "hasAddon": true, "quotaGb": 50, "quotaBytes": 53687091200u64,
            "usedBytes": 1048576, "remainingBytes": 53686042624u64,
            "usedHuman": "1.00 MB", "quotaHuman": "50.00 GB"
        }),
    )
    .await;
    Mock::given(method("GET"))
        .and(path("/cdn/list"))
        .and(query_param("prefix", "images/"))
        .and(query_param("maxKeys", "10"))
        .and(query_param("continuationToken", "t"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": "ok", "prefix": "images/",
            "files": [{ "path": "images/logo.png", "size": 12345, "url": URL }],
            "folders": [{ "path": "images/icons/" }], "next": "abc"
        })))
        .expect(1)
        .mount(&server)
        .await;
    for (verb, body) in [
        (
            "GET",
            json!({ "status": "ok", "exists": true, "path": "images/logo.png",
            "size": 12345, "contentType": "image/png", "url": URL }),
        ),
        (
            "DELETE",
            json!({ "status": "ok", "deleted": true, "freedBytes": 12345 }),
        ),
    ] {
        Mock::given(method(verb))
            .and(path("/cdn/file"))
            .and(query_param("path", "images/logo.png"))
            .respond_with(ResponseTemplate::new(200).set_body_json(body))
            .expect(1)
            .mount(&server)
            .await;
    }

    assert_eq!(client.get_cdn_usage().await.unwrap().used_bytes, 1048576);
    let query = CdnListQuery {
        prefix: Some("images/".into()),
        max_keys: Some(10),
        continuation_token: Some("t".into()),
    };
    let listing = client.list_cdn(&query).await.unwrap();
    assert_eq!(listing.files[0].size, 12345);
    assert_eq!(listing.folders[0].path, "images/icons/");
    assert_eq!(listing.extra["next"], "abc");
    let file = client.get_cdn_file("images/logo.png").await.unwrap();
    assert_eq!(file.content_type, "image/png");
    let deleted = client.delete_cdn_file("images/logo.png").await.unwrap();
    assert_eq!(deleted.freed_bytes, 12345);
}

#[tokio::test]
async fn folders_and_simple_upload() {
    let (server, client) = setup().await;
    Mock::given(method("POST"))
        .and(path("/cdn/folder"))
        .and(body_json(json!({ "path": "images/icons" })))
        .respond_with(
            ResponseTemplate::new(201)
                .set_body_json(json!({ "status": "ok", "path": "images/icons/" })),
        )
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/cdn/folder"))
        .and(query_param("prefix", "images/icons/"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({ "status": "ok", "deletedCount": 3, "freedBytes": 45678 })),
        )
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("PUT"))
        .and(path("/cdn/upload"))
        .and(query_param("path", "images/logo.png"))
        .and(query_param("size", "3"))
        .and(query_param("upsert", "false"))
        .and(body_string_contains("filename=\"logo.png\""))
        .respond_with(ResponseTemplate::new(201).set_body_json(
            json!({ "status": "ok", "key": "1/images/logo.png", "url": URL, "size": 3 }),
        ))
        .expect(1)
        .mount(&server)
        .await;

    assert_eq!(
        client.create_cdn_folder("images/icons").await.unwrap(),
        "images/icons/"
    );
    let folder = client.delete_cdn_folder("images/icons/").await.unwrap();
    assert_eq!(folder.deleted_count, 3);
    let upload = client
        .upload_cdn_bytes(
            "images/logo.png",
            b"png".to_vec(),
            Some("image/png"),
            Some(false),
        )
        .await
        .unwrap();
    assert_eq!(upload.url, URL);
}

#[tokio::test]
async fn multipart_upload() {
    let (server, client) = setup().await;
    Mock::given(method("POST"))
        .and(path("/cdn/multipart"))
        .and(body_json(json!({ "path": "v.mp4", "size": 2 })))
        .respond_with(ResponseTemplate::new(201).set_body_json(json!({
            "status": "ok", "uploadId": "mp_abc123", "path": "v.mp4",
            "size": 2, "partSizeHint": 10485760
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("PUT"))
        .and(path("/cdn/multipart/mp_abc123/parts/1"))
        .and(query_param("size", "2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            json!({ "status": "ok", "partNumber": 1, "etag": "\"abc\"", "size": 2 }),
        ))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/cdn/multipart/mp_abc123/complete"))
        .and(body_json(
            json!({ "parts": [{ "partNumber": 1, "etag": "\"abc\"" }] }),
        ))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({ "status": "ok", "path": "v.mp4", "url": URL, "size": 2 })),
        )
        .expect(1)
        .mount(&server)
        .await;

    let request = CdnMultipart {
        path: "v.mp4".into(),
        size: 2,
        ..Default::default()
    };
    let upload = client.start_cdn_multipart(&request).await.unwrap();
    let part = client
        .upload_cdn_part(&upload.upload_id, 1, vec![1, 2])
        .await
        .unwrap();
    let done = client
        .complete_cdn_multipart(&upload.upload_id, &[part])
        .await
        .unwrap();
    assert_eq!(done.path.as_deref(), Some("v.mp4"));
}

#[tokio::test]
async fn invalid_input_and_addon_error() {
    let (server, client) = setup().await;
    assert!(matches!(
        client.delete_cdn_folder(" ").await,
        Err(Error::InvalidInput(_))
    ));
    assert!(matches!(
        client.upload_cdn_part("id", 0, vec![]).await,
        Err(Error::InvalidInput(_))
    ));

    mock(
        &server,
        "POST",
        "/cdn/folder",
        403,
        json!({
            "status": "error", "message": "CDN add-on required", "code": "CDN_ADDON_REQUIRED"
        }),
    )
    .await;
    match client.create_cdn_folder("x").await {
        Err(Error::Forbidden(e)) => assert_eq!(e.code.as_deref(), Some("CDN_ADDON_REQUIRED")),
        other => panic!("unexpected {other:?}"),
    }
}
