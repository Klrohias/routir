use axum::body::Bytes;
use serde_json::json;

use super::{
    multipart::EditForm,
    usage::{content_bytes, Usage},
};

#[test]
fn image_estimate_excludes_embedded_pixels() {
    let prompt = json!({"input":[{"type":"input_image","image_url":"data:image/png;base64,AAAA"}]});
    let mut larger = prompt.clone();
    larger["input"][0]["image_url"] = json!(format!("data:image/png;base64,{}", "A".repeat(10000)));
    assert_eq!(content_bytes(&prompt), content_bytes(&larger));
}

#[test]
fn image_usage_counts_only_delivered_images() {
    let mut usage = Usage::default();
    usage.event(&json!({"data":[{"b64_json":"AAA"},{"url":"https://example.com/a"},{}],"usage":{"input_tokens":10,"input_tokens_details":{"image_tokens":7},"output_tokens":20}}));
    assert_eq!(
        (
            usage.image_count,
            usage.image_tokens,
            usage.input,
            usage.output
        ),
        (2, 7, Some(10), Some(20))
    );
    let mut streaming = Usage::default();
    streaming
        .chunk(b"data: {\"type\":\"image_edit.partial_image\"}\n\ndata: {\"type\":\"image_edit.");
    assert_eq!(streaming.image_count, 0);
    streaming.chunk(b"completed\",\"usage\":{\"input_tokens\":1,\"output_tokens\":2}}\n\n");
    assert_eq!(streaming.image_count, 1);
    assert_eq!(streaming.terminal, Some("completed"));
}

#[tokio::test]
async fn mapping_keeps_upload_bytes() {
    let raw=Bytes::from_static(b"--test\r\nContent-Disposition: form-data; name=\"model\"\r\n\r\nalias\r\n--test\r\nContent-Disposition: form-data; name=\"image[]\"; filename=\"one.png\"\r\nContent-Type: image/png\r\n\r\nalias\x00\xff\r\n--test--\r\n");
    let mime = "multipart/form-data; boundary=test";
    let form = EditForm::parse(raw, mime).await.unwrap();
    let mapped = EditForm::parse(form.encode("gpt-image-2").unwrap(), mime)
        .await
        .unwrap();
    assert_eq!(mapped.model, "gpt-image-2");
    assert_eq!(mapped.fields[1].1.as_ref(), b"alias\x00\xff");
}
