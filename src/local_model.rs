//! Optional adapter for local models exposing an OpenAI-compatible endpoint.

use std::error::Error;
use std::fmt;

/// The minimum interface required by the experiment runner.
pub trait ModelClient {
    fn generate(&self, prompt: &str, max_output_tokens: usize) -> Result<String, ModelError>;
}

/// A model request or response failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelError(pub String);

impl fmt::Display for ModelError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl Error for ModelError {}

/// Client configuration for a local OpenAI-compatible chat-completions API.
#[derive(Clone, Debug)]
pub struct OpenAiCompatibleClient {
    pub base_url: String,
    pub model: String,
    pub api_key: Option<String>,
}

impl OpenAiCompatibleClient {
    pub fn new(base_url: impl Into<String>, model: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into(),
            model: model.into(),
            api_key: None,
        }
    }

    pub fn with_api_key(mut self, api_key: impl Into<String>) -> Self {
        self.api_key = Some(api_key.into());
        self
    }
}

#[cfg(feature = "local-http")]
impl ModelClient for OpenAiCompatibleClient {
    fn generate(&self, prompt: &str, max_output_tokens: usize) -> Result<String, ModelError> {
        let base = self.base_url.trim_end_matches('/');
        let endpoint = if base.ends_with("/chat/completions") {
            base.to_owned()
        } else if base.ends_with("/v1") {
            format!("{base}/chat/completions")
        } else {
            format!("{base}/v1/chat/completions")
        };

        let mut request = ureq::post(&endpoint).set("Content-Type", "application/json");
        if let Some(api_key) = &self.api_key {
            request = request.set("Authorization", &format!("Bearer {api_key}"));
        }
        let response = request
            .send_json(serde_json::json!({
                "model": self.model,
                "messages": [{ "role": "user", "content": prompt }],
                "max_tokens": max_output_tokens,
                "temperature": 0
            }))
            .map_err(|error| ModelError(error.to_string()))?;
        let body: serde_json::Value = response
            .into_json()
            .map_err(|error| ModelError(error.to_string()))?;
        body.get("choices")
            .and_then(serde_json::Value::as_array)
            .and_then(|choices| choices.first())
            .and_then(|choice| choice.pointer("/message/content"))
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| ModelError("response did not contain choices[0].message.content".into()))
    }
}

#[cfg(not(feature = "local-http"))]
impl ModelClient for OpenAiCompatibleClient {
    fn generate(&self, _prompt: &str, _max_output_tokens: usize) -> Result<String, ModelError> {
        Err(ModelError(
            "enable the `local-http` feature to call a local OpenAI-compatible endpoint".into(),
        ))
    }
}
