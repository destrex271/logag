use std::{collections::HashMap, fs::File, io::Read, path::Path, sync::Arc};

use serde::Serialize;

use crate::{
    global_config::GlobalConfig, llm::workers::{LLMWorker, LLMWorkerErrors}, shared_log::{self, agent_recorder::AgentRecorder, traits::SharedLog},
};

pub enum ConsolidationError {
    LLMFailure(LLMWorkerErrors),
    UnableToReadInstructions(String),
    UnreadableInputPrompt(String),
    UnableToPraseFinalPrompt(String),
    NotImplemented(String),
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub enum ProcessTier {
    Tier3,
}

pub struct ConsolidateResponseSlice {
    user_prompt: String,
    agent_response: String,
}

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
    agent_prompts: AgentPromptPayload,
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
    fn new(worker: Box<dyn LLMWorker>, global_config: &GlobalConfig) -> Self {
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
        let grouped_user_prompts = self.shared_log.find_all_user_events_grouped_by_similar_for_project(project_id);
        let ai_responses_for_user_prompts = self.shared_log
        for tier_level in expected_tiers{
            // Create req.
            let req = self.create_memory_consolidation_request(&tier_level, consolidation_request)
            // Send req.
            // Read Response of consolidation.
            // Store the generated facts.
        }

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
        let _response = self
            .worker
            .send_request(payload)
            .await
            .map_err(ConsolidationError::LLMFailure);
        Ok(ConsolidatedResponse { response: vec![] })
    }
}
