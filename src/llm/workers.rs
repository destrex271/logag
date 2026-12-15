use serde::{Deserialize, Serialize};

use crate::llm::{cloudflare::CloudflareWorker, workers::LLMProvider::Cloudflare};

pub enum LLMWorkerErrors {
    ProviderError(String),
}

#[derive(Clone, Deserialize, Serialize)]
pub enum LLMProvider {
    Cloudflare,
    Dummy,
}

pub struct LLMResponse {
    raw_response: String,
    new_user_prompts: Option<Vec<String>>,
    consolidated_ai_response: Option<String>,
}

impl LLMResponse {
    pub fn new(raw_response: String) -> Self {
        LLMResponse {
            raw_response,
            new_user_prompts: None,
            consolidated_ai_response: None,
        }
    }
}

#[async_trait::async_trait]
pub trait LLMWorker: Send + Sync {
    async fn send_request(&self, body: String) -> Result<LLMResponse, LLMWorkerErrors>;
}

pub struct LLMWorkerManager {}
impl LLMWorkerManager {
    pub fn new() -> Self {
        LLMWorkerManager {}
    }

    pub fn return_concrete_worker(
        &self,
        provider: LLMProvider,
        model_identifier: String,
    ) -> Box<dyn LLMWorker + Send> {
        match provider {
            Cloudflare => Box::new(CloudflareWorker::new(model_identifier)),
            _Dummy => panic!("Dummy does not exist!"),
            _ => panic!("Unavailable LLMWorker provider."),
        }
    }
}

impl Default for LLMWorkerManager {
    fn default() -> Self {
        Self::new()
    }
}
