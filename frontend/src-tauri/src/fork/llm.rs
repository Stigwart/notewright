//! FORK: F10 - one way for fork features to call the summary model chosen in
//! Settings: the same provider, key, endpoint and limits the summary uses
//! (resolved by `SummaryService::resolve_provider`), and one prompt, one
//! answer. Nothing here logs prompt or answer text, and `ResolvedModel`'s
//! `Debug` never shows the API key.

use std::fmt;
use std::path::PathBuf;

use sqlx::SqlitePool;
use tauri::{AppHandle, Manager, Runtime};
use tokio_util::sync::CancellationToken;

use crate::database::repositories::setting::SettingsRepository;
use crate::summary::llm_client;
use crate::summary::processor;
use crate::summary::service::{ResolvedProvider, SummaryService};

/// No summary model is chosen in Settings (the summary's own wording).
pub const NO_MODEL: &str = "Please select a model in Settings first.";
/// The call was cancelled.
pub const NO_ANSWER: &str = "The model did not answer.";

/// The summary model chosen in Settings, ready to call.
pub struct ResolvedModel {
    provider_name: String,
    model_name: String,
    resolved: ResolvedProvider,
    app_data_dir: Option<PathBuf>,
}

impl ResolvedModel {
    /// `provider:model`, the same text as `fork_meeting_meta.summary_model`.
    pub fn label(&self) -> String {
        format!("{}:{}", self.provider_name, self.model_name)
    }

    /// How many tokens one call can take, as the summary uses it.
    pub fn token_threshold(&self) -> usize {
        self.resolved.token_threshold
    }

    pub fn provider_name(&self) -> &str {
        &self.provider_name
    }

    pub fn model_name(&self) -> &str {
        &self.model_name
    }
}

impl fmt::Debug for ResolvedModel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ResolvedModel")
            .field("provider", &self.provider_name)
            .field("model", &self.model_name)
            .field("has_api_key", &!self.resolved.api_key.is_empty())
            .field("ollama_endpoint", &self.resolved.ollama_endpoint)
            .field(
                "custom_openai_endpoint",
                &self.resolved.custom_openai_endpoint,
            )
            .field("token_threshold", &self.resolved.token_threshold)
            .field("app_data_dir", &self.app_data_dir)
            .finish()
    }
}

/// The summary model chosen in Settings (the one `fork::autosummary` uses).
/// Errors are the texts the summary itself would show.
pub async fn resolve<R: Runtime>(
    app: &AppHandle<R>,
    pool: &SqlitePool,
) -> Result<ResolvedModel, String> {
    resolve_with(pool, app.path().app_data_dir().ok()).await
}

async fn resolve_with(
    pool: &SqlitePool,
    app_data_dir: Option<PathBuf>,
) -> Result<ResolvedModel, String> {
    let config = match SettingsRepository::get_model_config(pool).await {
        Ok(Some(config)) if !config.provider.is_empty() && !config.model.is_empty() => config,
        Ok(_) => return Err(NO_MODEL.to_string()),
        Err(e) => {
            log::error!("Could not read the summary model settings: {}", e);
            return Err(NO_MODEL.to_string());
        }
    };
    let resolved = SummaryService::resolve_provider(pool, &config.provider, &config.model).await?;
    Ok(ResolvedModel {
        provider_name: config.provider,
        model_name: config.model,
        resolved,
        app_data_dir,
    })
}

/// One prompt, one answer (trimmed). Errors are plain English: a cancelled
/// call gives [`NO_ANSWER`]; any other failure says so with the cause.
pub async fn complete(
    model: &ResolvedModel,
    system: &str,
    user: &str,
    cancel: &CancellationToken,
) -> Result<String, String> {
    let client = reqwest::Client::new();
    let r = &model.resolved;
    let result = llm_client::generate_summary(
        &client,
        &r.provider,
        &model.model_name,
        &r.api_key,
        system,
        user,
        r.ollama_endpoint.as_deref(),
        r.custom_openai_endpoint.as_deref(),
        r.custom_openai_max_tokens,
        r.custom_openai_temperature,
        r.custom_openai_top_p,
        model.app_data_dir.as_ref(),
        Some(cancel),
    )
    .await;
    match result {
        Ok(completion) => Ok(completion.content),
        Err(_) if cancel.is_cancelled() => Err(NO_ANSWER.to_string()),
        Err(e) => {
            // The cause can quote the provider's reply: log its size only.
            log::warn!(
                "Model call failed; model={}, error_bytes={}",
                model.label(),
                e.len()
            );
            Err(format!("The model did not answer: {}", e))
        }
    }
}

/// A token count estimate, the same one the summary uses to split a
/// transcript.
pub fn estimate_tokens(text: &str) -> usize {
    processor::rough_token_count(text)
}

/// The JSON object in a model's answer: the first outermost `{...}` that
/// parses, ignoring Markdown code fences and any prose around it. Braces
/// inside JSON strings are handled. `None` if there is no such object.
pub fn extract_json(text: &str) -> Option<&str> {
    let bytes = text.as_bytes();
    let mut from = 0;
    while let Some(offset) = text[from..].find('{') {
        let start = from + offset;
        if let Some(end) = matching_brace(bytes, start) {
            let candidate = &text[start..=end];
            if matches!(
                serde_json::from_str::<serde_json::Value>(candidate),
                Ok(serde_json::Value::Object(_))
            ) {
                return Some(candidate);
            }
        }
        from = start + 1;
    }
    None
}

/// Index of the `}` closing the `{` at `start`, skipping JSON strings.
fn matching_brace(bytes: &[u8], start: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    for (i, &b) in bytes.iter().enumerate().skip(start) {
        if in_string {
            match (escaped, b) {
                (true, _) => escaped = false,
                (false, b'\\') => escaped = true,
                (false, b'"') => in_string = false,
                _ => {}
            }
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fork::export::store::test_support::pool;
    use crate::summary::llm_client::LLMProvider;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[test]
    fn json_is_found_inside_a_code_fence() {
        let answer = "```json\n{\"actions\": [], \"decisions\": []}\n```";
        assert_eq!(
            extract_json(answer),
            Some("{\"actions\": [], \"decisions\": []}")
        );
    }

    #[test]
    fn json_is_found_with_prose_around_it() {
        let answer =
            "Sure! Here is what I found {as asked}:\n{\"actions\": [{\"task\": \"x\"}]}\nHope that helps.";
        assert_eq!(
            extract_json(answer),
            Some("{\"actions\": [{\"task\": \"x\"}]}")
        );
    }

    #[test]
    fn nested_braces_and_braces_in_strings_stay_in_one_object() {
        let answer = r#"{"a": {"b": {"c": 1}}, "text": "a } and a { and \"quoted }\""} trailing }"#;
        assert_eq!(
            extract_json(answer),
            Some(r#"{"a": {"b": {"c": 1}}, "text": "a } and a { and \"quoted }\""}"#)
        );
    }

    #[test]
    fn no_json_object_gives_none() {
        for answer in [
            "",
            "I could not find any actions.",
            "[1, 2, 3]",
            "{not json}",
            "{\"open\": [",
        ] {
            assert_eq!(extract_json(answer), None, "{}", answer);
        }
    }

    fn model(
        provider: LLMProvider,
        provider_name: &str,
        endpoint: Option<String>,
    ) -> ResolvedModel {
        ResolvedModel {
            provider_name: provider_name.into(),
            model_name: "llama3.1".into(),
            resolved: ResolvedProvider {
                provider,
                api_key: "sk-test-secret".into(),
                ollama_endpoint: endpoint,
                custom_openai_endpoint: None,
                custom_openai_max_tokens: None,
                custom_openai_temperature: None,
                custom_openai_top_p: None,
                token_threshold: 4000,
            },
            app_data_dir: None,
        }
    }

    #[test]
    fn label_is_provider_and_model_and_debug_hides_the_key() {
        let m = model(LLMProvider::Ollama, "ollama", None);
        assert_eq!(m.label(), "ollama:llama3.1");
        assert_eq!(m.token_threshold(), 4000);
        let debug = format!("{:?}", m);
        assert!(!debug.contains("sk-test-secret"), "{}", debug);
        assert!(debug.contains("has_api_key: true"), "{}", debug);
    }

    #[test]
    fn the_estimate_is_the_summary_s_own() {
        let text = "Ten words of meeting text to count for the model here.";
        assert_eq!(estimate_tokens(text), processor::rough_token_count(text));
        assert!(estimate_tokens(text) > 0);
    }

    async fn closed_port() -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        drop(listener);
        format!("http://{}", address)
    }

    #[tokio::test]
    async fn without_a_chosen_model_resolution_says_so() {
        let pool = pool().await;
        assert_eq!(resolve_with(&pool, None).await.unwrap_err(), NO_MODEL);
        SettingsRepository::save_model_config(&pool, "", "", "large-v3", None)
            .await
            .unwrap();
        assert_eq!(resolve_with(&pool, None).await.unwrap_err(), NO_MODEL);
    }

    #[tokio::test]
    async fn ollama_resolves_with_its_endpoint_and_no_key() {
        let pool = pool().await;
        let endpoint = closed_port().await;
        SettingsRepository::save_model_config(
            &pool,
            "ollama",
            "llama3.1",
            "large-v3",
            Some(&endpoint),
        )
        .await
        .unwrap();
        let m = resolve_with(&pool, Some(PathBuf::from("/tmp/app")))
            .await
            .unwrap();
        assert_eq!(m.label(), "ollama:llama3.1");
        assert_eq!(m.resolved.provider, LLMProvider::Ollama);
        assert_eq!(
            m.resolved.ollama_endpoint.as_deref(),
            Some(endpoint.as_str())
        );
        assert_eq!(m.resolved.api_key, "");
        // Ollama could not be asked for its context size: the summary's default.
        assert_eq!(m.token_threshold(), 4000);
        assert_eq!(m.app_data_dir, Some(PathBuf::from("/tmp/app")));
    }

    #[tokio::test]
    async fn a_cloud_provider_resolves_with_its_key_or_fails_without_one() {
        let pool = pool().await;
        SettingsRepository::save_model_config(&pool, "openai", "gpt-4o", "large-v3", None)
            .await
            .unwrap();
        assert_eq!(
            resolve_with(&pool, None).await.unwrap_err(),
            "API key not found for openai"
        );
        SettingsRepository::save_api_key(&pool, "openai", "sk-cloud-secret")
            .await
            .unwrap();
        let m = resolve_with(&pool, None).await.unwrap();
        assert_eq!(m.label(), "openai:gpt-4o");
        assert_eq!(m.resolved.provider, LLMProvider::OpenAI);
        assert_eq!(m.resolved.api_key, "sk-cloud-secret");
        assert_eq!(m.token_threshold(), 100_000);
        assert!(!format!("{:?}", m).contains("sk-cloud-secret"));
    }

    #[tokio::test]
    async fn an_unknown_provider_gives_the_summary_s_error() {
        let pool = pool().await;
        SettingsRepository::save_model_config(&pool, "carrier-pigeon", "coo", "large-v3", None)
            .await
            .unwrap();
        assert_eq!(
            resolve_with(&pool, None).await.unwrap_err(),
            "Unsupported LLM provider: carrier-pigeon"
        );
    }

    async fn read_request(stream: &mut tokio::net::TcpStream) -> Vec<u8> {
        let mut request = Vec::new();
        let mut buffer = [0_u8; 1024];
        loop {
            let n = stream.read(&mut buffer).await.unwrap();
            assert_ne!(n, 0, "connection closed before the request was complete");
            request.extend_from_slice(&buffer[..n]);
            let Some(end) = request
                .windows(4)
                .position(|w| w == b"\r\n\r\n")
                .map(|p| p + 4)
            else {
                continue;
            };
            let length = std::str::from_utf8(&request[..end])
                .unwrap()
                .lines()
                .find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.eq_ignore_ascii_case("content-length")
                        .then(|| value.trim().parse::<usize>().unwrap())
                })
                .unwrap_or(0);
            if request.len() >= end + length {
                return request[end..].to_vec();
            }
        }
    }

    /// Answers one request with `status` and `body`; returns the request's JSON.
    fn serve_once(
        listener: TcpListener,
        status: &'static str,
        body: &'static str,
    ) -> tokio::task::JoinHandle<serde_json::Value> {
        tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let request = read_request(&mut stream).await;
            let head = format!(
                "HTTP/1.1 {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                status,
                body.len()
            );
            stream.write_all(head.as_bytes()).await.unwrap();
            stream.write_all(body.as_bytes()).await.unwrap();
            stream.flush().await.unwrap();
            serde_json::from_slice(&request).unwrap()
        })
    }

    #[tokio::test]
    async fn complete_sends_both_prompts_and_returns_the_answer() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        let server = serve_once(
            listener,
            "200 OK",
            r#"{"choices":[{"message":{"content":"  {\"actions\": []}  "}}]}"#,
        );
        let m = model(LLMProvider::Ollama, "ollama", Some(endpoint));
        let answer = complete(
            &m,
            "You extract.",
            "The meeting.",
            &CancellationToken::new(),
        )
        .await
        .unwrap();
        assert_eq!(answer, "{\"actions\": []}");
        let request = server.await.unwrap();
        assert_eq!(request["model"], "llama3.1");
        assert_eq!(request["messages"][0]["role"], "system");
        assert_eq!(request["messages"][0]["content"], "You extract.");
        assert_eq!(request["messages"][1]["role"], "user");
        assert_eq!(request["messages"][1]["content"], "The meeting.");
    }

    #[tokio::test]
    async fn a_failed_call_is_a_plain_error() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        let server = serve_once(listener, "500 Internal Server Error", r#"{"error":"boom"}"#);
        let m = model(LLMProvider::Ollama, "ollama", Some(endpoint));
        let error = complete(&m, "s", "u", &CancellationToken::new())
            .await
            .unwrap_err();
        server.await.unwrap();
        assert!(error.starts_with("The model did not answer: "), "{}", error);
    }

    #[tokio::test]
    async fn a_cancelled_call_did_not_answer() {
        let cancel = CancellationToken::new();
        cancel.cancel();
        let m = model(LLMProvider::Ollama, "ollama", Some(closed_port().await));
        assert_eq!(
            complete(&m, "s", "u", &cancel).await.unwrap_err(),
            NO_ANSWER
        );
    }
}
