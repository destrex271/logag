use rmcp::schemars::JsonSchema;
use rmcp::serde::Deserialize;

use crate::shared_log::errors::SharedLogErrors;
use crate::shared_log::log::{LogContent, LogEvent};
use crate::shared_log::user_embedding_model::SlimUserEmbeddingInput;

#[derive(Debug, Deserialize, JsonSchema, Clone)]
pub enum EventType {
    UserInput,
    AgentOutput,
}

impl std::fmt::Display for EventType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EventType::UserInput => write!(f, "user_input"),
            EventType::AgentOutput => write!(f, "agent_output"),
        }
    }
}

pub trait SharedLog {
    fn append_event(&self, event: Box<dyn Event>, project_lane: uuid::Uuid) -> uuid::Uuid;
    fn append_event_pair(
        &self,
        user_input: Box<dyn Event>,
        agent_output: Box<dyn Event>,
        project_lane: uuid::Uuid,
    );
    fn find_similar_user_event(
        &self,
        user_input: String,
        project_lane: uuid::Uuid,
    ) -> Result<SlimUserEmbeddingInput, SharedLogErrors>;
    fn fetch_ai_response_for_user_event(
        &self,
        user_input_id: uuid::Uuid,
        project_lane: uuid::Uuid,
    ) -> Result<LogContent, SharedLogErrors>;
    fn find_all_user_events_grouped_by_similar_for_project(
        &self,
        project_lane: uuid::Uuid,
    ) -> Result<Vec<Vec<(uuid::Uuid, String)>>, SharedLogErrors>;
    fn get_all_ai_prompts_for_user_prompt_ids(
        &self,
        user_event_ids: Vec<uuid::Uuid>,
    ) -> Result<Vec<LogEvent>, SharedLogErrors>;
}

#[async_trait::async_trait]
pub trait Event: Send + Sync {
    fn get_event_type(&self) -> EventType;
    fn get_content(&self) -> String;
    fn get_id(&self) -> uuid::Uuid; // Only use uuid v7.
    fn get_timestamp(&self) -> isize;
    fn get_project_lane(&self) -> uuid::Uuid;
}

#[derive(Clone)]
pub struct EventFactory;

impl EventFactory {
    pub fn new() -> Self {
        EventFactory {}
    }

    pub fn create_log_event(
        &self,
        content: String,
        timestamp: String,
        event_type: EventType,
        project_lane: uuid::Uuid,
    ) -> Box<dyn Event> {
        Box::new(LogEvent::new(event_type, content, timestamp, project_lane))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_event_type_display_user_input() {
        assert_eq!(EventType::UserInput.to_string(), "user_input");
    }

    #[test]
    fn test_event_type_display_agent_output() {
        assert_eq!(EventType::AgentOutput.to_string(), "agent_output");
    }

    #[test]
    fn test_event_factory_creates_log_event() {
        let factory = EventFactory::new();
        let event = factory.create_log_event(
            "hello".to_string(),
            "1000000".to_string(),
            EventType::UserInput,
            uuid::Uuid::nil(),
        );
        assert_eq!(event.get_content(), "hello");
        assert_eq!(event.get_timestamp(), 1000000);
    }
}
