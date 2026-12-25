use crate::global_config::GlobalConfig;
use crate::language_handler::service::LanguageService;
use crate::shared_log::agent_recorder::AgentRecorder;
use crate::shared_log::traits::{EventFactory, EventType, SharedLog};
use rmcp::schemars::JsonSchema;
use rmcp::serde::Deserialize;
use rmcp::{handler::server::wrapper::Parameters, tool, tool_router};
use std::str::FromStr;
use uuid;

pub struct EventAggregator {
    event_factory: EventFactory,
    global_config: GlobalConfig,
    shared_log: std::sync::Arc<AgentRecorder>,
    lang_service: LanguageService,
}

#[derive(Debug, Deserialize, JsonSchema, Clone)]
pub struct MCPEvent {
    event_type: EventType,
    content: String,
    unix_epoch_timestamp: String,
    agent_notes: String,
    project_lane: String,
}

impl Clone for EventAggregator {
    fn clone(&self) -> Self {
        EventAggregator {
            event_factory: EventFactory::new(),
            global_config: self.global_config.clone(),
            shared_log: self.shared_log.clone(),
            lang_service: LanguageService::new(),
        }
    }
}

#[tool_router(server_handler)]
impl EventAggregator {
    pub fn new(global_config: GlobalConfig) -> Self {
        let recorder = std::sync::Arc::new(AgentRecorder::new());
        recorder.initialize(global_config.clone());
        EventAggregator {
            event_factory: EventFactory::new(),
            shared_log: recorder,
            global_config,
            lang_service: LanguageService::new(),
        }
    }

    #[tool(description = "Register User/Agent/Thinking event")]
    pub fn add_event(
        &self,
        Parameters(MCPEvent {
            event_type,
            content,
            unix_epoch_timestamp,
            agent_notes,
            project_lane,
        }): Parameters<MCPEvent>,
    ) -> String {
        let project_lane_uuid =
            uuid::Uuid::from_str(&project_lane).unwrap_or_else(|_| uuid::Uuid::nil());
        let formatted_content = self.lang_service.format_content(&content);
        self.shared_log.append_event(
            self.event_factory.create_log_event(
                formatted_content,
                unix_epoch_timestamp,
                event_type,
                project_lane_uuid,
            ),
            project_lane_uuid,
        );
        tracing::info!("{:?}", agent_notes);
        tracing::info!(agent_notes = %agent_notes, "add_event called");
        "success".to_string()
    }

    pub fn add_event_pair_from_raw_stream(
        &self,
        user_content: String,
        agent_content: String,
        unix_epoch_timestamp: String,
        project_lane: String,
    ) -> String {
        let project_lane_uuid =
            uuid::Uuid::from_str(&project_lane).unwrap_or_else(|_| uuid::Uuid::nil());
        // Verify if the content from user is event useful to store as a dedicated user event.
        if !self.lang_service.is_input_valueable(&user_content)
            || !self.lang_service.is_input_valueable(&agent_content)
        {
            tracing::info!(
                "Data sent by agent is not valuable -- will not store this information."
            );
            return "success".to_string();
        }
        self.shared_log.append_event_pair(
            self.event_factory.create_log_event(
                self.lang_service.format_content(&user_content),
                unix_epoch_timestamp.clone(),
                EventType::UserInput,
                project_lane_uuid,
            ),
            self.event_factory.create_log_event(
                self.lang_service.format_content(&agent_content),
                unix_epoch_timestamp,
                EventType::AgentOutput,
                project_lane_uuid,
            ),
            project_lane_uuid,
        );
        "success".to_string()
    }
}

#[cfg(test)]
impl EventAggregator {
    pub fn new_with_recorder(recorder: std::sync::Arc<AgentRecorder>) -> Self {
        EventAggregator {
            event_factory: EventFactory::new(),
            shared_log: recorder,
            global_config: GlobalConfig {
                storage_backend: crate::storage::traits::StorageBackend::Postgres,
                database_connection_string: "postgres://localhost:5432/test".into(),
                llm_provider: crate::llm::workers::LLMProvider::Dummy,
                model_indentifier: "test-model".into(),
            },
            lang_service: LanguageService::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared_log::agent_recorder::test_utils::MockStorageEngine;
    use crate::shared_log::traits::EventType;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use uuid;

    #[tokio::test(flavor = "multi_thread")]
    async fn test_event_aggregator_add_event_with_storage() {
        let store_count = std::sync::Arc::new(AtomicUsize::new(0));
        let engine = Box::new(MockStorageEngine {
            store_count: store_count.clone(),
        });
        let recorder = AgentRecorder::new_with_storage(engine);
        let factory = EventFactory::new();
        let global_config = GlobalConfig {
            storage_backend: crate::storage::traits::StorageBackend::Postgres,
            database_connection_string: "postgres://localhost:5432/test".into(),
            llm_provider: crate::llm::workers::LLMProvider::Dummy,
            model_indentifier: "test-model".into(),
        };

        let aggregator = EventAggregator {
            event_factory: factory,
            global_config,
            shared_log: std::sync::Arc::new(recorder),
            lang_service: LanguageService::new(),
        };

        let mcp_event = MCPEvent {
            event_type: EventType::AgentOutput,
            content: "test output".into(),
            unix_epoch_timestamp: "2000000".into(),
            agent_notes: "notes".into(),
            project_lane: uuid::Uuid::nil().to_string(),
        };

        let result = aggregator.add_event(Parameters(mcp_event));
        assert_eq!(result, "success");

        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        assert_eq!(store_count.load(Ordering::SeqCst), 1);
    }
}
