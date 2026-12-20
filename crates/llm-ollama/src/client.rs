use agent_core::ports::{CompletionRequest, LlmClient};
use anyhow::Context;
use async_trait::async_trait;
use serde_json::{json, Value};
use std::time::Duration;
use tokio::sync::mpsc::UnboundedSender;

pub const DEFAULT_URL: &str = "http://localhost:11434";

/// Ollama's own default is small enough to silently cut a session short.
const CONTEXT_TOKENS: u32 = 16_384;

pub struct OllamaClient {
    base_url: String,
    http: reqwest::Client,
}

impl OllamaClient {
    pub fn new(base_url: impl Into<String>) -> Self {
        // Guides for OpenAI-style clients give the address with /v1 at the end.
        let url: String = base_url.into();
        let url = url.trim().trim_end_matches('/').trim_end_matches("/v1").trim_end_matches('/');
        let base_url = if url.contains("://") { url.to_string() } else { format!("http://{url}") };
        // No total timeout: a local model can take minutes to answer.
        let http = reqwest::Client::builder().connect_timeout(Duration::from_secs(5)).build().unwrap_or_default();
        Self { base_url, http }
    }

    async fn post_chat(&self, req: CompletionRequest, stream: bool) -> anyhow::Result<reqwest::Response> {
        let messages: Vec<Value> =
            req.messages.iter().map(|m| json!({"role": m.role.as_str(), "content": m.content})).collect();
        let mut body = json!({
            "model": req.model,
            "messages": messages,
            "stream": stream,
            "options": {"temperature": req.temperature, "num_ctx": CONTEXT_TOKENS},
        });
        if let Some(schema) = req.schema {
            body["format"] = schema;
        }
        let resp = self
            .http
            .post(format!("{}/api/chat", self.base_url))
            .json(&body)
            .send()
            .await
            .with_context(|| self.unreachable())?;
        if resp.status().is_success() {
            return Ok(resp);
        }
        let status = resp.status();
        let detail = resp.json::<Value>().await.ok();
        let detail = detail.as_ref().and_then(|v| v["error"].as_str()).unwrap_or("no details given");
        anyhow::bail!("Ollama answered {status}: {detail}")
    }

    fn unreachable(&self) -> String {
        format!("can't reach Ollama at {}. Is it running?", self.base_url)
    }
}

#[async_trait]
impl LlmClient for OllamaClient {
    async fn complete(&self, req: CompletionRequest) -> anyhow::Result<String> {
        let resp: Value = self.post_chat(req, false).await?.json().await?;
        Ok(resp["message"]["content"].as_str().unwrap_or_default().to_string())
    }

    async fn stream(&self, req: CompletionRequest, out: UnboundedSender<String>) -> anyhow::Result<String> {
        let mut resp = self.post_chat(req, true).await?;
        let mut pending: Vec<u8> = vec![];
        let mut full = String::new();
        while let Some(chunk) = resp.chunk().await.context("the connection to Ollama was lost")? {
            pending.extend_from_slice(&chunk);
            // Replies are one JSON object per line; a chunk can end mid-line.
            while let Some(end) = pending.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = pending.drain(..=end).collect();
                let Ok(value) = serde_json::from_slice::<Value>(&line) else { continue };
                if let Some(error) = value["error"].as_str() {
                    anyhow::bail!("Ollama stopped: {error}");
                }
                if let Some(piece) = value["message"]["content"].as_str().filter(|p| !p.is_empty()) {
                    full.push_str(piece);
                    let _ = out.send(piece.to_string());
                }
            }
        }
        anyhow::ensure!(!full.trim().is_empty(), "the model returned an empty answer");
        Ok(full)
    }

    async fn list_models(&self) -> anyhow::Result<Vec<String>> {
        let resp: Value = self
            .http
            .get(format!("{}/api/tags", self.base_url))
            .timeout(Duration::from_secs(8))
            .send()
            .await
            .with_context(|| self.unreachable())?
            .error_for_status()?
            .json()
            .await?;
        Ok(resp["models"]
            .as_array()
            .map(|list| list.iter().filter_map(|m| m["name"].as_str().map(String::from)).collect())
            .unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_the_usual_ways_to_write_the_address() {
        for url in ["localhost:11434", "http://localhost:11434/", " http://localhost:11434/v1 "] {
            assert_eq!(OllamaClient::new(url).base_url, "http://localhost:11434");
        }
    }
}
