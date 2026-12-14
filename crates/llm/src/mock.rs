//! A scripted [`LlmProvider`] for tests.

use std::collections::VecDeque;
use std::future::Future;
use std::sync::{Mutex, MutexGuard};

use crate::provider::{LlmError, LlmProvider, LlmRequest, LlmResponse, Usage};

/// Returns scripted responses in order and records every request it receives.
///
/// Once the script is used up, each further request fails with [`LlmError::MockExhausted`].
#[derive(Debug, Default)]
pub struct MockProvider {
    script: Mutex<VecDeque<Result<LlmResponse, LlmError>>>,
    requests: Mutex<Vec<LlmRequest>>,
}

impl MockProvider {
    pub fn new() -> Self {
        Self::default()
    }

    /// A mock that answers with each text in turn, reporting fixed token counts.
    pub fn with_texts<I, S>(texts: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let mock = Self::new();
        for text in texts {
            mock.push_text(text);
        }
        mock
    }

    /// Queues a successful response with `text`.
    pub fn push_text(&self, text: impl Into<String>) {
        self.push(Ok(LlmResponse {
            text: text.into(),
            model: "mock-model".to_owned(),
            usage: Usage {
                input_tokens: 10,
                output_tokens: 5,
            },
        }));
    }

    /// Queues any result, including errors.
    pub fn push(&self, result: Result<LlmResponse, LlmError>) {
        lock(&self.script).push_back(result);
    }

    /// Every request received so far, in order.
    pub fn requests(&self) -> Vec<LlmRequest> {
        lock(&self.requests).clone()
    }

    /// Number of scripted responses not yet used.
    pub fn remaining(&self) -> usize {
        lock(&self.script).len()
    }
}

/// A test double must keep working after a panicking test thread poisoned a lock.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl LlmProvider for MockProvider {
    fn name(&self) -> &str {
        "mock"
    }

    fn complete(
        &self,
        request: &LlmRequest,
    ) -> impl Future<Output = Result<LlmResponse, LlmError>> + Send {
        lock(&self.requests).push(request.clone());
        let next = lock(&self.script)
            .pop_front()
            .unwrap_or(Err(LlmError::MockExhausted));
        std::future::ready(next)
    }
}
