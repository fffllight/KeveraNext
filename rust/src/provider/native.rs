use super::{request_options::RequestOptions, sse::SseDecoder, *};
use crate::{
    api::providers::{ModelInput, SupplierInput},
    error::CoreError,
    tool::{ToolCall, ToolResult},
};
use base64::Engine;
use futures_util::{StreamExt, stream};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet, VecDeque};

pub(crate) struct NativeProvider {
    client: reqwest::Client,
    endpoint: reqwest::Url,
    key: String,
    model: ModelInput,
    options: RequestOptions,
    claude: bool,
}
impl NativeProvider {
    pub fn new(
        p: &SupplierInput,
        m: &ModelInput,
        key: &str,
        options: RequestOptions,
        client: reqwest::Client,
    ) -> Result<Self, CoreError> {
        if key.trim().is_empty() {
            return Err(CoreError::invalid_input("API key is required."));
        }
        let mut endpoint = super::catalog::base_url(p)?;
        let claude = m.protocol == "claude_messages";
        if claude {
            endpoint.set_path(&format!(
                "{}/messages",
                endpoint.path().trim_end_matches('/')
            ));
        } else {
            endpoint
                .path_segments_mut()
                .map_err(|_| CoreError::invalid_input("Invalid API root."))?
                .pop_if_empty()
                .extend([
                    "v1beta",
                    "models",
                    &format!(
                        "{}:streamGenerateContent",
                        m.model.trim_start_matches("models/")
                    ),
                ]);
            endpoint.set_query(Some("alt=sse"));
        }
        Ok(Self {
            client,
            endpoint,
            key: key.trim().into(),
            model: m.clone(),
            options,
            claude,
        })
    }
}

fn push_message(messages: &mut Vec<Value>, claude: bool, role: &str, parts: Vec<Value>) {
    if parts.is_empty() {
        return;
    }
    let key = if claude { "content" } else { "parts" };
    if let Some(last) = messages.last_mut()
        && last["role"] == role
        && let Some(existing) = last[key].as_array_mut()
    {
        existing.extend(parts);
        return;
    }
    messages.push(json!({"role":role,key:parts}));
}

fn result_value(result: &ToolResult) -> Value {
    match result {
        ToolResult::Success {
            output,
            attachments,
        } => {
            if attachments.is_empty() {
                output.clone()
            } else {
                json!({"output":output,"attachments":attachments})
            }
        }
        ToolResult::Failure { error } => json!({"error":error.message}),
    }
}

fn replay_turns(
    message: &CanonicalMessage,
    continuation: &ProviderContinuation,
    claude: bool,
) -> Result<Vec<Value>, CoreError> {
    if continuation.schema_version != 1 {
        return Err(CoreError::storage(
            "Unsupported native continuation version.",
        ));
    }
    let turns: Vec<Value> = serde_json::from_str(&continuation.payload)
        .map_err(|_| CoreError::storage("Invalid native continuation."))?;
    let key = if claude { "content" } else { "parts" };
    let existing = turns
        .iter()
        .filter_map(|t| t[key].as_array())
        .flatten()
        .filter_map(|p| {
            if claude {
                p["tool_use_id"].as_str()
            } else {
                p["functionResponse"]["id"].as_str()
            }
        })
        .collect::<HashSet<_>>();
    let mut replayed = Vec::new();
    for turn in &turns {
        replayed.push(turn.clone());
        let mut results = Vec::new();
        for part in turn[key].as_array().into_iter().flatten() {
            let call = if claude {
                if part["type"] != "tool_use" {
                    continue;
                }
                part
            } else {
                let Some(call) = part.get("functionCall") else {
                    continue;
                };
                call
            };
            let Some(id) = call["id"].as_str() else {
                return Err(CoreError::storage(
                    "Native continuation has a call without ID.",
                ));
            };
            if existing.contains(id) {
                continue;
            }
            for part in &message.parts {
                if let CanonicalMessagePart::ToolResult {
                    call_id,
                    name,
                    result,
                } = part
                    && call_id == id
                {
                    results.push(if claude{json!({"type":"tool_result","tool_use_id":id,"content":result_value(result).to_string(),"is_error":matches!(result,ToolResult::Failure{..})})}else{json!({"functionResponse":{"id":id,"name":name,"response":{"result":result_value(result)}}})});
                }
            }
        }
        push_message(&mut replayed, claude, "user", results);
    }
    Ok(replayed)
}

/// How a Claude model accepts thinking configuration.
#[derive(Clone, Copy, Debug, PartialEq)]
enum ClaudeThinking {
    /// Pre-4.6 models: `budget_tokens`.
    Budget,
    /// Opus/Sonnet 4.6-4.8: adaptive only when requested; `xhigh` arrived with 4.7.
    Adaptive { xhigh: bool },
    /// Opus/Sonnet 5: adaptive also runs when `thinking` is omitted.
    AdaptiveDefault,
    /// Fable, Mythos, Opus 5.5: `disabled` and `budget_tokens` are both rejected.
    AlwaysOn,
}

fn claude_thinking(model: &str) -> ClaudeThinking {
    let normalized = model.replace('.', "-");
    let tokens = normalized.split('-').collect::<Vec<_>>();
    if tokens.iter().any(|t| matches!(*t, "fable" | "mythos")) {
        return ClaudeThinking::AlwaysOn;
    }
    let Some(i) = tokens.iter().position(|t| matches!(*t, "opus" | "sonnet")) else {
        return ClaudeThinking::Budget;
    };
    // Date suffixes (claude-3-7-sonnet-20250219) are not versions.
    let version = |offset: usize| {
        tokens
            .get(i + offset)
            .and_then(|t| t.parse::<u32>().ok())
            .filter(|v| *v < 100)
    };
    match (tokens[i], version(1), version(2)) {
        ("opus", Some(5), Some(minor)) if minor >= 5 => ClaudeThinking::AlwaysOn,
        (_, Some(major), _) if major >= 5 => ClaudeThinking::AdaptiveDefault,
        (_, Some(4), Some(6)) => ClaudeThinking::Adaptive { xhigh: false },
        (_, Some(4), Some(7 | 8)) => ClaudeThinking::Adaptive { xhigh: true },
        _ => ClaudeThinking::Budget,
    }
}

fn build_body(
    model: &ModelInput,
    claude: bool,
    request: &CanonicalGenerationRequest,
) -> Result<(Value, Vec<Value>), CoreError> {
    let mut messages = Vec::new();
    let mut response_prefix = Vec::new();
    let mut system = Vec::new();
    let mut inline_bytes = 0usize;
    for message in &request.messages {
        if let Some(c) = &request.cancellation
            && c.is_cancelled()
        {
            return Err(CoreError::cancelled());
        }
        if message.name.is_some() {
            return Err(CoreError::named_messages_unsupported());
        }
        let role = match message.role {
            CanonicalMessageRole::System => "system",
            CanonicalMessageRole::User => "user",
            CanonicalMessageRole::Assistant => {
                if claude {
                    "assistant"
                } else {
                    "model"
                }
            }
        };
        let replay = request.continuations.iter().rev().find(|c| {
            Some(&c.owner_message_id) == message.source_message_id.as_ref()
                && c.provider == model.protocol
                && c.model == model.model
        });
        let is_response =
            message.source_message_id.as_deref() == Some(&request.response_message_id);
        let mut turns = Vec::new();
        let mut parts = Vec::new();
        if let Some(replay) = replay {
            let turns = replay_turns(message, replay, claude)?;
            if is_response {
                response_prefix = turns.clone();
            }
            messages.extend(turns);
            continue;
        }
        for part in &message.parts {
            match part {
                // Claude/Gemini thinking replays with its signature through the
                // provider continuation above, never as plain text.
                CanonicalMessagePart::Reasoning(_) => {}
                CanonicalMessagePart::Text(text) => {
                    if role == "system" {
                        system.push(text.clone());
                    } else {
                        parts.push(if claude {
                            json!({"type":"text","text":text})
                        } else {
                            json!({"text":text})
                        });
                    }
                }
                CanonicalMessagePart::Image { asset_id, .. } => {
                    if role != "user" {
                        return Err(CoreError::invalid_input(
                            "Images are only supported in user messages.",
                        ));
                    }
                    let resolver = request
                        .asset_resolver
                        .as_ref()
                        .ok_or_else(|| CoreError::internal("Image resolver is unavailable."))?;
                    let (asset, path) = resolver.resolve_asset(asset_id)?;
                    inline_bytes = inline_bytes.saturating_add(asset.byte_size as usize);
                    if inline_bytes > 15 * 1024 * 1024 {
                        return Err(CoreError::invalid_input(
                            "Inline images exceed request size limit.",
                        ));
                    }
                    let bytes = std::fs::read(path)
                        .map_err(|_| CoreError::internal("Could not read image."))?;
                    let data = base64::engine::general_purpose::STANDARD.encode(bytes);
                    parts.push(if claude{json!({"type":"image","source":{"type":"base64","media_type":asset.mime_type,"data":data}})}else{json!({"inlineData":{"mimeType":asset.mime_type,"data":data}})});
                }
                CanonicalMessagePart::ToolCall(call) => parts.push(if claude {
                    json!({"type":"tool_use","id":call.id,"name":call.name,"input":call.arguments})
                } else {
                    json!({"functionCall":{"id":call.id,"name":call.name,"args":call.arguments}})
                }),
                CanonicalMessagePart::ToolResult {
                    call_id,
                    name,
                    result,
                } => {
                    push_message(&mut turns, claude, role, std::mem::take(&mut parts));
                    let result = if claude {
                        json!({"type":"tool_result","tool_use_id":call_id,"content":result_value(result).to_string(),"is_error":matches!(result,ToolResult::Failure{..})})
                    } else {
                        json!({"functionResponse":{"id":call_id,"name":name,"response":{"result":result_value(result)}}})
                    };
                    push_message(&mut turns, claude, "user", vec![result]);
                }
            }
        }
        push_message(&mut turns, claude, role, parts);
        if is_response {
            response_prefix = turns.clone();
        }
        let key = if claude { "content" } else { "parts" };
        if let (Some(last), Some(first)) = (messages.last_mut(), turns.first_mut())
            && last["role"] == first["role"]
            && let Some(existing) = last[key].as_array_mut()
            && let Some(parts) = first[key].as_array_mut()
        {
            existing.append(parts);
            turns.remove(0);
        }
        messages.extend(turns);
    }
    let mut body = if claude {
        json!({"model":model.model,"messages":messages,"stream":true,"max_tokens":4096})
    } else {
        json!({"contents":messages})
    };
    if !system.is_empty() {
        if claude {
            body["system"] = json!(system.join("\n\n"));
        } else {
            body["systemInstruction"] = json!({"parts":[{"text":system.join("\n\n")}]});
        }
    }
    if !request.tool_definitions.is_empty() {
        let tools = request
            .tool_definitions
            .iter()
            .map(|t| {
                if claude {
                    json!({"name":t.name,"description":t.description,"input_schema":t.input_schema})
                } else {
                    json!({"name":t.name,"description":t.description,"parameters":t.input_schema})
                }
            })
            .collect::<Vec<_>>();
        body["tools"] = if claude {
            json!(tools)
        } else {
            json!([{"functionDeclarations":tools}])
        };
    }
    let effort = if model.reasoning == Some(false) {
        Some("off")
    } else {
        model.reasoning_effort.as_deref()
    };
    if claude {
        let thinking = claude_thinking(&model.model);
        if thinking != ClaudeThinking::Budget {
            // Thinking tokens count toward max_tokens even when their text is not
            // returned, so a thinking-off sized cap truncates replies.
            body["max_tokens"] = json!(model.response_reserve_tokens.unwrap_or(64_000));
        }
        // Current models default to `display: "omitted"`, which streams empty
        // thinking blocks and leaves the reasoning view blank.
        let adaptive = json!({"type":"adaptive","display":"summarized"});
        match (effort, thinking) {
            (None | Some("auto"), ClaudeThinking::AdaptiveDefault | ClaudeThinking::AlwaysOn) => {
                body["thinking"] = adaptive;
            }
            (None | Some("auto"), _) => {}
            // Thinking cannot be disabled here (`disabled` is a 400); lowest effort
            // is the closest request, and the omitted display keeps it hidden.
            (Some("off"), ClaudeThinking::AlwaysOn) => {
                body["output_config"] = json!({"effort":"low"});
            }
            (Some("off"), _) => body["thinking"] = json!({"type":"disabled"}),
            (Some(effort), ClaudeThinking::Budget) => {
                let budget = match effort {
                    "minimal" => 1024,
                    "low" => 2048,
                    "medium" => 4096,
                    "high" => 8192,
                    _ => 16384,
                };
                body["thinking"] = json!({"type":"enabled","budget_tokens":budget});
                body["max_tokens"] = json!(budget + 4096);
            }
            (Some(effort), thinking) => {
                let effort = match effort {
                    "minimal" => "low",
                    "xhigh" if thinking == ClaudeThinking::Adaptive { xhigh: false } => "high",
                    other => other,
                };
                body["thinking"] = adaptive;
                body["output_config"] = json!({"effort":effort});
            }
        }
    } else if let Some(effort) = effort
        && let Some(parsed) = ReasoningEffort::parse(effort)
    {
        if model.model.contains("2.5") {
            let budget = match effort {
                "off" => 0,
                "auto" => -1,
                "minimal" => 1024,
                "low" => 2048,
                "medium" => 4096,
                "high" => 8192,
                _ => 16384,
            };
            body["generationConfig"] =
                json!({"thinkingConfig":{"thinkingBudget":budget,"includeThoughts":effort!="off"}});
        } else if let Some(level) = super::effort::gemini_thinking_level(&model.model, Some(parsed))
        {
            body["generationConfig"] = json!({"thinkingConfig":{"thinkingLevel":level.to_ascii_uppercase(),"includeThoughts":effort!="off"}});
        }
    }
    Ok((body, response_prefix))
}

impl Provider for NativeProvider {
    fn generate(&self, request: CanonicalGenerationRequest) -> ProviderFuture {
        if request.sampling.is_some() {
            return Box::pin(async { Err(CoreError::preset_sampling_unsupported()) });
        }
        let prepared = self
            .options
            .validate_request(&request)
            .and_then(|()| build_body(&self.model, self.claude, &request))
            .and_then(|(body, prefix)| self.options.apply(body).map(|body| (body, prefix)));
        let client = self.client.clone();
        let endpoint = self.endpoint.clone();
        let key = self.key.clone();
        let headers = self.options.headers.clone();
        let claude = self.claude;
        let cancellation = request.cancellation.clone();
        Box::pin(async move {
            let (body, prefix) = prepared?;
            let mut builder = client
                .post(endpoint)
                .headers(headers.clone())
                .header("accept", "text/event-stream")
                .json(&body);
            builder = if claude {
                let builder = builder.header("x-api-key", key);
                if headers.contains_key("anthropic-version") {
                    builder
                } else {
                    builder.header("anthropic-version", "2023-06-01")
                }
            } else {
                builder.header("x-goog-api-key", key)
            };
            let send = builder.send();
            let response=if let Some(token)=&cancellation{tokio::select!{biased; _=token.cancelled()=>return Err(CoreError::cancelled()),r=send=>r}}else{send.await}.map_err(|_|CoreError::network("Provider request failed."))?;
            if !response.status().is_success() {
                return Err(super::request_options::redact_error(
                    &headers,
                    http::decode_http_error(response).await,
                ));
            }
            let state = (
                response.bytes_stream().boxed(),
                SseDecoder::default(),
                NativeDecoder::new(claude, prefix),
                false,
                cancellation,
            );
            let output = stream::unfold(
                state,
                |(mut bytes, mut sse, mut decoder, mut done, cancellation)| async move {
                    loop {
                        if let Some(event) = decoder.events.pop_front() {
                            return Some((event, (bytes, sse, decoder, done, cancellation)));
                        }
                        if done || decoder.terminal {
                            return None;
                        }
                        let chunk = if let Some(token) = &cancellation {
                            tokio::select! {biased; _=token.cancelled()=>{done=true;decoder.events.push_back(ProviderEvent::Failed(CoreError::cancelled()));continue;},chunk=bytes.next()=>chunk}
                        } else {
                            bytes.next().await
                        };
                        let result = match chunk {
                            Some(Ok(chunk)) => sse.push(&chunk),
                            Some(Err(_)) => {
                                Err(CoreError::network("Provider stream was interrupted."))
                            }
                            None => {
                                done = true;
                                sse.finish()
                            }
                        }
                        .and_then(|events| {
                            for event in events {
                                decoder.push(&event)?;
                            }
                            Ok(())
                        });
                        if let Err(error) = result {
                            done = true;
                            decoder.events.push_back(ProviderEvent::Failed(error));
                        } else if done && !decoder.terminal {
                            decoder
                                .events
                                .push_back(ProviderEvent::Failed(CoreError::protocol(
                                    "Provider stream ended without completion.",
                                )));
                        }
                    }
                },
            );
            Ok(Box::pin(
                output.map(move |event| super::request_options::redact_event(&headers, event)),
            ) as ProviderStream)
        })
    }
}

struct NativeDecoder {
    claude: bool,
    blocks: BTreeMap<u64, Value>,
    json_deltas: BTreeMap<u64, String>,
    open: HashSet<u64>,
    parts: Vec<Value>,
    events: VecDeque<ProviderEvent>,
    finish: Option<String>,
    started: bool,
    terminal: bool,
    input: Option<u64>,
    prefix: Vec<Value>,
    size: usize,
}
impl NativeDecoder {
    fn new(claude: bool, prefix: Vec<Value>) -> Self {
        Self {
            claude,
            blocks: BTreeMap::new(),
            json_deltas: BTreeMap::new(),
            open: HashSet::new(),
            parts: vec![],
            events: VecDeque::new(),
            finish: None,
            started: false,
            terminal: false,
            input: None,
            prefix,
            size: 0,
        }
    }
    fn push(&mut self, raw: &str) -> Result<(), CoreError> {
        if self.terminal {
            return Ok(());
        }
        self.size += raw.len();
        if self.size > 32 * 1024 * 1024 {
            return Err(CoreError::protocol("Native response exceeded size limit."));
        }
        let v: Value = serde_json::from_str(raw)
            .map_err(|_| CoreError::protocol("Invalid provider event JSON."))?;
        if let Some(error) = v.get("error") {
            let kind = error["type"].as_str().or_else(|| error["status"].as_str());
            let context = format!("provider stream error: {error}");
            return Err(match kind {
                Some("rate_limit_error" | "RESOURCE_EXHAUSTED") => {
                    CoreError::rate_limit("Provider rate limit reached.", context)
                }
                Some("authentication_error" | "UNAUTHENTICATED") => {
                    CoreError::authentication("Provider authentication failed.", context)
                }
                _ if error["code"].as_i64() == Some(429) => {
                    CoreError::rate_limit("Provider rate limit reached.", context)
                }
                _ => CoreError::provider(context),
            });
        }
        if self.claude {
            self.claude_event(v)
        } else {
            self.gemini_event(v)
        }
    }
    fn claude_event(&mut self, v: Value) -> Result<(), CoreError> {
        match v["type"].as_str().unwrap_or("") {
            "message_start" => {
                if self.started {
                    return Err(CoreError::protocol("Duplicate message start."));
                }
                self.started = true;
                self.input = v["message"]["usage"]["input_tokens"].as_u64();
            }
            "content_block_start" => {
                let i = v["index"]
                    .as_u64()
                    .ok_or_else(|| CoreError::protocol("Missing block index."))?;
                if !self.started || self.blocks.contains_key(&i) {
                    return Err(CoreError::protocol("Invalid block start."));
                }
                let b = v["content_block"].clone();
                if let Some(t) = b["text"].as_str().filter(|s| !s.is_empty()) {
                    self.events.push_back(ProviderEvent::TextDelta(t.into()));
                }
                self.blocks.insert(i, b);
                self.open.insert(i);
            }
            "content_block_delta" => {
                let i = v["index"]
                    .as_u64()
                    .ok_or_else(|| CoreError::protocol("Missing block index."))?;
                if !self.open.contains(&i) {
                    return Err(CoreError::protocol("Delta outside an open block."));
                }
                let b = self
                    .blocks
                    .get_mut(&i)
                    .ok_or_else(|| CoreError::protocol("Unknown block."))?;
                let d = &v["delta"];
                let (field, event) = match d["type"].as_str().unwrap_or("") {
                    "text_delta" => ("text", 0),
                    "thinking_delta" => ("thinking", 1),
                    "signature_delta" => ("signature", 2),
                    "input_json_delta" => {
                        self.json_deltas.entry(i).or_default().push_str(
                            d["partial_json"].as_str().ok_or_else(|| {
                                CoreError::protocol("Invalid tool argument delta.")
                            })?,
                        );
                        return Ok(());
                    }
                    _ => return Ok(()),
                };
                let text = d[field]
                    .as_str()
                    .ok_or_else(|| CoreError::protocol("Invalid text delta."))?;
                let mut accumulated = b[field].as_str().unwrap_or("").to_owned();
                accumulated.push_str(text);
                b[field] = json!(accumulated);
                if event == 0 {
                    self.events.push_back(ProviderEvent::TextDelta(text.into()));
                } else if event == 1 {
                    self.events
                        .push_back(ProviderEvent::ReasoningDelta(text.into()));
                }
            }
            "content_block_stop" => {
                let i = v["index"]
                    .as_u64()
                    .ok_or_else(|| CoreError::protocol("Missing block index."))?;
                if !self.open.remove(&i) {
                    return Err(CoreError::protocol("Unknown block stop."));
                }
                if let Some(raw) = self.json_deltas.remove(&i) {
                    self.blocks
                        .get_mut(&i)
                        .ok_or_else(|| CoreError::protocol("Unknown block."))?["input"] =
                        if raw.trim().is_empty() {
                            json!({})
                        } else {
                            serde_json::from_str(&raw)
                                .map_err(|_| CoreError::protocol("Malformed tool arguments."))?
                        };
                }
            }
            "message_delta" => {
                self.finish = v["delta"]["stop_reason"]
                    .as_str()
                    .map(str::to_owned)
                    .or(self.finish.take());
                self.events
                    .push_back(ProviderEvent::UsageUpdated(TokenUsage {
                        input_tokens: self.input,
                        output_tokens: v["usage"]["output_tokens"].as_u64(),
                        total_tokens: None,
                    }));
            }
            "message_stop" => {
                if !self.started || !self.open.is_empty() {
                    return Err(CoreError::protocol("Incomplete native message."));
                }
                self.parts = self.blocks.values().cloned().collect();
                self.complete()?;
            }
            _ => (),
        }
        Ok(())
    }
    fn gemini_event(&mut self, v: Value) -> Result<(), CoreError> {
        if let Some(usage) = v.get("usageMetadata") {
            self.events
                .push_back(ProviderEvent::UsageUpdated(TokenUsage {
                    input_tokens: usage["promptTokenCount"].as_u64(),
                    output_tokens: usage["candidatesTokenCount"]
                        .as_u64()
                        .map(|n| n + usage["thoughtsTokenCount"].as_u64().unwrap_or(0)),
                    total_tokens: usage["totalTokenCount"].as_u64(),
                }));
        }
        if v["promptFeedback"]["blockReason"].is_string() {
            return Err(CoreError::provider(format!(
                "Gemini blocked the prompt: {}",
                v["promptFeedback"]["blockReason"]
            )));
        }
        let Some(candidates) = v["candidates"].as_array() else {
            return Ok(());
        };
        if candidates.len() > 1 {
            return Err(CoreError::protocol("Multiple candidates are unsupported."));
        }
        let Some(c) = candidates.first() else {
            return Ok(());
        };
        if let Some(parts) = c["content"]["parts"].as_array() {
            for part in parts {
                if part.get("inlineData").is_some()
                    || part.get("fileData").is_some()
                    || part.get("executableCode").is_some()
                    || part.get("codeExecutionResult").is_some()
                {
                    return Err(CoreError::protocol(
                        "This model returned unsupported generated media or a provider-hosted tool result.",
                    ));
                }
                let mut part = part.clone();
                if let Some(text) = part["text"].as_str() {
                    self.events.push_back(if part["thought"] == true {
                        ProviderEvent::ReasoningDelta(text.into())
                    } else {
                        ProviderEvent::TextDelta(text.into())
                    });
                }
                if let Some(call) = part.get_mut("functionCall")
                    && call.get("id").is_none()
                {
                    call["id"] = json!(uuid::Uuid::new_v4().to_string());
                }
                self.parts.push(part);
            }
        }
        if let Some(reason) = c["finishReason"].as_str() {
            self.finish = Some(reason.into());
            self.complete()?;
        }
        Ok(())
    }
    fn complete(&mut self) -> Result<(), CoreError> {
        let reason = self
            .finish
            .as_deref()
            .ok_or_else(|| CoreError::protocol("Missing native finish reason."))?;
        if reason == "refusal" {
            return Err(CoreError::provider(
                "the model declined the request (stop_reason: refusal)",
            ));
        }
        if !matches!(
            reason,
            "end_turn"
                | "stop_sequence"
                | "max_tokens"
                | "model_context_window_exceeded"
                | "tool_use"
                | "STOP"
                | "MAX_TOKENS"
                | "pause_turn"
        ) {
            return Err(
                if !self.claude
                    && matches!(
                        reason,
                        "SAFETY"
                            | "PROHIBITED_CONTENT"
                            | "RECITATION"
                            | "BLOCKLIST"
                            | "SPII"
                            | "IMAGE_SAFETY"
                            | "IMAGE_PROHIBITED_CONTENT"
                            | "IMAGE_RECITATION"
                            | "ESCALATION"
                    )
                {
                    CoreError::provider(format!(
                        "Gemini blocked the response (finishReason: {reason})"
                    ))
                } else if !self.claude && reason == "MALFORMED_FUNCTION_CALL" {
                    CoreError::provider("Gemini returned a malformed function call.")
                } else {
                    CoreError::protocol(format!("Unsupported native finish reason: {reason}"))
                },
            );
        }
        if self.claude && reason == "pause_turn" {
            return Err(CoreError::provider(
                "Claude paused the turn; server-tool continuation is unsupported.",
            ));
        }
        let mut calls = Vec::new();
        let mut ids = HashSet::new();
        for part in &self.parts {
            let call = if self.claude {
                if part["type"] != "tool_use" {
                    continue;
                }
                part
            } else {
                let Some(c) = part.get("functionCall") else {
                    continue;
                };
                c
            };
            let id = call["id"]
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or_else(|| CoreError::protocol("Tool call is missing its ID."))?;
            let name = call["name"]
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or_else(|| CoreError::protocol("Tool call is missing its name."))?;
            let args = call[if self.claude { "input" } else { "args" }].clone();
            if !ids.insert(id) || !args.is_object() {
                return Err(CoreError::protocol("Invalid or duplicate tool call."));
            }
            calls.push(ToolCall {
                id: id.into(),
                name: name.into(),
                arguments: args,
            });
        }
        if self.claude && ((reason == "tool_use") == calls.is_empty()) {
            return Err(CoreError::protocol(
                "Tool calls disagree with finish reason.",
            ));
        }
        if !calls.is_empty()
            && matches!(
                reason,
                "max_tokens" | "model_context_window_exceeded" | "MAX_TOKENS"
            )
        {
            return Err(CoreError::protocol("Tool call was truncated."));
        }
        self.prefix.push(if self.claude {
            json!({"role":"assistant","content":self.parts})
        } else {
            json!({"role":"model","parts":self.parts})
        });
        let continuation = Some(NewProviderContinuation {
            schema_version: 1,
            payload: serde_json::to_string(&self.prefix)
                .map_err(|_| CoreError::internal("Could not serialize native continuation."))?,
        });
        self.events.push_back(if calls.is_empty() {
            ProviderEvent::Completed {
                finish_reason: if matches!(
                    reason,
                    "max_tokens" | "model_context_window_exceeded" | "MAX_TOKENS"
                ) {
                    ProviderFinishReason::Length
                } else {
                    ProviderFinishReason::Stop
                },
                continuation,
            }
        } else {
            ProviderEvent::ToolCallsRequested {
                calls,
                continuation,
            }
        });
        self.terminal = true;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::CoreErrorKind;
    #[test]
    fn claude_empty_tool_argument_delta_keeps_empty_object() {
        let mut decoder = NativeDecoder::new(true, vec![]);
        for event in [
            json!({"type":"message_start","message":{}}),
            json!({"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":"call","name":"clock","input":{}}}),
            json!({"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"  "}}),
            json!({"type":"content_block_stop","index":0}),
            json!({"type":"message_delta","delta":{"stop_reason":"tool_use"}}),
            json!({"type":"message_stop"}),
        ] {
            decoder.push(&event.to_string()).unwrap();
        }
        assert!(
            matches!(decoder.events.pop_back(), Some(ProviderEvent::ToolCallsRequested { calls, .. }) if calls[0].arguments == json!({}))
        );
    }
    #[test]
    fn native_stream_errors_keep_provider_kind_and_context() {
        for (claude, event, expected) in [
            (
                true,
                json!({"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}),
                CoreErrorKind::Provider,
            ),
            (
                true,
                json!({"type":"error","error":{"type":"rate_limit_error","message":"Slow down"}}),
                CoreErrorKind::RateLimit,
            ),
            (
                false,
                json!({"error":{"code":429,"status":"RESOURCE_EXHAUSTED","message":"Quota"}}),
                CoreErrorKind::RateLimit,
            ),
        ] {
            let error = NativeDecoder::new(claude, vec![])
                .push(&event.to_string())
                .unwrap_err();
            assert_eq!(error.kind, expected);
            assert!(error.debug_context.contains("message"));
        }
    }

    #[test]
    fn native_documented_finish_reasons_are_classified() {
        for (claude, reason, expected) in [
            (
                true,
                "model_context_window_exceeded",
                Some(ProviderFinishReason::Length),
            ),
            (true, "pause_turn", None),
            (false, "SAFETY", None),
            (false, "PROHIBITED_CONTENT", None),
            (false, "RECITATION", None),
            (false, "MALFORMED_FUNCTION_CALL", None),
        ] {
            let mut decoder = NativeDecoder::new(claude, vec![]);
            decoder.finish = Some(reason.into());
            match expected {
                Some(expected) => {
                    decoder.complete().unwrap();
                    assert!(
                        matches!(decoder.events.pop_back(), Some(ProviderEvent::Completed { finish_reason, .. }) if finish_reason == expected)
                    );
                }
                None => assert_eq!(
                    decoder.complete().unwrap_err().kind,
                    CoreErrorKind::Provider
                ),
            }
        }
    }
    #[test]
    fn claude_requires_closed_blocks_and_preserves_thinking_for_tools() {
        let mut decoder = NativeDecoder::new(true, vec![]);
        for event in [
            json!({"type":"message_start","message":{"usage":{"input_tokens":3}}}),
            json!({"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":""}}),
            json!({"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"think"}}),
            json!({"type":"content_block_delta","index":0,"delta":{"type":"signature_delta","signature":"signed"}}),
            json!({"type":"content_block_stop","index":0}),
            json!({"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"call1","name":"echo","input":{}}}),
            json!({"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"{\"text\":"}}),
            json!({"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"\"ok\"}"}}),
            json!({"type":"content_block_stop","index":1}),
            json!({"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":9}}),
        ] {
            decoder.push(&event.to_string()).unwrap();
        }
        assert!(!decoder.terminal);
        decoder.push(r#"{"type":"message_stop"}"#).unwrap();
        let Some(ProviderEvent::ToolCallsRequested {
            calls,
            continuation: Some(c),
        }) = decoder.events.pop_back()
        else {
            panic!("expected tool request")
        };
        assert_eq!(calls[0].arguments, json!({"text":"ok"}));
        let message = CanonicalMessage {
            name: None,
            source_message_id: Some("m".into()),
            role: CanonicalMessageRole::Assistant,
            parts: vec![CanonicalMessagePart::ToolResult {
                call_id: "call1".into(),
                name: "echo".into(),
                result: ToolResult::Success {
                    output: json!("ok"),
                    attachments: vec![],
                },
            }],
        };
        let replay = replay_turns(
            &message,
            &ProviderContinuation {
                owner_message_id: "m".into(),
                provider: "claude_messages".into(),
                model: "claude".into(),
                schema_version: 1,
                payload: c.payload,
            },
            true,
        )
        .unwrap();
        assert_eq!(replay[0]["content"][0]["signature"], "signed");
        assert_eq!(replay[1]["content"][0]["tool_use_id"], "call1");
        let mut broken = NativeDecoder::new(true, vec![]);
        assert!(broken.push(r#"{"type":"message_stop"}"#).is_err());
    }
    #[test]
    fn gemini_chunk_boundaries_preserve_signatures_and_call_identity() {
        let event = json!({"candidates":[{"content":{"parts":[{"text":"想","thought":true,"thoughtSignature":"sig"},{"functionCall":{"id":"call","name":"echo","args":{"text":"ok"}},"thoughtSignature":"call-sig"}]},"finishReason":"STOP"}],"usageMetadata":{"promptTokenCount":5,"candidatesTokenCount":2,"thoughtsTokenCount":3,"totalTokenCount":10}});
        let wire = format!("data: {event}\n\n");
        let mut sse = SseDecoder::default();
        let mut decoder = NativeDecoder::new(false, vec![]);
        for byte in wire.bytes() {
            for raw in sse.push(&[byte]).unwrap() {
                decoder.push(&raw).unwrap();
            }
        }
        let Some(ProviderEvent::ToolCallsRequested {
            calls,
            continuation: Some(c),
        }) = decoder.events.pop_back()
        else {
            panic!("expected tool request")
        };
        assert_eq!(calls[0].id, "call");
        let raw: Value = serde_json::from_str(&c.payload).unwrap();
        assert_eq!(raw[0]["parts"][1]["thoughtSignature"], "call-sig");
        let mut broken = NativeDecoder::new(false, vec![]);
        broken
            .push(r#"{"candidates":[{"content":{"parts":[{"text":"partial"}]}}]}"#)
            .unwrap();
        assert!(!broken.terminal);
        assert!(broken.push(r#"{"error":{"message":"failed"}}"#).is_err());
    }
    #[test]
    fn continue_without_matching_model_state_preserves_original_on_replay() {
        for claude in [true, false] {
            let model = ModelInput {
                display_name: "Native".into(),
                model: "new-model".into(),
                protocol: if claude {
                    "claude_messages"
                } else {
                    "gemini_generate_content"
                }
                .into(),
                context_window_tokens: None,
                response_reserve_tokens: None,
                reasoning_effort: None,
                custom_body: "{}".into(),
                vision: None,
                tools: None,
                reasoning: None,
                favorite: false,
                single_system_message: false,
            };
            let mut request = CanonicalGenerationRequest {
                sampling: None,
                messages: vec![
                    CanonicalMessage {
                        name: None,
                        source_message_id: Some("earlier".into()),
                        role: CanonicalMessageRole::Assistant,
                        parts: vec![CanonicalMessagePart::Text("Earlier reply".into())],
                    },
                    CanonicalMessage {
                        name: None,
                        source_message_id: Some("response".into()),
                        role: CanonicalMessageRole::Assistant,
                        parts: vec![CanonicalMessagePart::Text("Original".into())],
                    },
                ],
                continuations: vec![ProviderContinuation {
                    owner_message_id: "response".into(),
                    provider: model.protocol.clone(),
                    model: "old-model".into(),
                    schema_version: 1,
                    payload: "[]".into(),
                }],
                tool_definitions: vec![],
                response_message_id: "response".into(),
                asset_resolver: None,
                cancellation: None,
            };
            request.messages[0].name = Some("example_assistant".into());
            assert_eq!(
                build_body(&model, claude, &request).unwrap_err().code,
                "named_messages_unsupported"
            );
            request.messages[0].name = None;
            let (_, prefix) = build_body(&model, claude, &request).unwrap();
            let mut decoder = NativeDecoder::new(claude, prefix);
            let events = if claude {
                vec![
                    json!({"type":"message_start","message":{}}),
                    json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":" continued"}}),
                    json!({"type":"content_block_stop","index":0}),
                    json!({"type":"message_delta","delta":{"stop_reason":"end_turn"}}),
                    json!({"type":"message_stop"}),
                ]
            } else {
                vec![
                    json!({"candidates":[{"content":{"parts":[{"text":" continued"}]},"finishReason":"STOP"}]}),
                ]
            };
            for event in events {
                decoder.push(&event.to_string()).unwrap();
            }
            let Some(ProviderEvent::Completed {
                continuation: Some(continuation),
                ..
            }) = decoder.events.pop_back()
            else {
                panic!("expected completion");
            };
            assert!(!continuation.payload.contains("Earlier reply"));
            request.continuations.push(ProviderContinuation {
                owner_message_id: "response".into(),
                provider: model.protocol.clone(),
                model: model.model.clone(),
                schema_version: continuation.schema_version,
                payload: continuation.payload,
            });
            request.messages[1].parts =
                vec![CanonicalMessagePart::Text("Original continued".into())];
            request.response_message_id = "next-response".into();
            let (body, prefix) = build_body(&model, claude, &request).unwrap();
            assert!(prefix.is_empty());
            let key = if claude { "content" } else { "parts" };
            let turns = body[if claude { "messages" } else { "contents" }]
                .as_array()
                .unwrap();
            let text: String = turns
                .iter()
                .flat_map(|t| t[key].as_array().unwrap())
                .filter_map(|p| p["text"].as_str())
                .collect();
            assert_eq!(text, "Earlier replyOriginal continued");
        }
    }

    #[test]
    fn claude_thinking_config_matches_each_model_generation() {
        let body = |model: &str, effort: Option<&str>| {
            let input = ModelInput {
                display_name: "Claude".into(),
                model: model.into(),
                protocol: "claude_messages".into(),
                context_window_tokens: None,
                response_reserve_tokens: None,
                reasoning_effort: effort.map(str::to_owned),
                custom_body: "{}".into(),
                vision: None,
                tools: None,
                reasoning: None,
                favorite: false,
                single_system_message: false,
            };
            let request = CanonicalGenerationRequest {
                sampling: None,
                messages: vec![CanonicalMessage {
                    name: None,
                    source_message_id: None,
                    role: CanonicalMessageRole::User,
                    parts: vec![CanonicalMessagePart::Text("Hi".into())],
                }],
                continuations: vec![],
                tool_definitions: vec![],
                response_message_id: "response".into(),
                asset_resolver: None,
                cancellation: None,
            };
            build_body(&input, true, &request).unwrap().0
        };
        let adaptive = json!({"type":"adaptive","display":"summarized"});

        let fable = body("claude-fable-5-1", Some("off"));
        assert!(fable.get("thinking").is_none());
        assert_eq!(fable["output_config"], json!({"effort":"low"}));
        assert_eq!(body("claude-opus-5-5", Some("high"))["thinking"], adaptive);

        let opus5 = body("claude-opus-5", None);
        assert_eq!(opus5["thinking"], adaptive);
        assert_eq!(opus5["max_tokens"], json!(64_000));
        assert_eq!(
            body("claude-opus-5", Some("off"))["thinking"],
            json!({"type":"disabled"})
        );

        assert!(body("claude-opus-4-8", None).get("thinking").is_none());
        assert_eq!(
            body("claude-opus-4-7", Some("xhigh"))["output_config"],
            json!({"effort":"xhigh"})
        );
        assert_eq!(
            body("claude-sonnet-4-6", Some("xhigh"))["output_config"],
            json!({"effort":"high"})
        );

        let legacy = body("claude-3-7-sonnet-20250219", Some("medium"));
        assert_eq!(
            legacy["thinking"],
            json!({"type":"enabled","budget_tokens":4096})
        );
        assert_eq!(legacy["max_tokens"], json!(8192));
        assert_eq!(body("claude-haiku-4-5", None)["max_tokens"], json!(4096));
    }

    #[test]
    fn claude_refusal_is_a_provider_error() {
        let mut decoder = NativeDecoder::new(true, Vec::new());
        for event in [
            json!({"type":"message_start","message":{"usage":{"input_tokens":1}}}),
            json!({"type":"message_delta","delta":{"stop_reason":"refusal"},"usage":{"output_tokens":0}}),
        ] {
            decoder.push(&event.to_string()).unwrap();
        }
        let error = decoder.push(r#"{"type":"message_stop"}"#).unwrap_err();
        assert_eq!(error.code, CoreError::provider("").code);
    }
}
