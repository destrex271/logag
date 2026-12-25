use std::{collections::HashMap, fs::File, io::Read, path::Path, sync::Arc};

use serde::{Deserialize, Serialize};

use crate::{
    global_config::GlobalConfig,
    llm::workers::{LLMWorker, LLMWorkerErrors},
    shared_log::{
        agent_recorder::AgentRecorder,
        traits::{Event, SharedLog},
    },
};

pub enum ConsolidationError {
    LLMFailure(LLMWorkerErrors),
    UnableToReadInstructions(String),
    UnableToGenerateConsolidationPayload(String),
    UnreadableInputPrompt(String),
    UnableToPraseFinalPrompt(String),
    UnableToParseConsolidationResponse(String),
    UnableToStoreFactUserQuestion(String),
    UnableToStoreFactAgentResponse(String),
    NotImplemented(String),
}

impl std::fmt::Display for ConsolidationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ConsolidationError::LLMFailure(err) => match err {
                LLMWorkerErrors::ProviderError(msg) => write!(f, "LLM provider error: {}", msg),
            },
            ConsolidationError::UnableToReadInstructions(msg) => {
                write!(f, "unable to read instructions: {}", msg)
            }
            ConsolidationError::UnableToGenerateConsolidationPayload(msg) => {
                write!(f, "unable to generate consolidation payload: {}", msg)
            }
            ConsolidationError::UnreadableInputPrompt(msg) => {
                write!(f, "unreadable input prompt: {}", msg)
            }
            ConsolidationError::UnableToPraseFinalPrompt(msg) => {
                write!(f, "unable to parse final prompt: {}", msg)
            }
            ConsolidationError::UnableToParseConsolidationResponse(msg) => {
                write!(f, "unable to parse consolidation response: {}", msg)
            }
            ConsolidationError::UnableToStoreFactUserQuestion(msg) => {
                write!(f, "unable to store fact user question: {}", msg)
            }
            ConsolidationError::UnableToStoreFactAgentResponse(msg) => {
                write!(f, "unable to store fact agent response: {}", msg)
            }
            ConsolidationError::NotImplemented(msg) => write!(f, "not implemented: {}", msg),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub enum ProcessTier {
    Tier3,
}

#[derive(Deserialize)]
pub struct ConsolidateResponseSlice {
    user_prompt: String,
    agent_response: String,
}

#[derive(Deserialize)]
pub struct ConsolidatedResponse {
    response: Vec<ConsolidateResponseSlice>,
}

#[derive(Serialize)]
pub struct AgentPromptPayload {
    timestamp: usize,
    content: String,
}

#[derive(Serialize)]
pub struct ConsolidationPayload {
    user_prompt: String,
    agent_prompts: Vec<AgentPromptPayload>,
}

#[derive(Serialize)]
pub struct LLMPayload {
    system_prompt: String,
    user_prompt: String,
}

pub struct MemoryConsolidator {
    worker: Box<dyn LLMWorker>,
    shared_log: std::sync::Arc<AgentRecorder>,
    tier_to_file_map: HashMap<ProcessTier, String>,
}

impl MemoryConsolidator {
    #![allow(dead_code)]
    pub fn new(worker: Box<dyn LLMWorker>, global_config: &GlobalConfig) -> Self {
        let mut map: HashMap<ProcessTier, String> = HashMap::new();
        let recorder = Arc::new(AgentRecorder::new());
        map.insert(
            ProcessTier::Tier3,
            global_config.fetch_bin_root() + "static/tier3_prompt.md",
        );
        recorder.initialize(global_config.clone());
        MemoryConsolidator {
            worker,
            shared_log: recorder,
            tier_to_file_map: map,
        }
    }

    pub async fn trigger_dreams_for_project(
        &self,
        expected_tiers: Vec<ProcessTier>,
        project_id: uuid::Uuid,
    ) -> Result<(), ConsolidationError> {
        let grouped_user_prompts = self
            .shared_log
            .find_all_user_events_grouped_by_similar_for_project(project_id)
            .map_err(|err| {
                ConsolidationError::UnableToGenerateConsolidationPayload(err.to_string())
            })?;
        let ai_responses_for_user_prompts = self
            .shared_log
            .get_all_ai_prompts_for_user_prompt_ids(
                grouped_user_prompts
                    .iter()
                    .flatten()
                    .map(|(id, _)| *id)
                    .collect(),
            )
            .map_err(|err| {
                ConsolidationError::UnableToGenerateConsolidationPayload(err.to_string())
            })?;
        for tier_level in expected_tiers {
            // Create req.
            let consolidation_request = ConsolidationPayload {
                user_prompt: grouped_user_prompts
                    .iter()
                    .flatten()
                    .map(|(_, content)| content.clone())
                    .collect::<Vec<String>>()
                    .join("\n"),
                agent_prompts: ai_responses_for_user_prompts
                    .iter()
                    .map(|event| AgentPromptPayload {
                        timestamp: event.get_timestamp().max(0) as usize,
                        content: event.get_content(),
                    })
                    .collect(),
            };
            let req =
                self.create_memory_consolidation_request(&tier_level, consolidation_request)?;
            // Send req.
            let response = self.send_memory_consolidation_request(req).await?;
            // Read Response of consolidation.
            // Store the generated facts.
            for slice in response.response {
                self.store_consolidation_facts(slice.user_prompt, slice.agent_response)
                    .await?;
            }
        }

        Ok(())
    }

    pub async fn store_consolidation_facts(
        &self,
        user_question: String,
        agent_response: String,
    ) -> Result<(), ConsolidationError> {
        let storage = self.shared_log.storage().ok_or_else(|| {
            ConsolidationError::UnableToStoreFactUserQuestion(
                "storage engine is not initialized".to_string(),
            )
        })?;
        let generated_on = chrono::Utc::now().timestamp().to_string();
        let user_question_id = storage
            .store_fact_user_question(user_question, generated_on.clone())
            .await
            .map_err(|err| {
                ConsolidationError::UnableToStoreFactUserQuestion(err.to_string())
            })?;
        storage
            .store_fact_agent_response(agent_response, generated_on, user_question_id)
            .await
            .map_err(|err| ConsolidationError::UnableToStoreFactAgentResponse(err.to_string()))?;
        Ok(())
    }

    fn read_base_instruction_file(
        &self,
        tier_level: &ProcessTier,
    ) -> Result<String, ConsolidationError> {
        let path = self.tier_to_file_map.get(&tier_level.clone()).unwrap();
        match File::open(Path::new(path.clone().as_str())) {
            Err(err) => Err(ConsolidationError::UnableToReadInstructions(format!(
                "Unable to read: {}; {}",
                path.clone(),
                err
            ))),
            Ok(mut fl) => {
                let mut data: String = String::new();
                match fl.read_to_string(&mut data) {
                    Err(err) => Err(ConsolidationError::UnableToReadInstructions(format!(
                        "Error while reading file: {}",
                        err
                    ))),
                    Ok(_) => Ok(data),
                }
            }
        }
    }

    fn create_memory_consolidation_request(
        &self,
        tier_level: &ProcessTier,
        consolidation_request: ConsolidationPayload,
    ) -> Result<LLMPayload, ConsolidationError> {
        let base_instructions = self.read_base_instruction_file(tier_level)?;
        let user_prompt = serde_json::to_string(&consolidation_request)
            .map_err(|err| ConsolidationError::UnreadableInputPrompt(err.to_string()))?;
        Ok(LLMPayload {
            system_prompt: base_instructions,
            user_prompt,
        })
    }

    async fn send_memory_consolidation_request(
        &self,
        payload: LLMPayload,
    ) -> Result<ConsolidatedResponse, ConsolidationError> {
        let payload = serde_json::to_string(&payload)
            .map_err(|err| ConsolidationError::UnableToPraseFinalPrompt(err.to_string()))?;
        let response = self
            .worker
            .send_request(payload)
            .await
            .map_err(ConsolidationError::LLMFailure)?;
        let consolidated_response: ConsolidatedResponse =
            serde_json::from_str(response.raw_response()).map_err(|err| {
                ConsolidationError::UnableToParseConsolidationResponse(err.to_string())
            })?;
        Ok(consolidated_response)
    }
}
