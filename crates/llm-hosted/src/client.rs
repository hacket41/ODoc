//! `LlmClient` over hosted services: OpenAI-style APIs and Anthropic's.

use crate::provider::{can_chat, Protocol, Provider};
use agent_core::ports::{CompletionRequest, LlmClient, Role};
use anyhow::Context;
use async_trait::async_trait;
use reqwest::{RequestBuilder, Response, StatusCode};
use serde_json::{json, Value};
use std::time::Duration;
use tokio::sync::mpsc::UnboundedSender;

const ANTHROPIC_VERSION: &str = "2026-10-21";
/// Anthropic wants a limit. It covers hidden thinking as well as the answer.
const MAX_TOKENS: u32 = 16_000;

const OUT_OF_ROOM: &str = "the model ran out of room before it finished. Try a shorter text, or another model";
const DECLINED: &str = "the model declined to answer this";

pub struct HostedClient {
    provider: &'static Provider,
    base_url: String,
    key: String,
    http: reqwest::Client,
}

/// Why a reply ended, as far as it matters here.
#[derive(Clone, Copy, PartialEq, Eq)]
enum End {
    Normal,
    OutOfRoom,
    Declined,
}

impl HostedClient {
    /// `url` is only used by the provider that has no address of its own.
    pub fn new(provider: &'static Provider, url: &str, key: &str) -> anyhow::Result<Self> {
        let base = if provider.url.is_empty() { url.trim() } else { provider.url };
        anyhow::ensure!(!base.is_empty(), "add the address of the server in Settings");
        let base = if base.contains("://") { base.to_string() } else { format!("https://{base}") };
        let key = key.trim();
        // Only a server the user runs may do without a key.
        anyhow::ensure!(!key.is_empty() || provider.url.is_empty(), "add an API key for {} in Settings", provider.name);
        anyhow::ensure!(key.is_empty() || !leaves_unprotected(&base), "this address would send your API key unprotected. Use https");
        Self::at(provider, &base, key)
    }

    fn at(provider: &'static Provider, base: &str, key: &str) -> anyhow::Result<Self> {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            // Reasoning models can be silent for a while, but not forever.
            .read_timeout(Duration::from_secs(300))
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        Ok(Self { provider, base_url: base.trim_end_matches('/').to_string(), key: key.to_string(), http })
    }

    fn signed(&self, request: RequestBuilder) -> RequestBuilder {
        let request = if self.key.is_empty() { request } else { request.bearer_auth(&self.key) };
        match self.provider.protocol {
            Protocol::Anthropic => request.header("anthropic-version", ANTHROPIC_VERSION),
            Protocol::OpenAi => request,
        }
    }

    async fn send(&self, request: RequestBuilder) -> anyhow::Result<Response> {
        self.signed(request).send().await.with_context(|| format!("can't reach {}. Are you online?", self.provider.name))
    }

    /// `temperature` is left out: many hosted models refuse it.
    fn body(&self, req: &CompletionRequest, stream: bool, enforce_schema: bool) -> Value {
        let mut messages: Vec<Value> = vec![];
        let mut system = String::new();
        for m in &req.messages {
            if self.provider.protocol == Protocol::Anthropic && m.role == Role::System {
                system.push_str(&m.content);
            } else {
                messages.push(json!({"role": m.role.as_str(), "content": m.content}));
            }
        }
        let mut body = json!({"model": req.model, "messages": messages, "stream": stream});
        if self.provider.protocol == Protocol::Anthropic {
            body["max_tokens"] = json!(MAX_TOKENS);
        }
        if let Some(schema) = &req.schema {
            match (enforce_schema, self.provider.protocol) {
                (true, Protocol::Anthropic) => {
                    body["output_config"] = json!({"format": {"type": "json_schema", "schema": schema}});
                }
                (true, Protocol::OpenAi) => {
                    body["response_format"] = json!({
                        "type": "json_schema",
                        "json_schema": {"name": "session", "strict": true, "schema": schema},
                    });
                }
                (false, protocol) => {
                    let ask = format!("Reply with one JSON object that follows this JSON schema, and nothing else:\n{schema}");
                    match protocol {
                        Protocol::Anthropic => system.push_str(&format!("\n\n{ask}")),
                        Protocol::OpenAi => body["messages"].as_array_mut().into_iter().for_each(|m| {
                            m.insert(0, json!({"role": "system", "content": ask}));
                        }),
                    }
                }
            }
        }
        if !system.is_empty() {
            body["system"] = json!(system);
        }
        body
    }

    async fn post(&self, req: &CompletionRequest, stream: bool) -> anyhow::Result<Response> {
        let path = match self.provider.protocol {
            Protocol::OpenAi => "chat/completions",
            Protocol::Anthropic => "messages",
        };
        let url = format!("{}/{path}", self.base_url);
        let resp = self.send(self.http.post(&url).json(&self.body(req, stream, true))).await?;
        // Not every model can be held to a schema. Those are asked nicely.
        let refused = matches!(resp.status().as_u16(), 400 | 404 | 422);
        if refused && req.schema.is_some() {
            let resp = self.send(self.http.post(&url).json(&self.body(req, stream, false))).await?;
            return self.checked(resp).await;
        }
        self.checked(resp).await
    }

    async fn checked(&self, resp: Response) -> anyhow::Result<Response> {
        let status = resp.status();
        if status.is_success() {
            return Ok(resp);
        }
        let name = self.provider.name;
        let detail = resp.json::<Value>().await.unwrap_or_default();
        // Gemini wraps its errors in a list.
        let detail = detail.get(0).unwrap_or(&detail);
        let detail = error_text(detail).unwrap_or("no details given");
        match status {
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
                anyhow::bail!("{name} did not accept the API key. Check it in Settings ({detail})")
            }
            StatusCode::PAYMENT_REQUIRED => anyhow::bail!("{name} wants credit for this model ({detail})"),
            StatusCode::TOO_MANY_REQUESTS => {
                anyhow::bail!("the limit at {name} is reached. Wait a little, or choose another model ({detail})")
            }
            _ => anyhow::bail!("{name} answered {status}: {detail}"),
        }
    }

    /// Text and ending of a whole reply.
    fn read(&self, reply: &Value) -> (String, End) {
        match self.provider.protocol {
            Protocol::OpenAi => {
                let choice = &reply["choices"][0];
                (choice["message"]["content"].as_str().unwrap_or_default().into(), end(&choice["finish_reason"]))
            }
            Protocol::Anthropic => {
                let blocks = reply["content"].as_array().map(Vec::as_slice).unwrap_or_default();
                let text = blocks.iter().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()).collect();
                (text, end(&reply["stop_reason"]))
            }
        }
    }

    /// The same for one event of a stream.
    fn read_event(&self, event: &Value) -> (String, End) {
        match self.provider.protocol {
            Protocol::OpenAi => {
                let choice = &event["choices"][0];
                (choice["delta"]["content"].as_str().unwrap_or_default().into(), end(&choice["finish_reason"]))
            }
            Protocol::Anthropic => {
                let delta = &event["delta"];
                let text = if delta["type"] == "text_delta" { delta["text"].as_str() } else { None };
                (text.unwrap_or_default().into(), end(&delta["stop_reason"]))
            }
        }
    }
}

fn end(reason: &Value) -> End {
    match reason.as_str() {
        Some("length" | "max_tokens" | "model_context_window_exceeded") => End::OutOfRoom,
        Some("content_filter" | "refusal") => End::Declined,
        _ => End::Normal,
    }
}

fn error_text(value: &Value) -> Option<&str> {
    let error = value.get("error").filter(|e| !e.is_null())?;
    error["message"].as_str().or(error.as_str()).or(Some("no details given"))
}

/// Plain http is fine on this computer and nowhere else.
fn leaves_unprotected(url: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(url) else { return true };
    url.scheme() != "https" && !matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
}

#[async_trait]
impl LlmClient for HostedClient {
    async fn complete(&self, req: CompletionRequest) -> anyhow::Result<String> {
        let reply: Value = self.post(&req, false).await?.json().await.context("the reply could not be read")?;
        if let Some(error) = error_text(&reply) {
            anyhow::bail!("{} stopped: {error}", self.provider.name);
        }
        let (text, end) = self.read(&reply);
        anyhow::ensure!(end != End::OutOfRoom, "{OUT_OF_ROOM}");
        anyhow::ensure!(end != End::Declined, "{DECLINED}");
        Ok(text)
    }

    async fn stream(&self, req: CompletionRequest, out: UnboundedSender<String>) -> anyhow::Result<String> {
        let mut resp = self.post(&req, true).await?;
        let mut pending: Vec<u8> = vec![];
        let mut full = String::new();
        let mut last = End::Normal;
        while let Some(chunk) = resp.chunk().await.with_context(|| format!("the connection to {} was lost", self.provider.name))? {
            pending.extend_from_slice(&chunk);
            // Server-sent events: the JSON is on lines that start with "data:".
            while let Some(stop) = pending.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = pending.drain(..=stop).collect();
                let Some(data) = line.strip_prefix(b"data:") else { continue };
                let Ok(event) = serde_json::from_slice::<Value>(data) else { continue };
                if let Some(error) = error_text(&event) {
                    anyhow::bail!("{} stopped: {error}", self.provider.name);
                }
                let (piece, end) = self.read_event(&event);
                if end != End::Normal {
                    last = end;
                }
                if !piece.is_empty() {
                    full.push_str(&piece);
                    let _ = out.send(piece);
                }
            }
        }
        anyhow::ensure!(last != End::Declined, "{DECLINED}");
        // A partial answer is still worth showing; no answer needs a reason.
        if full.trim().is_empty() {
            anyhow::bail!(if last == End::OutOfRoom { OUT_OF_ROOM } else { "the model returned an empty answer" });
        }
        Ok(full)
    }

    async fn list_models(&self) -> anyhow::Result<Vec<String>> {
        let limit = if self.provider.protocol == Protocol::Anthropic { "?limit=1000" } else { "" };
        let request = self.http.get(format!("{}/models{limit}", self.base_url)).timeout(Duration::from_secs(20));
        let resp = self.send(request).await?;
        let list: Value = self.checked(resp).await?.json().await.context("the list of models could not be read")?;
        let mut models: Vec<String> = list["data"]
            .as_array()
            .map(|l| l.iter().filter_map(|m| m["id"].as_str()).collect::<Vec<_>>())
            .unwrap_or_default()
            .into_iter()
            .map(|id| id.trim_start_matches("models/").to_string())
            .filter(|id| can_chat(id))
            .collect();
        models.sort();
        Ok(models)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::find;
    use agent_core::ports::ChatMessage;
    use std::sync::{Arc, Mutex};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// Gives the replies in order and keeps the requests it got.
    async fn stand_in(replies: Vec<(u16, &'static str)>) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(vec![]));
        let log = seen.clone();
        tokio::spawn(async move {
            for (status, body) in replies {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut request = vec![];
                loop {
                    let mut part = [0; 4096];
                    let n = socket.read(&mut part).await.unwrap();
                    request.extend_from_slice(&part[..n]);
                    let text = String::from_utf8_lossy(&request).to_string();
                    let Some((head, sent)) = text.split_once("\r\n\r\n") else { continue };
                    let length = head.lines().find_map(|l| l.to_lowercase().strip_prefix("content-length: ").map(|n| n.parse::<usize>().unwrap()));
                    if sent.len() >= length.unwrap_or(0) {
                        log.lock().unwrap().push(text);
                        break;
                    }
                }
                let head = format!("HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                socket.write_all(format!("{head}{body}").as_bytes()).await.unwrap();
            }
        });
        (url, seen)
    }

    fn client(id: &str, url: &str) -> HostedClient {
        HostedClient::at(find(id).unwrap(), url, "secret").unwrap()
    }

    fn request(schema: bool) -> CompletionRequest {
        CompletionRequest {
            model: "m".into(),
            messages: vec![ChatMessage::new(Role::System, "Be brief"), ChatMessage::new(Role::User, "Hi")],
            temperature: 0.2,
            schema: schema.then(|| json!({"type": "object"})),
        }
    }

    fn sent(log: &Arc<Mutex<Vec<String>>>, i: usize) -> (String, Value) {
        let log = log.lock().unwrap();
        let (head, body) = log[i].split_once("\r\n\r\n").unwrap();
        (head.to_lowercase(), serde_json::from_str(body).unwrap())
    }

    #[tokio::test]
    async fn speaks_openai() {
        let (url, log) = stand_in(vec![(200, r#"{"choices":[{"message":{"content":"{}"},"finish_reason":"stop"}]}"#)]).await;
        assert_eq!(client("groq", &url).complete(request(true)).await.unwrap(), "{}");
        let (head, body) = sent(&log, 0);
        assert!(head.starts_with("post /chat/completions") && head.contains("authorization: bearer secret"));
        assert_eq!(body["response_format"]["json_schema"]["strict"], true);
        assert_eq!(body["messages"][0]["role"], "system");
        assert!(body.get("temperature").is_none());
    }

    #[tokio::test]
    async fn speaks_anthropic() {
        let reply = r#"{"content":[{"type":"thinking","thinking":""},{"type":"text","text":"{}"}],"stop_reason":"end_turn"}"#;
        let (url, log) = stand_in(vec![(200, reply)]).await;
        assert_eq!(client("anthropic", &url).complete(request(true)).await.unwrap(), "{}");
        let (head, body) = sent(&log, 0);
        assert!(head.starts_with("post /messages") && head.contains("anthropic-version: 2026-10-21"));
        assert_eq!(body["system"], "Be brief");
        assert_eq!(body["messages"].as_array().unwrap().len(), 1);
        assert_eq!(body["output_config"]["format"]["type"], "json_schema");
        assert!(body["max_tokens"].is_number() && body.get("temperature").is_none());
    }

    #[tokio::test]
    async fn a_model_without_schemas_is_asked_in_words() {
        let ok = r#"{"choices":[{"message":{"content":"{}"},"finish_reason":"stop"}]}"#;
        let (url, log) = stand_in(vec![(400, r#"{"error":{"message":"no json_schema"}}"#), (200, ok)]).await;
        assert_eq!(client("groq", &url).complete(request(true)).await.unwrap(), "{}");
        let (_, body) = sent(&log, 1);
        assert!(body.get("response_format").is_none());
        assert!(body["messages"][0]["content"].as_str().unwrap().contains("JSON schema"));
    }

    #[tokio::test]
    async fn streams_from_both() {
        let openai = "data: {\"choices\":[{\"delta\":{\"content\":\"Hel\"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"lo\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n";
        let anthropic = "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"thinking_delta\",\"thinking\":\"hm\"}}\n\nevent: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"text_delta\",\"text\":\"Hello\"}}\n\nevent: message_delta\ndata: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"}}\n\n";
        for (id, body) in [("openai", openai), ("anthropic", anthropic)] {
            let (url, _) = stand_in(vec![(200, body)]).await;
            let (out, mut pieces) = tokio::sync::mpsc::unbounded_channel();
            assert_eq!(client(id, &url).stream(request(false), out).await.unwrap(), "Hello");
            assert!(pieces.recv().await.is_some());
        }
    }

    #[tokio::test]
    async fn problems_are_explained() {
        let cases = [
            ("gemini", 401, r#"[{"error":{"message":"bad key"}}]"#, "did not accept the API key"),
            ("groq", 429, r#"{"error":{"message":"slow down"}}"#, "limit at Groq is reached"),
            ("groq", 200, r#"{"choices":[{"message":{"content":"{"},"finish_reason":"length"}]}"#, "ran out of room"),
            ("anthropic", 200, r#"{"content":[],"stop_reason":"refusal"}"#, "declined"),
        ];
        for (id, status, body, expected) in cases {
            let (url, _) = stand_in(vec![(status, body)]).await;
            let error = client(id, &url).complete(request(false)).await.unwrap_err().to_string();
            assert!(error.contains(expected), "{error}");
            assert!(!error.contains("secret"));
        }
    }

    #[tokio::test]
    async fn lists_models_that_can_chat() {
        let (url, _) = stand_in(vec![(200, r#"{"data":[{"id":"models/gemini-b"},{"id":"models/gemini-a"},{"id":"models/gemini-embedding"}]}"#)]).await;
        assert_eq!(client("gemini", &url).list_models().await.unwrap(), ["gemini-a", "gemini-b"]);
    }

    #[test]
    fn keys_are_required_and_protected() {
        let new = |id: &str, url: &str, key: &str| HostedClient::new(find(id).unwrap(), url, key);
        assert!(new("groq", "", " ").is_err());
        assert!(new("custom", "", "k").is_err());
        assert!(new("custom", "http://localhost:1234/v1", "").is_ok());
        assert!(new("custom", "http://127.0.0.1:1234/v1", "k").is_ok());
        assert!(new("custom", "http://localhost.evil.com/v1", "k").is_err());
        assert!(new("custom", "http://localhost:x@evil.com/v1", "k").is_err());
        assert_eq!(new("custom", "gateway.example/v1/", "k").unwrap().base_url, "https://gateway.example/v1");
    }
}
