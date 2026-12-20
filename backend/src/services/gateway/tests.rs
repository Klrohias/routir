use axum::body::Bytes;
use serde_json::json;

use super::{
    multipart::EditForm,
    usage::{content_bytes, Usage},
};

#[test]
fn named_tools_match_declarations_and_calls() {
    let declared = super::usage::declared_tools(
        &json!({"tools":[{"type":"function","function":{"name":"weather"}},{"name":"quote","input_schema":{}},{"functionDeclarations":[{"name":"stock"}]}]}),
    );
    let mut usage = Usage::default();
    usage.event(&json!({"output":[{"type":"function_call","name":"weather"},{"type":"message"}],"content":[{"type":"tool_use","name":"quote"}],"candidates":[{"content":{"parts":[{"functionCall":{"name":"stock"}}]}}]}));
    assert_eq!(declared, usage.tools);
    assert_eq!(usage.tools["weather"], 1);
    assert_eq!(usage.tools.len(), 3);
}

#[test]
fn native_usage_and_tool_events() {
    let mut usage = Usage::default();
    usage.event(&json!({"type":"message_start","message":{"usage":{"input_tokens":30,"cache_creation_input_tokens":20,"cache_creation":{"ephemeral_1h_input_tokens":5},"cache_read_input_tokens":10}}}));
    usage.event(&json!({"type":"content_block_start","content_block":{"type":"server_tool_use","name":"web_search"}}));
    usage.event(&json!({"type":"message_delta","usage":{"output_tokens":4,"server_tool_use":{"web_search_requests":1}}}));
    assert_eq!(
        (
            usage.input,
            usage.output,
            usage.cached,
            usage.details.cc,
            usage.details.cc1h
        ),
        (Some(60), Some(4), 10, 15, 5)
    );
    assert_eq!(usage.tools["web_search"], 1);
    let mut usage = Usage::default();
    usage.event(&json!({"usageMetadata":{"promptTokenCount":40,"totalTokenCount":52,"cachedContentTokenCount":20},"candidates":[{"finishReason":"STOP","groundingMetadata":{"webSearchQueries":["one","two"]}}]}));
    assert_eq!(
        (usage.input, usage.output, usage.cached),
        (Some(40), Some(12), 20)
    );
    assert_eq!(usage.tools["google_search"], 2);
    assert_eq!(usage.tools["google_search_grounded_prompt"], 1);
    let mut usage = Usage::default();
    usage.event(&json!({"type":"response.output_item.done","item":{"type":"file_search_call"}}));
    usage.event(
        &json!({"type":"response.completed","response":{"output":[{"type":"file_search_call"}]}}),
    );
    assert_eq!(usage.tools["file_search"], 1);
}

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
