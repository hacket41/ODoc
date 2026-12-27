//! Talks to a hosted service in the words of its [`Dialect`].

use crate::dialect::{Dialect, End};
use agent_core::ports::{CompletionRequest, LlmClient};
use anyhow::Context;
use async_trait::async_trait;
use reqwest::{RequestBuilder, Response, StatusCode};
use serde_json::Value;
use std::time::Duration;
use tokio::sync::mpsc::UnboundedSender;

const OUT_OF_ROOM: &str = "the model ran out of room before it finished. Try a shorter text, or another model";
const DECLINED: &str = "the model declined to answer this";

/// Pauses before trying again when a service is busy, as free tiers often are.
const PAUSES: [Duration; 2] = [Duration::from_secs(2), Duration::from_secs(6)];
/// Longest wait a service may ask for before it counts as an error.
const LONGEST_PAUSE: Duration = Duration::from_secs(20);

/// Where a service is and how to speak to it.
pub struct Connection {
    /// Shown in messages.
    pub name: String,
    pub url: String,
    /// Empty for a server that wants none.
    pub key: String,
    pub dialect: &'static dyn Dialect,
}

pub struct HostedClient {
    to: Connection,
    pauses: &'static [Duration],
    http: reqwest::Client,
}

impl HostedClient {
    pub fn new(connection: Connection) -> anyhow::Result<Self> {
        let Connection { name, url, key, dialect } = connection;
        let (url, key) = (url.trim().trim_end_matches('/'), key.trim().to_string());
        anyhow::ensure!(!url.is_empty(), "add the address of the server first");
        let url = if url.contains("://") { url.to_string() } else { format!("https://{url}") };
        anyhow::ensure!(key.is_empty() || !leaves_unprotected(&url), "this address would send your API key unprotected. Use https");
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            // Reasoning models can be silent for a while, but not forever.
            .read_timeout(Duration::from_secs(300))
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        Ok(Self { to: Connection { name, url, key, dialect }, pauses: &PAUSES, http })
    }

    /// Sends a request, and again after a pause while the service is busy.
    async fn send(&self, request: RequestBuilder) -> anyhow::Result<Response> {
        let request = if self.to.key.is_empty() { request } else { request.bearer_auth(&self.to.key) };
        let request = self.to.dialect.prepare(request);
        let mut pauses = self.pauses.iter();
        loop {
            let attempt = request.try_clone().context("the request can't be sent twice")?;
            let resp = attempt.send().await.with_context(|| format!("can't reach {}. Are you online?", self.to.name))?;
            let busy = matches!(resp.status().as_u16(), 429 | 500 | 502 | 503 | 504 | 529);
            let Some(pause) = pauses.next().filter(|_| busy) else { return Ok(resp) };
            let asked = resp.headers().get("retry-after").and_then(|v| v.to_str().ok()?.parse().ok()).map(Duration::from_secs);
            if asked.is_some_and(|a| a > LONGEST_PAUSE) {
                return Ok(resp);
            }
            tokio::time::sleep(asked.unwrap_or(*pause)).await;
        }
    }

    async fn post(&self, req: &CompletionRequest, stream: bool) -> anyhow::Result<Response> {
        let dialect = self.to.dialect;
        let url = format!("{}/{}", self.to.url, dialect.chat_path());
        let resp = self.send(self.http.post(&url).json(&dialect.body(req, stream, true))).await?;
        // Not every model can be held to a schema. Those are asked nicely.
        let refused = matches!(resp.status().as_u16(), 400 | 404 | 422);
        if refused && req.schema.is_some() {
            let resp = self.send(self.http.post(&url).json(&dialect.body(req, stream, false))).await?;
            return self.checked(resp).await;
        }
        self.checked(resp).await
    }

    async fn checked(&self, resp: Response) -> anyhow::Result<Response> {
        let status = resp.status();
        if status.is_success() {
            return Ok(resp);
        }
        let name = &self.to.name;
        let detail = resp.json::<Value>().await.unwrap_or_default();
        // Gemini wraps its errors in a list.
        let detail = detail.get(0).unwrap_or(&detail);
        let detail = error_text(detail).unwrap_or("no details given");
        // Gemini answers 400, not 401, to a wrong key.
        let bad_key = status == StatusCode::BAD_REQUEST && detail.to_lowercase().contains("api key");
        match status {
            _ if bad_key => anyhow::bail!("{name} did not accept the API key ({detail})"),
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => anyhow::bail!("{name} did not accept the API key ({detail})"),
            StatusCode::PAYMENT_REQUIRED => anyhow::bail!("{name} wants credit for this model ({detail})"),
            StatusCode::TOO_MANY_REQUESTS => {
                anyhow::bail!("the limit at {name} is reached. Wait a little, or choose another model ({detail})")
            }
            _ => anyhow::bail!("{name} answered {status}: {detail}"),
        }
    }
}

/// Services list models of every kind; only some can hold a conversation.
fn can_chat(id: &str) -> bool {
    const OTHER: [&str; 21] = [
        "embed", "tts", "whisper", "transcribe", "image", "audio", "moderation", "dall-e", "realtime", "-live", "veo-",
        "imagen", "lyria", "sora", "orpheus", "guard", "robotics", "nano-banana", "gemini-omni", "genie", "computer-use",
    ];
    let id = id.to_lowercase();
    !OTHER.iter().any(|w| id.contains(w))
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
            anyhow::bail!("{} stopped: {error}", self.to.name);
        }
        let (text, end) = self.to.dialect.read(&reply);
        anyhow::ensure!(end != End::OutOfRoom, "{OUT_OF_ROOM}");
        anyhow::ensure!(end != End::Declined, "{DECLINED}");
        Ok(text)
    }

    async fn stream(&self, req: CompletionRequest, out: UnboundedSender<String>) -> anyhow::Result<String> {
        let mut resp = self.post(&req, true).await?;
        let mut pending: Vec<u8> = vec![];
        let mut full = String::new();
        let mut last = End::Normal;
        while let Some(chunk) = resp.chunk().await.with_context(|| format!("the connection to {} was lost", self.to.name))? {
            pending.extend_from_slice(&chunk);
            // Server-sent events: the JSON is on lines that start with "data:".
            while let Some(stop) = pending.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = pending.drain(..=stop).collect();
                let Some(data) = line.strip_prefix(b"data:") else { continue };
                let Ok(event) = serde_json::from_slice::<Value>(data) else { continue };
                if let Some(error) = error_text(&event) {
                    anyhow::bail!("{} stopped: {error}", self.to.name);
                }
                let (piece, end) = self.to.dialect.read_event(&event);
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
        let request = self.http.get(format!("{}/{}", self.to.url, self.to.dialect.models_path())).timeout(Duration::from_secs(20));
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
    use crate::{Anthropic, OpenAi};
    use agent_core::ports::{ChatMessage, Role};
    use serde_json::json;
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
        let (name, dialect): (_, &'static dyn Dialect) = match id {
            "anthropic" => ("Anthropic Claude", &Anthropic),
            "groq" => ("Groq", &OpenAi),
            other => (other, &OpenAi),
        };
        let to = Connection { name: name.into(), url: url.into(), key: "secret".into(), dialect };
        HostedClient { pauses: &[], ..HostedClient::new(to).unwrap() }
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
            ("gemini", 400, r#"{"error":{"message":"Please pass a valid API key"}}"#, "did not accept the API key"),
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

    #[tokio::test]
    async fn a_busy_service_is_asked_again() {
        let ok = r#"{"choices":[{"message":{"content":"Hi"},"finish_reason":"stop"}]}"#;
        let (url, log) = stand_in(vec![(503, "{}"), (429, "{}"), (200, ok)]).await;
        let patient = HostedClient { pauses: &[Duration::ZERO, Duration::ZERO], ..client("gemini", &url) };
        assert_eq!(patient.complete(request(false)).await.unwrap(), "Hi");
        assert_eq!(log.lock().unwrap().len(), 3);
    }

    #[test]
    fn leaves_out_models_that_cannot_chat() {
        assert!(can_chat("gemini-helium") && can_chat("openai/gpt-oss-120b"));
        assert!(!can_chat("text-embedding-3-small") && !can_chat("whisper-large-v3") && !can_chat("gemini-live-1"));
    }

    #[test]
    fn keys_are_protected() {
        let new = |url: &str, key: &str| {
            HostedClient::new(Connection { name: "x".into(), url: url.into(), key: key.into(), dialect: &OpenAi })
        };
        assert!(new("", "k").is_err());
        assert!(new("http://localhost:1234/v1", "").is_ok());
        assert!(new("http://127.0.0.1:1234/v1", "k").is_ok());
        assert!(new("http://10.0.0.5:8000/v1", "").is_ok(), "no key, nothing to protect");
        assert!(new("http://localhost.evil.com/v1", "k").is_err());
        assert!(new("http://localhost:x@evil.com/v1", "k").is_err());
        assert_eq!(new("gateway.example/v1/", "k").unwrap().to.url, "https://gateway.example/v1");
    }
}
