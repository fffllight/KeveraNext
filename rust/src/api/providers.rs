use super::{
    core::KeveraCore,
    provider_profiles::{ProviderSummaryView, ProviderTestResult},
};
use crate::{
    error::CoreError,
    provider::request_options::{RequestOptions, merge, parse_body},
    storage::{now_ms, provider_profiles},
};
use rusqlite::{OptionalExtension, params};

#[derive(Clone, Debug)]
pub struct SupplierInput {
    pub display_name: String,
    pub kind: String,
    pub base_url: String,
    pub allow_insecure_http: bool,
    pub custom_body: String,
}
#[derive(Clone, Debug)]
pub struct SupplierView {
    pub id: String,
    pub config: SupplierInput,
}
#[derive(Clone, Debug)]
pub struct ModelInput {
    pub display_name: String,
    pub model: String,
    pub protocol: String,
    pub context_window_tokens: Option<u64>,
    pub response_reserve_tokens: Option<u64>,
    pub reasoning_effort: Option<String>,
    pub custom_body: String,
    pub vision: Option<bool>,
    pub tools: Option<bool>,
    pub reasoning: Option<bool>,
    pub favorite: bool,
    /// Compatibility toggle for OpenAI-compatible Chat Completions only: some
    /// local chat templates reject any system message that is not first.
    pub single_system_message: bool,
}
#[derive(Clone, Debug)]
pub struct ModelView {
    pub id: String,
    pub provider_id: String,
    pub config: ModelInput,
    pub is_active: bool,
}
#[derive(Clone)]
pub struct RequestHeader {
    pub name: String,
    pub value: String,
}
impl std::fmt::Debug for RequestHeader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RequestHeader")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}
#[derive(Clone, Debug)]
pub struct DiscoveredModel {
    pub id: String,
    pub display_name: String,
}

const SUPPLIER_SELECT: &str =
    "SELECT id,display_name,kind,base_url,allow_insecure_http,custom_body FROM providers";
const MODEL_SELECT: &str = "SELECT id,provider_id,display_name,model,protocol,context_window_tokens,response_reserve_tokens,reasoning_effort,custom_body,vision,tools,reasoning,favorite,single_system_message FROM provider_models";

fn supplier_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<SupplierView> {
    Ok(SupplierView {
        id: r.get(0)?,
        config: SupplierInput {
            display_name: r.get(1)?,
            kind: r.get(2)?,
            base_url: r.get(3)?,
            allow_insecure_http: r.get(4)?,
            custom_body: r.get(5)?,
        },
    })
}
fn model_row(r: &rusqlite::Row<'_>, active: Option<&str>) -> rusqlite::Result<ModelView> {
    let id: String = r.get(0)?;
    Ok(ModelView {
        is_active: active == Some(id.as_str()),
        id,
        provider_id: r.get(1)?,
        config: ModelInput {
            display_name: r.get(2)?,
            model: r.get(3)?,
            protocol: r.get(4)?,
            context_window_tokens: r.get::<_, Option<i64>>(5)?.map(|v| v as u64),
            response_reserve_tokens: r.get::<_, Option<i64>>(6)?.map(|v| v as u64),
            reasoning_effort: r.get(7)?,
            custom_body: r.get(8)?,
            vision: r.get(9)?,
            tools: r.get(10)?,
            reasoning: r.get(11)?,
            favorite: r.get(12)?,
            single_system_message: r.get(13)?,
        },
    })
}
pub(crate) fn supplier(conn: &rusqlite::Connection, id: &str) -> Result<SupplierView, CoreError> {
    conn.query_row(
        &format!("{SUPPLIER_SELECT} WHERE id=?1"),
        [id],
        supplier_row,
    )
    .optional()?
    .ok_or_else(|| CoreError::not_found("Provider not found."))
}
pub(crate) fn model(conn: &rusqlite::Connection, id: &str) -> Result<ModelView, CoreError> {
    let active = provider_profiles::get_active_provider_profile_id(conn)?;
    conn.query_row(&format!("{MODEL_SELECT} WHERE id=?1"), [id], |r| {
        model_row(r, active.as_deref())
    })
    .optional()?
    .ok_or_else(|| CoreError::not_found("Model not found."))
}

fn persist_model(
    conn: &rusqlite::Connection,
    provider_id: &str,
    id: &str,
    input: &ModelInput,
) -> Result<(), CoreError> {
    conn.execute("INSERT INTO provider_models(id,provider_id,display_name,model,protocol,context_window_tokens,response_reserve_tokens,reasoning_effort,custom_body,vision,tools,reasoning,favorite,single_system_message,position,created_at_ms,updated_at_ms)
            VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,(SELECT COALESCE(MAX(position),-1)+1 FROM provider_models WHERE provider_id=?2),?15,?15)
            ON CONFLICT(id) DO UPDATE SET display_name=excluded.display_name,model=excluded.model,protocol=excluded.protocol,context_window_tokens=excluded.context_window_tokens,response_reserve_tokens=excluded.response_reserve_tokens,reasoning_effort=excluded.reasoning_effort,custom_body=excluded.custom_body,vision=excluded.vision,tools=excluded.tools,reasoning=excluded.reasoning,favorite=excluded.favorite,single_system_message=excluded.single_system_message,updated_at_ms=excluded.updated_at_ms",
            params![id,provider_id,input.display_name.trim(),input.model.trim(),input.protocol,input.context_window_tokens.map(|v|v as i64),input.response_reserve_tokens.map(|v|v as i64),input.reasoning_effort,input.custom_body,input.vision,input.tools,input.reasoning,input.favorite,input.single_system_message,now_ms()?])?;
    Ok(())
}

pub(crate) fn validate_supplier(input: &SupplierInput) -> Result<(), CoreError> {
    if input.display_name.trim().is_empty() {
        return Err(CoreError::invalid_input("Provider name is required."));
    }
    if !matches!(
        input.kind.as_str(),
        "openai_compatible" | "gemini" | "claude"
    ) {
        return Err(CoreError::invalid_input("Unknown provider kind."));
    }
    crate::provider::catalog::base_url(input)?;
    parse_body(&input.custom_body)?;
    Ok(())
}

pub(crate) fn validate_model(
    provider: &SupplierInput,
    input: &ModelInput,
) -> Result<(), CoreError> {
    if input.model.trim().is_empty() || input.display_name.trim().is_empty() {
        return Err(CoreError::invalid_input(
            "Model ID and display name are required.",
        ));
    }
    let valid = matches!(
        (provider.kind.as_str(), input.protocol.as_str()),
        (
            "openai_compatible",
            "openai_compatible" | "openai_responses"
        ) | ("gemini", "gemini_interactions" | "gemini_generate_content")
            | ("claude", "claude_messages")
    );
    if !valid {
        return Err(CoreError::invalid_input(
            "Protocol does not match provider.",
        ));
    }
    if input
        .context_window_tokens
        .is_some_and(|v| v > i64::MAX as u64)
        || input
            .response_reserve_tokens
            .is_some_and(|v| v > i64::MAX as u64)
    {
        return Err(CoreError::invalid_input(
            "Token limits exceed the supported range.",
        ));
    }
    match (input.context_window_tokens, input.response_reserve_tokens) {
        (Some(w), Some(r)) => crate::prompt::budget::PromptBudgetSpec {
            context_window_tokens: w,
            response_reserve_tokens: r,
        }
        .validate()?,
        (None, None) => (),
        _ => {
            return Err(CoreError::invalid_input(
                "Set both context window and response reserve, or neither.",
            ));
        }
    }
    if let Some(effort) = &input.reasoning_effort {
        if crate::provider::ReasoningEffort::parse(effort).is_none() {
            return Err(CoreError::invalid_input("Invalid reasoning effort."));
        }
        if input.reasoning == Some(false) && effort != "off" {
            return Err(CoreError::invalid_input(
                "Enable reasoning capability before setting an effort.",
            ));
        }
    }
    parse_body(&input.custom_body)?;
    Ok(())
}

pub(crate) fn options(
    provider: &SupplierInput,
    model: &ModelInput,
    headers: &[RequestHeader],
) -> Result<RequestOptions, CoreError> {
    validate_supplier(provider)?;
    validate_model(provider, model)?;
    let mut body = serde_json::Value::Object(parse_body(&provider.custom_body)?);
    merge(
        &mut body,
        serde_json::Value::Object(parse_body(&model.custom_body)?),
    );
    if model.reasoning == Some(false)
        && (["thinking", "reasoning", "reasoning_effort"]
            .iter()
            .any(|key| body.get(key).is_some())
            || body.pointer("/generationConfig/thinkingConfig").is_some()
            || body.pointer("/generation_config/thinking_level").is_some())
    {
        return Err(CoreError::invalid_input(
            "Enable reasoning capability before adding reasoning overrides.",
        ));
    }
    RequestOptions {
        body: body.as_object().cloned().unwrap_or_default(),
        vision: model.vision,
        tools: model.tools,
        ..Default::default()
    }
    .with_headers(
        &headers
            .iter()
            .map(|h| (h.name.clone(), h.value.clone()))
            .collect::<Vec<_>>(),
    )
}

fn runtime(
    provider: &SupplierInput,
    model: &ModelInput,
    key: Option<&str>,
    headers: &[RequestHeader],
    logs: std::sync::Arc<crate::logging::LogStore>,
    client: reqwest::Client,
) -> Result<crate::generation::ActiveProvider, CoreError> {
    use crate::generation::{ActiveProvider, ProviderKind, ProviderSummary};
    let options = options(provider, model, headers)?;
    let instance = crate::provider::catalog::build(
        provider,
        model,
        key.ok_or_else(|| {
            CoreError::invalid_input("Credentials are required to update the active model.")
        })?,
        options,
        client,
    )?;
    let summary = ProviderSummary {
        kind: match model.protocol.as_str() {
            "claude_messages" => ProviderKind::Claude,
            "gemini_generate_content" => ProviderKind::GeminiGenerateContent,
            "gemini_interactions" => ProviderKind::Gemini,
            _ => ProviderKind::OpenAiCompatible,
        },
        base_url: Some(
            crate::provider::catalog::base_url(provider)?
                .as_str()
                .trim_end_matches('/')
                .into(),
        ),
        model: model.model.clone(),
    };
    Ok(ActiveProvider {
        instance: crate::logging::logged_provider(
            instance,
            logs,
            &model.protocol,
            &model.model,
            summary.base_url.clone(),
        ),
        summary,
    })
}

struct TestGuard {
    core: std::sync::Arc<crate::generation::CoreInner>,
    id: String,
}
impl Drop for TestGuard {
    fn drop(&mut self) {
        if let Ok(mut tests) = self.core.provider_tests.lock() {
            tests.remove(&self.id);
        }
    }
}

impl KeveraCore {
    pub fn set_moments_model_credentials(
        &self,
        id: String,
        kind: String,
        base_url: String,
        api_key: String,
        headers: Vec<RequestHeader>,
    ) -> Result<(), CoreError> {
        let conn = self.inner.storage.lock()?;
        let m = model(&conn, &id)?;
        let p = supplier(&conn, &m.provider_id)?;
        if kind != p.config.kind || base_url != p.config.base_url {
            return Err(CoreError::invalid_input(
                "Moments credential target changed.",
            ));
        }
        options(&p.config, &m.config, &headers)?;
        *self
            .inner
            .moments_model_credentials
            .lock()
            .map_err(|_| CoreError::internal("Moments credential lock poisoned."))? =
            Some(crate::generation::MomentsModelCredentials {
                model_id: id,
                kind: p.config.kind,
                base_url: p.config.base_url,
                api_key,
                headers,
            });
        Ok(())
    }
    pub fn cancel_model_test(&self, id: String) -> Result<(), CoreError> {
        if let Some(token) = self
            .inner
            .provider_tests
            .lock()
            .map_err(|_| CoreError::internal("Model test lock poisoned."))?
            .get(&id)
        {
            token.cancel();
        }
        Ok(())
    }
    pub fn list_suppliers(&self) -> Result<Vec<SupplierView>, CoreError> {
        let conn = self.inner.storage.lock()?;
        Ok(conn
            .prepare(&format!(
                "{SUPPLIER_SELECT} ORDER BY position,created_at_ms"
            ))?
            .query_map([], supplier_row)?
            .collect::<Result<Vec<_>, _>>()?)
    }
    pub fn save_supplier(
        &self,
        id: Option<String>,
        input: SupplierInput,
        api_key: Option<String>,
        headers: Vec<RequestHeader>,
    ) -> Result<SupplierView, CoreError> {
        validate_supplier(&input)?;
        RequestOptions::default().with_headers(
            &headers
                .iter()
                .map(|h| (h.name.clone(), h.value.clone()))
                .collect::<Vec<_>>(),
        )?;
        let _reservation = self.inner.reserve_provider_mutation()?;
        let conn = self.inner.storage.lock()?;
        let id = if let Some(id) = id {
            supplier(&conn, &id)?;
            id
        } else {
            uuid::Uuid::new_v4().to_string()
        };
        let mut replacement = None;
        let mut stmt = conn.prepare("SELECT id FROM provider_models WHERE provider_id=?1")?;
        for model_id in stmt.query_map([&id], |r| r.get::<_, String>(0))? {
            let m = model(&conn, &model_id?)?;
            if m.is_active {
                replacement = Some(runtime(
                    &input,
                    &m.config,
                    api_key.as_deref(),
                    &headers,
                    std::sync::Arc::clone(&self.inner.logs),
                    self.inner.http.clone(),
                )?);
            }
            validate_model(&input, &m.config)?;
        }
        let mut active = self
            .inner
            .provider
            .lock()
            .map_err(|_| CoreError::internal("Provider lock poisoned."))?;
        let tx = conn.unchecked_transaction()?;
        tx.execute("INSERT INTO providers(id,display_name,kind,base_url,allow_insecure_http,custom_body,position,created_at_ms,updated_at_ms)
            VALUES(?1,?2,?3,?4,?5,?6,(SELECT COALESCE(MAX(position),-1)+1 FROM providers),?7,?7)
            ON CONFLICT(id) DO UPDATE SET display_name=excluded.display_name,kind=excluded.kind,base_url=excluded.base_url,allow_insecure_http=excluded.allow_insecure_http,custom_body=excluded.custom_body,updated_at_ms=excluded.updated_at_ms",
            params![id,input.display_name.trim(),input.kind,input.base_url.trim(),input.allow_insecure_http,input.custom_body,now_ms()?])?;
        let result = supplier(&tx, &id)?;
        tx.commit()?;
        if let Some(replacement) = replacement {
            *active = replacement;
        }
        Ok(result)
    }
    pub fn list_models(&self, provider_id: Option<String>) -> Result<Vec<ModelView>, CoreError> {
        let conn = self.inner.storage.lock()?;
        let active = provider_profiles::get_active_provider_profile_id(&conn)?;
        Ok(conn
            .prepare(&format!(
                "{MODEL_SELECT} WHERE ?1 IS NULL OR provider_id=?1 ORDER BY position,created_at_ms"
            ))?
            .query_map([provider_id], |r| model_row(r, active.as_deref()))?
            .collect::<Result<Vec<_>, _>>()?)
    }
    pub fn save_model(
        &self,
        provider_id: String,
        id: Option<String>,
        input: ModelInput,
        api_key: Option<String>,
        headers: Vec<RequestHeader>,
    ) -> Result<ModelView, CoreError> {
        let _reservation = self.inner.reserve_provider_mutation()?;
        let conn = self.inner.storage.lock()?;
        let provider = supplier(&conn, &provider_id)?;
        options(&provider.config, &input, &headers)?;
        let mut replacement = None;
        let id = if let Some(id) = id {
            let old = model(&conn, &id)?;
            if old.provider_id != provider_id {
                return Err(CoreError::invalid_input(
                    "Cannot move a model between providers.",
                ));
            }
            if old.is_active {
                replacement = Some(runtime(
                    &provider.config,
                    &input,
                    api_key.as_deref(),
                    &headers,
                    std::sync::Arc::clone(&self.inner.logs),
                    self.inner.http.clone(),
                )?);
            }
            id
        } else {
            uuid::Uuid::new_v4().to_string()
        };
        let mut active = self
            .inner
            .provider
            .lock()
            .map_err(|_| CoreError::internal("Provider lock poisoned."))?;
        let mut budget = self
            .inner
            .prompt_budget
            .lock()
            .map_err(|_| CoreError::internal("Prompt budget lock poisoned."))?;
        let tx = conn.unchecked_transaction()?;
        persist_model(&tx, &provider_id, &id, &input)?;
        let result = model(&tx, &id)?;
        tx.commit()?;
        if let Some(replacement) = replacement {
            *active = replacement;
            *budget = input
                .context_window_tokens
                .zip(input.response_reserve_tokens)
                .map(|(context_window_tokens, response_reserve_tokens)| {
                    crate::prompt::budget::PromptBudgetSpec {
                        context_window_tokens,
                        response_reserve_tokens,
                    }
                });
        }
        Ok(result)
    }
    /// Adds a discovery selection atomically, preserving existing model settings.
    pub fn add_discovered_models(
        &self,
        provider_id: String,
        inputs: Vec<ModelInput>,
        headers: Vec<RequestHeader>,
    ) -> Result<Vec<ModelView>, CoreError> {
        let _reservation = self.inner.reserve_provider_mutation()?;
        let mut conn = self.inner.storage.lock()?;
        let tx = conn.transaction()?;
        let provider = supplier(&tx, &provider_id)?;
        let mut existing = tx
            .prepare("SELECT model,protocol FROM provider_models WHERE provider_id=?1")?
            .query_map([&provider_id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })?
            .collect::<Result<std::collections::HashSet<_>, _>>()?;
        let mut added = Vec::new();
        for input in inputs {
            options(&provider.config, &input, &headers)?;
            if !existing.insert((input.model.trim().to_owned(), input.protocol.clone())) {
                continue;
            }
            let id = uuid::Uuid::new_v4().to_string();
            persist_model(&tx, &provider_id, &id, &input)?;
            added.push(model(&tx, &id)?);
        }
        tx.commit()?;
        Ok(added)
    }

    pub fn reorder_suppliers(&self, ids: Vec<String>) -> Result<(), CoreError> {
        let mut conn = self.inner.storage.lock()?;
        let tx = conn.transaction()?;
        let current = tx
            .prepare("SELECT id FROM providers")?
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<Result<std::collections::HashSet<_>, _>>()?;
        let requested = ids
            .iter()
            .cloned()
            .collect::<std::collections::HashSet<_>>();
        if current != requested || ids.len() != requested.len() {
            return Err(CoreError::invalid_input(
                "Order must contain every provider exactly once.",
            ));
        }
        for (position, id) in ids.iter().enumerate() {
            tx.execute(
                "UPDATE providers SET position=?2 WHERE id=?1",
                params![id, position as i64],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn set_model_favorite(&self, id: String, favorite: bool) -> Result<(), CoreError> {
        let conn = self.inner.storage.lock()?;
        model(&conn, &id)?;
        conn.execute(
            "UPDATE provider_models SET favorite=?2 WHERE id=?1",
            params![id, favorite],
        )?;
        Ok(())
    }
    pub fn reorder_models(&self, provider_id: String, ids: Vec<String>) -> Result<(), CoreError> {
        let mut conn = self.inner.storage.lock()?;
        let tx = conn.transaction()?;
        let current = tx
            .prepare("SELECT id FROM provider_models WHERE provider_id=?1")?
            .query_map([&provider_id], |r| r.get::<_, String>(0))?
            .collect::<Result<std::collections::HashSet<_>, _>>()?;
        let requested = ids
            .iter()
            .cloned()
            .collect::<std::collections::HashSet<_>>();
        if current != requested || ids.len() != requested.len() {
            return Err(CoreError::invalid_input(
                "Order must contain every model exactly once.",
            ));
        }
        for (position, id) in ids.iter().enumerate() {
            tx.execute(
                "UPDATE provider_models SET position=?2 WHERE id=?1",
                params![id, position as i64],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
    pub fn delete_models(&self, ids: Vec<String>) -> Result<(), CoreError> {
        let _reservation = self.inner.reserve_provider_mutation()?;
        let mut conn = self.inner.storage.lock()?;
        let tx = conn.transaction()?;
        let moments = crate::moments::storage::load_settings(&tx)?;
        for id in &ids {
            let m = model(&tx, id)?;
            if crate::generation::model_tasks::model_in_use(&tx, id)?
                || m.is_active
                || moments
                    .model_preset
                    .as_ref()
                    .and_then(|p| p.profile_id.as_ref())
                    == Some(id)
            {
                return Err(CoreError::invalid_input(
                    "Change the current, task or Moments model before deleting it.",
                ));
            }
        }
        for id in ids {
            tx.execute("DELETE FROM provider_models WHERE id=?1", [id])?;
        }
        tx.commit()?;
        Ok(())
    }
    pub fn delete_supplier(&self, id: String) -> Result<(), CoreError> {
        let _reservation = self.inner.reserve_provider_mutation()?;
        let conn = self.inner.storage.lock()?;
        supplier(&conn, &id)?;
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM provider_models WHERE provider_id=?1",
            [&id],
            |r| r.get(0),
        )?;
        if count != 0 {
            return Err(CoreError::invalid_input(
                "Delete the provider's models first.",
            ));
        }
        conn.execute("DELETE FROM providers WHERE id=?1", [id])?;
        Ok(())
    }
    pub async fn discover_models(
        &self,
        input: SupplierInput,
        api_key: String,
        headers: Vec<RequestHeader>,
    ) -> Result<Vec<DiscoveredModel>, CoreError> {
        validate_supplier(&input)?;
        crate::provider::catalog::discover(input, api_key, headers, self.inner.http.clone()).await
    }
    pub async fn activate_model(
        &self,
        id: String,
        credential_target: String,
        api_key: String,
        headers: Vec<RequestHeader>,
    ) -> Result<ProviderSummaryView, CoreError> {
        self.inner
            .activate_model_with_headers(&id, &credential_target, &api_key, &headers)
            .map(Into::into)
    }
    pub async fn test_model(
        &self,
        test_id: Option<String>,
        provider: SupplierInput,
        model: ModelInput,
        api_key: String,
        headers: Vec<RequestHeader>,
    ) -> Result<ProviderTestResult, CoreError> {
        use futures_util::StreamExt;
        let id = test_id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        let token = tokio_util::sync::CancellationToken::new();
        {
            let mut tests = self
                .inner
                .provider_tests
                .lock()
                .map_err(|_| CoreError::internal("Model test lock poisoned."))?;
            if tests.contains_key(&id) || tests.len() >= 8 {
                return Err(CoreError::invalid_input("Model test is already running."));
            }
            tests.insert(id.clone(), token.clone());
        }
        let _guard = TestGuard {
            core: std::sync::Arc::clone(&self.inner),
            id,
        };
        let options = options(&provider, &model, &headers)?;
        let instance = crate::provider::catalog::build(
            &provider,
            &model,
            &api_key,
            options,
            self.inner.http.clone(),
        )?;
        let start = std::time::Instant::now();
        let test_future = tokio::time::timeout(std::time::Duration::from_secs(30), async {
            let mut stream = instance
                .generate(crate::provider::CanonicalGenerationRequest {
                    sampling: None,
                    messages: vec![crate::provider::CanonicalMessage {
                        name: None,
                        source_message_id: None,
                        role: crate::provider::CanonicalMessageRole::User,
                        parts: vec![crate::provider::CanonicalMessagePart::Text(
                            "Reply OK.".into(),
                        )],
                    }],
                    continuations: vec![],
                    tool_definitions: vec![],
                    response_message_id: uuid::Uuid::new_v4().to_string(),
                    asset_resolver: None,
                    cancellation: Some(token.clone()),
                })
                .await?;
            while let Some(event) = stream.next().await {
                match event {
                    crate::provider::ProviderEvent::Completed { .. } => return Ok(()),
                    crate::provider::ProviderEvent::Failed(error) => return Err(error),
                    crate::provider::ProviderEvent::ToolCallsRequested { .. } => {
                        return Err(CoreError::protocol("Unexpected tool call in model test."));
                    }
                    _ => (),
                }
            }
            Err(CoreError::protocol(
                "Provider stream ended without completion.",
            ))
        });
        let outcome = tokio::select! {biased; _=token.cancelled()=>Ok(Err(CoreError::cancelled())),result=test_future=>result};
        let error = match outcome {
            Ok(result) => result.err(),
            Err(_) => Some(CoreError::network("Model test timed out.")),
        };
        Ok(ProviderTestResult {
            ok: error.is_none(),
            latency_ms: start.elapsed().as_millis() as i64,
            code: error.map_or_else(
                || "connection_successful".into(),
                |error| {
                    if error.is_cancelled() {
                        "model_test_cancelled".into()
                    } else {
                        error.code
                    }
                },
            ),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn provider() -> SupplierInput {
        SupplierInput {
            display_name: "Provider".into(),
            kind: "openai_compatible".into(),
            base_url: "https://example.com/v1".into(),
            allow_insecure_http: false,
            custom_body: r#"{"temperature":0.4}"#.into(),
        }
    }
    fn config() -> ModelInput {
        ModelInput {
            display_name: "Model".into(),
            model: "upstream".into(),
            protocol: "openai_compatible".into(),
            context_window_tokens: Some(8192),
            response_reserve_tokens: Some(1024),
            reasoning_effort: None,
            custom_body: "{}".into(),
            vision: None,
            tools: None,
            reasoning: None,
            favorite: false,
            single_system_message: false,
        }
    }
    #[tokio::test]
    async fn activation_rejects_credentials_read_before_endpoint_change() {
        let dir = tempfile::tempdir().unwrap();
        let core = KeveraCore::open(dir.path().to_str().unwrap().into(), false).unwrap();
        let p = core.save_supplier(None, provider(), None, vec![]).unwrap();
        let model = core
            .save_model(p.id.clone(), None, config(), None, vec![])
            .unwrap();
        let target =
            serde_json::to_string(&["openAiCompatible", p.config.base_url.as_str()]).unwrap();
        let mut changed = p.config;
        changed.base_url = "https://other.example/v1".into();
        core.save_supplier(Some(p.id), changed, None, vec![])
            .unwrap();
        let error = core
            .activate_model(
                model.id.clone(),
                target,
                "old-test-key".into(),
                vec![RequestHeader {
                    name: "x-auth".into(),
                    value: "old-test-header".into(),
                }],
            )
            .await
            .unwrap_err();
        assert!(error.debug_context.contains("target changed"));
        assert!(!core.list_models(None).unwrap()[0].is_active);
        let target =
            serde_json::to_string(&["openAiCompatible", "https://other.example/v1"]).unwrap();
        core.activate_model(model.id, target, "new-test-key".into(), vec![])
            .await
            .unwrap();
        assert!(core.list_models(None).unwrap()[0].is_active);
    }

    #[tokio::test]
    async fn multiple_models_survive_restart_and_active_edits_are_atomic() {
        let dir = tempfile::tempdir().unwrap();
        let core = KeveraCore::open(dir.path().to_str().unwrap().into(), false).unwrap();
        let p = core.save_supplier(None, provider(), None, vec![]).unwrap();
        let first = core
            .save_model(p.id.clone(), None, config(), None, vec![])
            .unwrap();
        let mut second = config();
        second.display_name = "Alternative".into();
        second.custom_body = r#"{"temperature":0.9}"#.into();
        let second = core
            .save_model(p.id.clone(), None, second, None, vec![])
            .unwrap();
        assert_ne!(first.id, second.id);
        core.activate_model(
            first.id.clone(),
            serde_json::to_string(&["openAiCompatible", p.config.base_url.trim_end_matches('/')])
                .unwrap(),
            "key".into(),
            vec![],
        )
        .await
        .unwrap();
        assert!(
            core.delete_models(vec![second.id.clone(), first.id.clone()])
                .is_err()
        );
        assert_eq!(core.list_models(None).unwrap().len(), 2);
        let mut changed = config();
        changed.model = "new-upstream".into();
        assert!(
            core.save_model(
                p.id.clone(),
                Some(first.id.clone()),
                changed.clone(),
                None,
                vec![]
            )
            .is_err()
        );
        assert_eq!(core.provider_summary().unwrap().model, "upstream");
        core.save_model(
            p.id.clone(),
            Some(first.id.clone()),
            changed,
            Some("key".into()),
            vec![],
        )
        .unwrap();
        assert_eq!(core.provider_summary().unwrap().model, "new-upstream");
        let reservation = core.inner.reserve_provider_mutation().unwrap();
        assert!(
            core.save_model(
                p.id.clone(),
                Some(first.id.clone()),
                config(),
                Some("key".into()),
                vec![]
            )
            .is_err()
        );
        drop(reservation);
        core.set_model_favorite(second.id.clone(), true).unwrap();
        drop(core);
        let core = KeveraCore::open(dir.path().to_str().unwrap().into(), false).unwrap();
        assert_eq!(core.list_suppliers().unwrap().len(), 1);
        assert!(
            core.list_models(None)
                .unwrap()
                .iter()
                .find(|m| m.id == second.id)
                .unwrap()
                .config
                .favorite
        );
        assert_eq!(
            core.list_provider_profiles().unwrap()[0].provider_id,
            Some(p.id)
        );
    }
    #[test]
    fn discovery_batch_is_atomic_idempotent_and_preserves_customizations() {
        let dir = tempfile::tempdir().unwrap();
        let core = KeveraCore::open(dir.path().to_str().unwrap().into(), false).unwrap();
        let p = core.save_supplier(None, provider(), None, vec![]).unwrap();
        let first = config();
        let mut invalid = config();
        invalid.model = "second".into();
        invalid.protocol = "claude_messages".into();
        assert!(
            core.add_discovered_models(p.id.clone(), vec![first.clone(), invalid], vec![])
                .is_err()
        );
        assert!(core.list_models(None).unwrap().is_empty());
        let added = core
            .add_discovered_models(p.id.clone(), vec![first.clone(), first.clone()], vec![])
            .unwrap();
        assert_eq!(added.len(), 1);
        core.set_model_favorite(added[0].id.clone(), true).unwrap();
        assert!(
            core.add_discovered_models(p.id.clone(), vec![first], vec![])
                .unwrap()
                .is_empty()
        );
        assert!(core.list_models(None).unwrap()[0].config.favorite);
        let second = core.save_supplier(None, provider(), None, vec![]).unwrap();
        assert!(
            core.reorder_suppliers(vec![p.id.clone(), p.id.clone()])
                .is_err()
        );
        core.reorder_suppliers(vec![second.id.clone(), p.id.clone()])
            .unwrap();
        drop(core);
        let core = KeveraCore::open(dir.path().to_str().unwrap().into(), false).unwrap();
        assert_eq!(core.list_suppliers().unwrap()[0].id, second.id);
        assert_eq!(core.list_models(None).unwrap().len(), 1);
    }

    #[test]
    fn single_system_message_flag_survives_restart_and_defaults_off() {
        let dir = tempfile::tempdir().unwrap();
        let core = KeveraCore::open(dir.path().to_str().unwrap().into(), false).unwrap();
        let p = core.save_supplier(None, provider(), None, vec![]).unwrap();
        let off = core
            .save_model(p.id.clone(), None, config(), None, vec![])
            .unwrap();
        assert!(!off.config.single_system_message);
        let mut on = config();
        on.display_name = "Qwen local".into();
        on.single_system_message = true;
        let on = core
            .save_model(p.id.clone(), None, on, None, vec![])
            .unwrap();
        assert!(on.config.single_system_message);
        drop(core);
        let core = KeveraCore::open(dir.path().to_str().unwrap().into(), false).unwrap();
        let models = core.list_models(None).unwrap();
        assert!(
            !models
                .iter()
                .find(|m| m.id == off.id)
                .unwrap()
                .config
                .single_system_message
        );
        assert!(
            models
                .iter()
                .find(|m| m.id == on.id)
                .unwrap()
                .config
                .single_system_message
        );
    }

    #[tokio::test]
    async fn single_system_flag_reaches_the_wire_body_through_catalog_build() {
        use futures_util::StreamExt;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        async fn captured_body(flag: bool) -> serde_json::Value {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = listener.local_addr().unwrap();
            let server = tokio::spawn(async move {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut bytes = Vec::new();
                let mut buffer = [0_u8; 2048];
                let body = loop {
                    let read = socket.read(&mut buffer).await.unwrap();
                    bytes.extend_from_slice(&buffer[..read]);
                    let Some(end) = bytes.windows(4).position(|w| w == b"\r\n\r\n") else {
                        continue;
                    };
                    let raw = String::from_utf8_lossy(&bytes[..end]).to_ascii_lowercase();
                    let length = raw
                        .split("\r\n")
                        .find_map(|line| line.strip_prefix("content-length:"))
                        .and_then(|value| value.trim().parse::<usize>().ok())
                        .unwrap();
                    if bytes.len() >= end + 4 + length {
                        break String::from_utf8_lossy(&bytes[end + 4..end + 4 + length])
                            .into_owned();
                    }
                };
                let events = b"data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n";
                let headers = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    events.len()
                );
                socket.write_all(headers.as_bytes()).await.unwrap();
                socket.write_all(events).await.unwrap();
                socket.shutdown().await.unwrap();
                body
            });
            let dir = tempfile::tempdir().unwrap();
            let core = KeveraCore::open(dir.path().to_str().unwrap().into(), false).unwrap();
            let mut p = provider();
            p.base_url = format!("http://{address}");
            p.allow_insecure_http = true;
            let p = core.save_supplier(None, p, None, vec![]).unwrap();
            let mut input = config();
            input.single_system_message = flag;
            let m = core
                .save_model(p.id.clone(), None, input, None, vec![])
                .unwrap();
            let options = options(&p.config, &m.config, &[]).unwrap();
            let provider = crate::provider::catalog::build(
                &p.config,
                &m.config,
                "key",
                options,
                core.inner.http.clone(),
            )
            .unwrap();
            let request = crate::provider::CanonicalGenerationRequest {
                sampling: None,
                messages: vec![
                    crate::provider::CanonicalMessage {
                        name: None,
                        source_message_id: None,
                        role: crate::provider::CanonicalMessageRole::System,
                        parts: vec![crate::provider::CanonicalMessagePart::Text("leader".into())],
                    },
                    crate::provider::CanonicalMessage {
                        name: None,
                        source_message_id: None,
                        role: crate::provider::CanonicalMessageRole::User,
                        parts: vec![crate::provider::CanonicalMessagePart::Text("hi".into())],
                    },
                    crate::provider::CanonicalMessage {
                        name: None,
                        source_message_id: None,
                        role: crate::provider::CanonicalMessageRole::System,
                        parts: vec![crate::provider::CanonicalMessagePart::Text("mid".into())],
                    },
                ],
                continuations: vec![],
                tool_definitions: vec![],
                response_message_id: uuid::Uuid::new_v4().to_string(),
                asset_resolver: None,
                cancellation: None,
            };
            let mut stream = provider.generate(request).await.unwrap();
            while stream.next().await.is_some() {}
            serde_json::from_str(&server.await.unwrap()).unwrap()
        }

        let on = captured_body(true).await;
        assert_eq!(
            on["messages"],
            serde_json::json!([
                {"role": "system", "content": "leader\n\nmid"},
                {"role": "user", "content": "hi"},
            ])
        );
        let off = captured_body(false).await;
        assert_eq!(
            off["messages"],
            serde_json::json!([
                {"role": "system", "content": "leader"},
                {"role": "user", "content": "hi"},
                {"role": "system", "content": "mid"},
            ])
        );
    }

    #[tokio::test]
    async fn cancelling_a_model_test_releases_its_request_slot() {
        let dir = tempfile::tempdir().unwrap();
        let core = KeveraCore::open(dir.path().to_str().unwrap().into(), false).unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut p = provider();
        p.base_url = format!("http://{}", listener.local_addr().unwrap());
        p.allow_insecure_http = true;
        let cancel = async {
            tokio::time::timeout(std::time::Duration::from_secs(2), async {
                loop {
                    if core
                        .inner
                        .provider_tests
                        .lock()
                        .unwrap()
                        .contains_key("test")
                    {
                        break;
                    }
                    tokio::task::yield_now().await;
                }
            })
            .await
            .unwrap();
            core.cancel_model_test("test".into()).unwrap();
        };
        let (result, ()) = tokio::join!(
            core.test_model(Some("test".into()), p, config(), "key".into(), vec![]),
            cancel
        );
        assert!(!result.unwrap().ok);
        assert!(core.inner.provider_tests.lock().unwrap().is_empty());
    }
    #[test]
    fn moments_credentials_are_bound_to_their_target_and_refreshed_together() {
        use crate::moments::{engine::resolve_provider, storage::load_settings};
        let dir = tempfile::tempdir().unwrap();
        let core = KeveraCore::open(dir.path().to_str().unwrap().into(), false).unwrap();
        let supplier = core.save_supplier(None, provider(), None, vec![]).unwrap();
        let model = core
            .save_model(supplier.id.clone(), None, config(), None, vec![])
            .unwrap();
        core.update_moment_settings(
            serde_json::json!({"model_preset": {
                "profile_id": model.id, "kind": supplier.config.kind,
                "base_url": supplier.config.base_url, "model": model.config.model,
                "api_key": "old-placeholder-key", "allow_insecure_http": false,
            }})
            .to_string(),
        )
        .unwrap();
        let preset = load_settings(&core.inner.storage.lock().unwrap())
            .unwrap()
            .model_preset;
        assert!(resolve_provider(&core.inner, preset.as_ref()).is_ok());
        let mut changed = provider();
        changed.base_url = "https://new.example.com/v1".into();
        core.save_supplier(Some(supplier.id), changed.clone(), None, vec![])
            .unwrap();
        assert!(resolve_provider(&core.inner, preset.as_ref()).is_err());
        // Even a delayed secure-store read cannot bind the old secret to the new endpoint.
        assert!(
            core.set_moments_model_credentials(
                model.id.clone(),
                supplier.config.kind,
                supplier.config.base_url,
                "old-placeholder-key".into(),
                vec![],
            )
            .is_err()
        );
        core.set_moments_model_credentials(
            model.id.clone(),
            changed.kind,
            changed.base_url,
            "new-placeholder-key".into(),
            vec![RequestHeader {
                name: "X-Custom-Auth".into(),
                value: "new-placeholder-header".into(),
            }],
        )
        .unwrap();
        assert!(resolve_provider(&core.inner, preset.as_ref()).is_ok());
        let lock = core.inner.moments_model_credentials.lock().unwrap();
        let credentials = lock.as_ref().unwrap();
        assert_eq!(credentials.api_key, "new-placeholder-key");
        assert_eq!(credentials.headers[0].value, "new-placeholder-header");
    }
}
