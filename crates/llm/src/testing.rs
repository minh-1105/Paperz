//! A fake LLM HTTP server on localhost, for tests (feature `test-util`).

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// A scripted HTTP response.
#[derive(Debug, Clone)]
pub struct FakeResponse {
    pub status: u16,
    pub headers: Vec<(&'static str, String)>,
    pub body: Value,
}

impl FakeResponse {
    pub fn new(status: u16, body: Value) -> Self {
        Self {
            status,
            headers: Vec::new(),
            body,
        }
    }

    pub fn header(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.headers.push((name, value.into()));
        self
    }

    /// A successful answer from Ollama's chat API.
    pub fn ollama(text: &str) -> Self {
        Self::new(
            200,
            json!({
                "model": "fake",
                "message": {"role": "assistant", "content": text},
                "done": true,
                "done_reason": "stop",
                "prompt_eval_count": 11,
                "eval_count": 7
            }),
        )
    }

    /// A successful answer from Gemini's `generateContent`.
    pub fn gemini(text: &str) -> Self {
        Self::new(
            200,
            json!({
                "candidates": [{"finishReason": "STOP",
                    "content": {"role": "model", "parts": [{"text": text}]}}],
                "usageMetadata": {"promptTokenCount": 11, "candidatesTokenCount": 7,
                    "totalTokenCount": 18},
                "modelVersion": "fake"
            }),
        )
    }
}

/// A request the server received.
#[derive(Debug, Clone)]
pub struct FakeRequest {
    pub path: String,
    /// The raw header lines, with lowercase names.
    pub headers: Vec<(String, String)>,
    pub body: Value,
}

impl FakeRequest {
    pub fn header(&self, name: &str) -> Option<&str> {
        let found = self.headers.iter().find(|(n, _)| n == name);
        found.map(|(_, value)| value.as_str())
    }
}

/// Answers requests with scripted responses in order, then with status 500.
#[derive(Debug)]
pub struct FakeServer {
    url: String,
    requests: Arc<Mutex<Vec<FakeRequest>>>,
}

impl FakeServer {
    pub async fn start(responses: impl IntoIterator<Item = FakeResponse>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .unwrap_or_else(|e| panic!("bind: {e}"));
        let address = listener
            .local_addr()
            .unwrap_or_else(|e| panic!("address: {e}"));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&requests);
        let mut script: VecDeque<FakeResponse> = responses.into_iter().collect();
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let Some(request) = read_request(&mut stream).await else {
                    continue;
                };
                seen.lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(request);
                let response = script
                    .pop_front()
                    .unwrap_or_else(|| FakeResponse::new(500, json!({"error": "script used up"})));
                write_response(&mut stream, &response).await;
            }
        });
        Self {
            url: format!("http://{address}/"),
            requests,
        }
    }

    /// The base URL, ending in `/`.
    pub fn url(&self) -> &str {
        &self.url
    }

    pub fn requests(&self) -> Vec<FakeRequest> {
        let requests = self.requests.lock();
        requests.unwrap_or_else(PoisonError::into_inner).clone()
    }
}

async fn read_request(stream: &mut TcpStream) -> Option<FakeRequest> {
    let mut data = Vec::new();
    let head_end = loop {
        if let Some(at) = data.windows(4).position(|w| w == b"\r\n\r\n") {
            break at;
        }
        if stream.read_buf(&mut data).await.ok()? == 0 {
            return None;
        }
    };
    let head = String::from_utf8_lossy(&data[..head_end]).into_owned();
    let mut lines = head.lines();
    let path = lines.next()?.split(' ').nth(1)?.to_owned();
    let headers: Vec<(String, String)> = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.to_lowercase(), value.trim().to_owned()))
        .collect();
    let length = headers
        .iter()
        .find(|(name, _)| name == "content-length")
        .and_then(|(_, value)| value.parse().ok())
        .unwrap_or(0);
    let mut body = data.split_off(head_end + 4);
    while body.len() < length {
        if stream.read_buf(&mut body).await.ok()? == 0 {
            return None;
        }
    }
    Some(FakeRequest {
        path,
        headers,
        body: serde_json::from_slice(&body).unwrap_or(Value::Null),
    })
}

async fn write_response(stream: &mut TcpStream, response: &FakeResponse) {
    let body = response.body.to_string();
    let mut head = format!(
        "HTTP/1.1 {} Fake\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n",
        response.status,
        body.len()
    );
    for (name, value) in &response.headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    // The client may have gone away; its side of the test reports that.
    let _ = stream
        .write_all(format!("{head}\r\n{body}").as_bytes())
        .await;
    let _ = stream.shutdown().await;
}
