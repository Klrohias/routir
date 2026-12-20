use crate::services::pricing;
use serde_json::Value as Data;
use std::collections::BTreeMap;

type Counts = BTreeMap<String, i64>;

fn increment(counts: &mut Counts, name: &str) {
    if !name.is_empty() && name.len() <= 256 && !name.chars().any(char::is_control) {
        *counts.entry(name.into()).or_default() += 1;
    }
}

fn count_tool(counts: &mut Counts, item: &Data, declaration: bool) {
    if let Some(declarations) = item["functionDeclarations"]
        .as_array()
        .or_else(|| item["function_declarations"].as_array())
    {
        for function in declarations {
            increment(counts, function["name"].as_str().unwrap_or("function"));
        }
        return;
    }
    let raw = item["type"].as_str().unwrap_or_default();
    if !declaration
        && !raw.ends_with("_call")
        && !matches!(
            raw,
            "function" | "tool_use" | "server_tool_use" | "custom" | "mcp"
        )
    {
        return;
    }
    if matches!(
        raw,
        "tool_use"
            | "function"
            | "function_call"
            | "custom"
            | "custom_tool_call"
            | "mcp"
            | "mcp_call"
    ) || item.get("input_schema").is_some()
        || item.get("function").is_some()
    {
        let name = item["function"]["name"]
            .as_str()
            .or_else(|| item["name"].as_str())
            .or_else(|| item["custom"]["name"].as_str());
        increment(
            counts,
            name.unwrap_or(if raw.starts_with("mcp") {
                "mcp"
            } else {
                "function"
            }),
        );
        return;
    }
    let kind = item["type"]
        .as_str()
        .unwrap_or_default()
        .trim_end_matches("_call");
    let name = match kind {
        "server_tool_use" => item["name"].as_str().unwrap_or_default(),
        "web_search_preview" => "web_search",
        "code_interpreter" | "code_execution" => "code_interpreter",
        "" if item.get("googleSearch").is_some()
            || item.get("google_search").is_some()
            || item.get("googleSearchRetrieval").is_some() =>
        {
            "google_search"
        }
        "" if item.get("codeExecution").is_some() => "code_interpreter",
        other => other,
    };
    let name = if name.starts_with("web_search") {
        "web_search"
    } else if name.starts_with("web_fetch") {
        "web_fetch"
    } else if name.starts_with("code_execution")
        || matches!(name, "bash_code_execution" | "text_editor_code_execution")
    {
        "code_interpreter"
    } else {
        name
    };
    increment(counts, name);
}

pub(super) fn declared_tools(body: &Data) -> Counts {
    let mut counts = Counts::new();
    for item in body["tools"].as_array().into_iter().flatten() {
        count_tool(&mut counts, item, true)
    }
    if body["web_search_options"].is_object() {
        counts.insert("web_search".into(), 1);
    }
    if counts.contains_key("google_search") {
        counts.insert("google_search_grounded_prompt".into(), 1);
    }
    counts
}

pub(super) fn estimate(bytes: usize) -> i64 {
    bytes.div_ceil(4) as i64
}

#[derive(Default)]
pub(crate) struct Usage {
    pub(super) tools: Counts,
    pub(super) streamed_tools: Counts,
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
        let kind = event["type"].as_str().unwrap_or_default();
        let mut counts = Counts::new();
        if kind == "response.output_item.done" {
            count_tool(&mut self.streamed_tools, &event["item"], false)
        }
        if kind == "content_block_start" {
            count_tool(&mut self.streamed_tools, &event["content_block"], false)
        }
        for field in [
            &event["response"]["output"],
            &event["output"],
            &event["content"],
        ] {
            for item in field.as_array().into_iter().flatten() {
                count_tool(&mut counts, item, false)
            }
        }
        for choice in event["choices"].as_array().into_iter().flatten() {
            for item in choice["delta"]["tool_calls"]
                .as_array()
                .into_iter()
                .flatten()
            {
                if item["id"].is_string() {
                    count_tool(&mut self.streamed_tools, item, false)
                }
            }
            for item in choice["message"]["tool_calls"]
                .as_array()
                .into_iter()
                .flatten()
            {
                count_tool(&mut counts, item, false)
            }
        }
        let native = event.get("message").unwrap_or(event);
        let stats = &native["usage"];
        for name in ["web_search", "web_fetch"] {
            if let Some(total) = stats["server_tool_use"][format!("{name}_requests")].as_i64() {
                counts.insert(name.into(), total);
            }
        }
        for candidate in event["candidates"].as_array().into_iter().flatten() {
            if let Some(queries) = candidate["groundingMetadata"]["webSearchQueries"].as_array() {
                if !queries.is_empty() {
                    *counts.entry("google_search".into()).or_default() += queries.len() as i64;
                    counts.insert("google_search_grounded_prompt".into(), 1);
                }
            }
            for part in candidate["content"]["parts"]
                .as_array()
                .into_iter()
                .flatten()
            {
                self.bytes += content_bytes(part);
                if part["functionCall"].is_object() {
                    increment(
                        &mut self.streamed_tools,
                        part["functionCall"]["name"].as_str().unwrap_or("function"),
                    );
                }
                if part["executableCode"].is_object() {
                    increment(&mut self.streamed_tools, "code_interpreter");
                }
            }
            if candidate["finishReason"].is_string() {
                self.terminal = Some("completed");
            }
        }
        for (name, total) in counts.iter().chain(&self.streamed_tools) {
            let value = self.tools.entry(name.clone()).or_default();
            *value = (*value).max(*total);
        }
        self.started |= !self.tools.is_empty();
        if matches!(
            kind,
            "message"
                | "message_start"
                | "message_delta"
                | "message_stop"
                | "content_block_delta"
                | "content_block_start"
        ) {
            if let Some(input) = stats["input_tokens"].as_i64() {
                self.cached = stats["cache_read_input_tokens"]
                    .as_i64()
                    .unwrap_or(0)
                    .max(0);
                let writes = stats["cache_creation_input_tokens"]
                    .as_i64()
                    .unwrap_or(0)
                    .max(0);
                self.details.cc1h = stats["cache_creation"]["ephemeral_1h_input_tokens"]
                    .as_i64()
                    .unwrap_or(0)
                    .clamp(0, writes);
                self.details.cc = writes - self.details.cc1h;
                self.input = Some(
                    input
                        .max(0)
                        .saturating_add(self.cached)
                        .saturating_add(writes),
                );
            }
            if kind != "message_start" {
                self.output = stats["output_tokens"]
                    .as_i64()
                    .map(|value| value.max(0))
                    .or(self.output);
            }
            if kind == "message_stop" {
                self.terminal = Some("completed");
            }
            self.bytes += content_bytes(&event["delta"]) + content_bytes(&event["content"]);
            self.started |= self.bytes > 0 || self.output.unwrap_or_default() > 0;
            return;
        }
        let meta = &event["usageMetadata"];
        if let Some(input) = meta["promptTokenCount"].as_i64() {
            self.input = Some(input.max(0));
            self.cached = meta["cachedContentTokenCount"]
                .as_i64()
                .unwrap_or(0)
                .clamp(0, input.max(0));
            self.output = meta["totalTokenCount"]
                .as_i64()
                .map(|total| total.saturating_sub(input).max(0))
                .or_else(|| {
                    meta["candidatesTokenCount"].as_i64().map(|value| {
                        value
                            .saturating_add(meta["thoughtsTokenCount"].as_i64().unwrap_or(0))
                            .max(0)
                    })
                });
        }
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
