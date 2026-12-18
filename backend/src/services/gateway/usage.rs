use crate::services::pricing;
use serde_json::Value as Data;

pub(super) fn estimate(bytes: usize) -> i64 {
    bytes.div_ceil(4) as i64
}

#[derive(Default)]
pub(crate) struct Usage {
    pub(crate) details: pricing::Tokens,
    pub(crate) input: Option<i64>,
    pub(crate) output: Option<i64>,
    pub(crate) image_count: i64,
    pub(crate) image_tokens: i64,
    pub(crate) cached: i64,
    pub(crate) input_only: bool,
    pub(crate) bytes: usize,
    pub(crate) started: bool,
    pub(crate) terminal: Option<&'static str>,
    pub(crate) pending: Vec<u8>,
}

impl Usage {
    pub(crate) fn event(&mut self, event: &Data) {
        let response = event.get("response").unwrap_or(event);
        let usage = &response["usage"];
        let input = usage["input_tokens"]
            .as_i64()
            .or_else(|| usage["prompt_tokens"].as_i64())
            .or_else(|| {
                if self.input_only {
                    usage["total_tokens"]
                        .as_i64()
                        .or_else(|| response["meta"]["tokens"]["input_tokens"].as_i64())
                } else {
                    None
                }
            });
        let output = usage["output_tokens"]
            .as_i64()
            .or_else(|| usage["completion_tokens"].as_i64())
            .or(self.input_only.then_some(0));
        if let (Some(input), Some(output)) = (input, output) {
            self.input = Some(input.max(0));
            self.output = Some(output.max(0));
            let details = usage
                .get("input_tokens_details")
                .unwrap_or(&usage["prompt_tokens_details"]);
            let out = usage
                .get("output_tokens_details")
                .unwrap_or(&usage["completion_tokens_details"]);
            let count = |n: &Data| n.as_i64().unwrap_or_default().max(0);
            self.details = pricing::Tokens {
                ai: count(&details["audio_tokens"]),
                ao: count(&out["audio_tokens"]),
                img_o: count(&out["image_tokens"]),
                img_cr: count(&details["cached_tokens_details"]["image_tokens"]),
                cc: count(&details["cache_creation_tokens"]),
                cc1h: count(&details["cache_creation_1h_tokens"]),
                cc12h: count(&details["cache_creation_12h_tokens"]),
                ..Default::default()
            };
            self.cached = usage["input_tokens_details"]["cached_tokens"]
                .as_i64()
                .or_else(|| usage["prompt_tokens_details"]["cached_tokens"].as_i64())
                .or_else(|| usage["cached_tokens"].as_i64())
                .unwrap_or_default()
                .clamp(0, input.max(0));
            self.image_tokens = usage["input_tokens_details"]["image_tokens"]
                .as_i64()
                .or_else(|| usage["prompt_tokens_details"]["image_tokens"].as_i64())
                .unwrap_or_default()
                .clamp(0, input.max(0));
        }
        let kind = event["type"].as_str().unwrap_or_default();
        if let Some(images) = event["data"].as_array() {
            self.image_count = images
                .iter()
                .filter(|item| {
                    ["b64_json", "url"]
                        .iter()
                        .any(|field| item[field].as_str().is_some_and(|value| !value.is_empty()))
                })
                .count() as i64;
        }
        if matches!(kind, "image_generation.completed" | "image_edit.completed") {
            self.image_count += 1;
            self.terminal = Some("completed");
        }
        self.started |= self.image_count > 0 || kind.ends_with(".partial_image");
        if event.get("error").is_some_and(|value| !value.is_null())
            || matches!(kind, "response.failed" | "error")
        {
            self.terminal = Some("error")
        } else if matches!(
            kind,
            "response.completed" | "response.incomplete" | "response.cancelled"
        ) {
            self.terminal = Some(if kind == "response.completed" {
                "completed"
            } else {
                "incomplete"
            })
        }
        if let Some(delta) = event["delta"].as_str() {
            self.bytes += delta.len()
        }
        if let Some(choices) = event["choices"].as_array() {
            for choice in choices {
                let message = choice.get("delta").unwrap_or(&choice["message"]);
                for key in ["content", "reasoning_content", "tool_calls"] {
                    let value = &message[key];
                    if !value.is_null() {
                        self.bytes += value
                            .as_str()
                            .map_or_else(|| value.to_string().len(), str::len)
                    }
                }
                if !choice["finish_reason"].is_null() {
                    self.terminal = Some("completed")
                }
            }
        }
        if self.bytes == 0
            && !response["output"].is_null()
            && response["output"]
                .as_array()
                .is_some_and(|array| !array.is_empty())
        {
            self.bytes = content_bytes(&response["output"])
        }
        self.started |= self.bytes > 0 || self.output.unwrap_or_default() > 0;
    }
    pub(crate) fn chunk(&mut self, chunk: &[u8]) {
        self.pending.extend_from_slice(chunk);
        while let Some(index) = self.pending.iter().position(|byte| *byte == b'\n') {
            let line: Vec<u8> = self.pending.drain(..=index).collect();
            if let Some(data) = line.strip_prefix(b"data:") {
                if let Ok(value) = serde_json::from_slice::<Data>(data) {
                    self.event(&value)
                }
            }
        }
        if self.pending.len() > 16 * 1024 * 1024 {
            self.pending.clear()
        }
    }
}

pub(super) fn content_bytes(value: &Data) -> usize {
    match value {
        Data::String(text) if text.starts_with("data:image/") => 0,
        Data::String(text) => text.len(),
        Data::Array(items) => items.iter().map(content_bytes).sum(),
        Data::Object(fields) => fields
            .iter()
            .filter(|(key, _)| !matches!(key.as_str(), "b64_json" | "image_url" | "result"))
            .map(|(key, value)| key.len() + content_bytes(value))
            .sum(),
        _ => 0,
    }
}
