use agent_core::ports::{CompletionRequest, LlmClient};
use anyhow::Context;
use async_trait::async_trait;
use serde_json::{json, Value};
use std::time::Duration;
use tokio::sync::mpsc::UnboundedSender;

pub const DEFAULT_URL: &str = "http://localhost:11434";

/// Ollama's own default is small enough to silently cut a session short.
const CONTEXT_TOKENS: u32 = 16_384;

const OUT_OF_ROOM: &str = "the model ran out of room before it finished. Try a shorter text, or another model";

/// Ollama reports a reply that hit the token limit as a success.
fn cut_short(reply: &Value) -> bool {
    reply["done_reason"] == "length"
}

fn body(req: CompletionRequest, stream: bool) -> Value {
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
        // Reasoning before a structured reply took qwen3:4b ten minutes on a CPU.
        // Not in chat: there the same model then reasons aloud in its answer.
        body["think"] = json!(false);
    }
    body
}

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
        let resp = self
            .http
            .post(format!("{}/api/chat", self.base_url))
            .json(&body(req, stream))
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
        anyhow::ensure!(!cut_short(&resp), "{OUT_OF_ROOM}");
        Ok(resp["message"]["content"].as_str().unwrap_or_default().to_string())
    }

    async fn stream(&self, req: CompletionRequest, out: UnboundedSender<String>) -> anyhow::Result<String> {
        let mut resp = self.post_chat(req, true).await?;
        let mut pending: Vec<u8> = vec![];
        let mut full = String::new();
        let mut out_of_room = false;
        while let Some(chunk) = resp.chunk().await.context("the connection to Ollama was lost")? {
            pending.extend_from_slice(&chunk);
            // Replies are one JSON object per line; a chunk can end mid-line.
            while let Some(end) = pending.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = pending.drain(..=end).collect();
                let Ok(value) = serde_json::from_slice::<Value>(&line) else { continue };
                if let Some(error) = value["error"].as_str() {
                    anyhow::bail!("Ollama stopped: {error}");
                }
                out_of_room |= cut_short(&value);
                if let Some(piece) = value["message"]["content"].as_str().filter(|p| !p.is_empty()) {
                    full.push_str(piece);
                    let _ = out.send(piece.to_string());
                }
            }
        }
        // A partial answer is still worth showing; no answer needs a reason.
        anyhow::ensure!(!(out_of_room && full.trim().is_empty()), "{OUT_OF_ROOM}");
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

    /// Answers one request with `body` and returns the address to ask.
    async fn stand_in(body: &'static str) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap().to_string();
        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = vec![];
            // The request is a JSON object, so it ends with a brace.
            while !request.ends_with(b"}") {
                let mut part = [0; 4096];
                let n = socket.read(&mut part).await.unwrap();
                request.extend_from_slice(&part[..n]);
            }
            let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            socket.write_all(format!("{head}{body}").as_bytes()).await.unwrap();
        });
        address
    }

    fn request() -> CompletionRequest {
        CompletionRequest { model: "m".into(), messages: vec![], temperature: 0.0, schema: None }
    }

    #[test]
    fn reasoning_is_off_for_documents_only() {
        let document = CompletionRequest { schema: Some(json!({"type": "object"})), ..request() };
        assert_eq!(body(document, false)["think"], false);
        assert!(body(request(), true).get("think").is_none());
    }

    #[tokio::test]
    async fn a_document_that_was_cut_short_is_an_error() {
        let url = stand_in(r#"{"message":{"content":"{\"summary\":"},"done_reason":"length"}"#).await;
        let error = OllamaClient::new(url).complete(request()).await.unwrap_err();
        assert!(error.to_string().contains("ran out of room"), "{error}");

        let url = stand_in(r#"{"message":{"content":"{}"},"done_reason":"stop"}"#).await;
        assert_eq!(OllamaClient::new(url).complete(request()).await.unwrap(), "{}");
    }

    #[tokio::test]
    async fn a_chat_keeps_a_partial_answer_but_explains_an_empty_one() {
        let ask = |body| async move {
            let (out, _pieces) = tokio::sync::mpsc::unbounded_channel();
            OllamaClient::new(stand_in(body).await).stream(request(), out).await
        };
        let partial = "{\"message\":{\"content\":\"Half\"}}\n{\"message\":{\"content\":\"\"},\"done_reason\":\"length\"}\n";
        assert_eq!(ask(partial).await.unwrap(), "Half");
        let thinking = "{\"message\":{\"content\":\"\",\"thinking\":\"hm\"}}\n{\"message\":{\"content\":\"\"},\"done_reason\":\"length\"}\n";
        assert!(ask(thinking).await.unwrap_err().to_string().contains("ran out of room"));
    }
}
