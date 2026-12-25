use std::collections::HashSet;

use crate::embeddings::fastembed::FastEmbeddingService;
use crate::embeddings::traits::EmbeddingsService;
use crate::global_config::GlobalConfig;
use crate::shared_log::errors::SharedLogErrors;
use crate::shared_log::log::{LogContent, LogEvent};
use crate::shared_log::traits::{Event, SharedLog};
use crate::shared_log::user_embedding_model::SlimUserEmbeddingInput;
use crate::storage::traits::{StorageBackendProvider, StorageEngine, StorageEngineErrors};
use tokio::runtime::Handle;
use tokio::sync::OnceCell;

pub struct AgentRecorder {
    storage: std::sync::Arc<OnceCell<Box<dyn StorageEngine>>>,
    embedding_model: std::sync::Arc<OnceCell<std::sync::Mutex<Box<dyn EmbeddingsService>>>>,
}

impl AgentRecorder {
    pub fn new() -> Self {
        AgentRecorder {
            storage: std::sync::Arc::new(OnceCell::new()),
            embedding_model: std::sync::Arc::new(OnceCell::new()),
        }
    }

    pub fn initialize(&self, config: GlobalConfig) {
        // TODO(destrex271): Find a better way to do this.
        let storage = self.storage.clone();
        tokio::spawn(async move {
            let engine = StorageBackendProvider::get_storage_backend(config).await;
            let _ = storage.set(engine);
        });

        let model = FastEmbeddingService::new().unwrap();
        let _ = self
            .embedding_model
            .set(std::sync::Mutex::new(Box::new(model)));
    }

    pub(crate) fn storage(&self) -> Option<&Box<dyn StorageEngine>> {
        self.storage.get()
    }

    fn get_embeddings(&self, user_content: String) -> Result<Vec<f32>, SharedLogErrors> {
        let embeddings: Option<Vec<f32>> = self.embedding_model.get().and_then(|model| {
            model.lock().ok().and_then(|mut m| {
                m.generate_embeddings(vec![user_content.clone()])
                    .ok()
                    .and_then(|v| v.into_iter().next())
            })
        });

        match embeddings {
            Some(data) => {
                return Ok(data);
            }
            None => {
                return Err(SharedLogErrors::UnableToGenerateEmbeddings(format!(
                    "Unable to generate vector embeddings for {}",
                    user_content.clone()
                )));
            }
        };
    }
}

impl SharedLog for AgentRecorder {
    fn append_event(&self, event: Box<dyn Event>, project_lane: uuid::Uuid) -> uuid::Uuid {
        let id: uuid::Uuid = event.get_id();

        tracing::info!(
            content = %event.get_content(),
            event_type = %event.get_event_type(),
            id = %event.get_id(),
            project_lane = %project_lane,
            "appended standalone event to log"
        );

        let storage = self.storage.clone();
        let handle = tokio::spawn(async move {
            if let Some(engine) = storage.get()
                && let Err(err) = engine.store_event(event.as_ref(), project_lane).await
            {
                tracing::error!("unable to store event: {:?}", err);
            }
        });
        tokio::task::block_in_place(|| {
            tokio::runtime::Handle::current().block_on(handle).unwrap();
        });

        tracing::info!("appeneded event");
        id
    }

    fn append_event_pair(
        &self,
        user_input: Box<dyn Event>,
        agent_output: Box<dyn Event>,
        project_lane: uuid::Uuid,
    ) {
        // TODO(update method to return errors).

        let user_content = user_input.get_content().clone();
        let user_event_id = self.append_event(user_input, project_lane);
        let agent_event_id = self.append_event(agent_output, project_lane);

        // Generate Embeddings for user.
        tracing::info_span!("generating_embeddings");
        let embeddings: Option<Vec<f32>> = self.embedding_model.get().and_then(|model| {
            model.lock().ok().and_then(|mut m| {
                m.generate_embeddings(vec![user_content])
                    .ok()
                    .and_then(|v| v.into_iter().next())
            })
        });
        tracing::info_span!("generated embeddings");

        let storage = self.storage.clone();
        tokio::spawn(async move {
            tracing::info!("inserting user embeddings for event id: {}", user_event_id);
            // Store embeddings.
            if let Some(engine) = storage.get() {
                if let Err(err) = engine
                    .store_user_input_embedding(user_event_id, &embeddings.unwrap(), project_lane)
                    .await
                {
                    tracing::error!("unable to store user input embedding: {:?}", err);
                }
            } else {
                tracing::error!("unable to use storage engine.");
                return;
            }

            tracing::info!("inserted user embeddings for event id: {}", user_event_id);

            // Store agent response.
            tracing::info!(
                "inserting agent output cache for event id: {} for user query {}",
                agent_event_id,
                user_event_id
            );
            if let Some(engine) = storage.get()
                && let Err(err) = engine
                    .store_cached_agent_response(agent_event_id, user_event_id, project_lane)
                    .await
            {
                tracing::error!("unable to store cached agent response: {:?}", err);
            }
            tracing::info!("inserted agent output.")
        });
    }

    fn find_similar_user_event(
        &self,
        user_content: String,
        project_lane: uuid::Uuid,
    ) -> Result<SlimUserEmbeddingInput, SharedLogErrors> {
        // Generate embedding.
        let embeddings_data = self.get_embeddings(user_content)?;

        let storage = self.storage.clone();
        let engine = storage.get().unwrap();
        let handle = Handle::current();
        let result: Result<SlimUserEmbeddingInput, StorageEngineErrors> =
            tokio::task::block_in_place(|| {
                handle.block_on(
                    engine.get_similar_user_input_embedding(embeddings_data, project_lane),
                )
            });

        match result {
            Ok(response) => Ok(response),
            Err(err) => Err(SharedLogErrors::UnexpectedStorageLevelError(err)),
        }
    }

    fn fetch_ai_response_for_user_event(
        &self,
        user_input_id: uuid::Uuid,
        project_lane: uuid::Uuid,
    ) -> Result<LogContent, SharedLogErrors> {
        let storage = self.storage.clone();
        let engine = storage.get().unwrap();
        let handle = Handle::current();
        let result: Result<LogContent, StorageEngineErrors> = tokio::task::block_in_place(|| {
            handle.block_on(engine.get_agent_output_for_user_input(user_input_id, project_lane))
        });

        match result {
            Ok(response) => Ok(response),
            Err(err) => Err(SharedLogErrors::NoMatchingEntry(format!(
                "No agent response found: {}",
                err
            ))),
        }
    }

    fn find_all_user_events_grouped_by_similar_for_project(
        &self,
        project_lane: uuid::Uuid,
    ) -> Result<Vec<Vec<(uuid::Uuid, String)>>, SharedLogErrors> {
        let storage = self.storage.clone();
        let engine = storage.get().unwrap();
        let handle = Handle::current();
        let result: Result<Vec<(uuid::Uuid, String)>, StorageEngineErrors> =
            tokio::task::block_in_place(|| {
                handle.block_on(engine.get_all_user_events_for_project_lane(project_lane))
            });

        let events = result.map_err(SharedLogErrors::UnexpectedStorageLevelError)?;
        let mut grouped_events: Vec<Vec<(uuid::Uuid, String)>> = Vec::new();
        let mut already_read_events: HashSet<uuid::Uuid> = HashSet::new();

        for (event_id, content) in events {
            if already_read_events.contains(&event_id) {
                continue;
            }
            already_read_events.insert(event_id);

            let embedding = self.get_embeddings(content)?;
            let similar_events: Vec<SlimUserEmbeddingInput> = tokio::task::block_in_place(|| {
                handle
                    .block_on(engine.get_all_similar_user_input_embedding(embedding, project_lane))
            })
            .map_err(SharedLogErrors::UnexpectedStorageLevelError)?;

            let mut ids: Vec<uuid::Uuid> = vec![event_id];
            for similar_event in similar_events {
                if already_read_events.insert(similar_event.user_event_id) {
                    ids.push(similar_event.user_event_id);
                }
            }

            let contents =
                tokio::task::block_in_place(|| handle.block_on(engine.bulk_get_log_content(ids)))
                    .map_err(SharedLogErrors::UnexpectedStorageLevelError)?;

            grouped_events.push(
                contents
                    .into_iter()
                    .map(|(id, log_content)| (id, log_content.get_content()))
                    .collect(),
            );
        }

        Ok(grouped_events)
    }

    fn get_all_ai_prompts_for_user_prompt_ids(
        &self,
        user_event_ids: Vec<uuid::Uuid>,
    ) -> Result<Vec<LogEvent>, SharedLogErrors> {
        let storage = self.storage.clone();
        let engine = storage.get().ok_or_else(|| {
            SharedLogErrors::UnexpectedStorageLevelError(StorageEngineErrors::NoDataForField(
                "storage engine is not initialized".to_string(),
            ))
        })?;
        let handle = Handle::current();

        let ai_content_ids: Vec<uuid::Uuid> = tokio::task::block_in_place(|| {
            handle.block_on(engine.bulk_get_ai_content_ids(user_event_ids))
        })
        .map_err(SharedLogErrors::UnexpectedStorageLevelError)?;

        let ai_contents = tokio::task::block_in_place(|| {
            handle.block_on(engine.bulk_get_log_content(ai_content_ids))
        })
        .map_err(SharedLogErrors::UnexpectedStorageLevelError)?;

        Ok(ai_contents
            .into_iter()
            .map(|(id, content)| LogEvent::from_stored_content(id, content))
            .collect())
    }
}

#[cfg(test)]
impl AgentRecorder {
    pub(crate) fn new_with_storage(engine: Box<dyn StorageEngine>) -> Self {
        let storage = std::sync::Arc::new(tokio::sync::OnceCell::new());
        let _ = storage.set(engine);
        let model_cell = std::sync::Arc::new(tokio::sync::OnceCell::new());
        let _ = model_cell.set(std::sync::Mutex::new(
            Box::new(FastEmbeddingService::new().unwrap()) as Box<dyn EmbeddingsService>,
        ));
        AgentRecorder {
            storage,
            embedding_model: model_cell,
        }
    }
}

#[cfg(test)]
pub(crate) mod test_utils {
    use super::*;
    use crate::shared_log::traits::Event;
    use crate::storage::traits::StorageEngineErrors;
    use async_trait::async_trait;
    use std::sync::atomic::{AtomicUsize, Ordering};

    pub(crate) struct MockStorageEngine {
        pub(crate) store_count: std::sync::Arc<AtomicUsize>,
    }

    #[async_trait]
    impl StorageEngine for MockStorageEngine {
        async fn load_storage(_config: crate::global_config::GlobalConfig) -> Self {
            MockStorageEngine {
                store_count: std::sync::Arc::new(AtomicUsize::new(0)),
            }
        }

        async fn store_event(
            &self,
            _event: &dyn Event,
            _project_lane: uuid::Uuid,
        ) -> Result<(), StorageEngineErrors> {
            self.store_count.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }

        async fn store_user_input_embedding(
            &self,
            _user_event_id: uuid::Uuid,
            _embedding: &[f32],
            _project_lane: uuid::Uuid,
        ) -> Result<(), StorageEngineErrors> {
            Ok(())
        }

        async fn store_cached_agent_response(
            &self,
            _log_event_id: uuid::Uuid,
            _user_query_id: uuid::Uuid,
            _project_lane: uuid::Uuid,
        ) -> Result<(), StorageEngineErrors> {
            Ok(())
        }

        async fn get_similar_user_input_embedding(
            &self,
            _embedding: Vec<f32>,
            _project_lane: uuid::Uuid,
        ) -> Result<SlimUserEmbeddingInput, StorageEngineErrors> {
            Err(StorageEngineErrors::NoDataForField("mock: no data".into()))
        }

        async fn get_agent_output_for_user_input(
            &self,
            _user_input_id: uuid::Uuid,
            _project_lane: uuid::Uuid,
        ) -> Result<LogContent, StorageEngineErrors> {
            Err(StorageEngineErrors::NoDataForField("mock: no data".into()))
        }

        async fn store_project_lane(
            &self,
            _project_name: String,
            _timestamp: String,
        ) -> Result<uuid::Uuid, StorageEngineErrors> {
            Ok(uuid::Uuid::nil())
        }

        async fn get_all_project_lanes(
            &self,
        ) -> Result<std::collections::HashMap<uuid::Uuid, String>, StorageEngineErrors> {
            Ok(std::collections::HashMap::new())
        }

        async fn get_all_user_events_for_project_lane(
            &self,
            _project_lane: uuid::Uuid,
        ) -> Result<Vec<(uuid::Uuid, String)>, StorageEngineErrors> {
            Ok(Vec::new())
        }

        async fn get_all_similar_user_input_embedding(
            &self,
            _embedding: Vec<f32>,
            _project_lane: uuid::Uuid,
        ) -> Result<Vec<SlimUserEmbeddingInput>, StorageEngineErrors> {
            Ok(Vec::new())
        }

        async fn bulk_get_log_content(
            &self,
            _ids: Vec<uuid::Uuid>,
        ) -> Result<Vec<(uuid::Uuid, LogContent)>, StorageEngineErrors> {
            Ok(Vec::new())
        }

        async fn bulk_get_ai_content_ids(
            &self,
            _ids: Vec<uuid::Uuid>,
        ) -> Result<Vec<uuid::Uuid>, StorageEngineErrors> {
            Ok(Vec::new())
        }

        async fn store_fact_user_question(
            &self,
            _user_question: String,
            _generated_on: String,
        ) -> Result<uuid::Uuid, StorageEngineErrors> {
            Ok(uuid::Uuid::nil())
        }

        async fn store_fact_agent_response(
            &self,
            _agent_response: String,
            _generated_on: String,
            _user_event_id: uuid::Uuid,
        ) -> Result<(), StorageEngineErrors> {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_utils::MockStorageEngine;
    use super::*;
    use crate::shared_log::traits::{EventFactory, EventType};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use uuid;

    #[test]
    fn test_agent_recorder_new_creates_empty_storage() {
        let recorder = AgentRecorder::new();
        assert!(recorder.storage.get().is_none());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_agent_recorder_append_event_no_storage() {
        let recorder = AgentRecorder::new();
        let event = EventFactory::new().create_log_event(
            "test".into(),
            "1000000".into(),
            EventType::UserInput,
            uuid::Uuid::nil(),
        );
        recorder.append_event(event, uuid::Uuid::nil());
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_agent_recorder_append_event_with_storage() {
        let store_count = std::sync::Arc::new(AtomicUsize::new(0));
        let engine = Box::new(MockStorageEngine {
            store_count: store_count.clone(),
        });
        let recorder = AgentRecorder::new_with_storage(engine);

        let event = EventFactory::new().create_log_event(
            "test".into(),
            "1000000".into(),
            EventType::UserInput,
            uuid::Uuid::nil(),
        );
        recorder.append_event(event, uuid::Uuid::nil());

        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        assert_eq!(store_count.load(Ordering::SeqCst), 1);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_agent_recorder_append_event_multiple() {
        let store_count = std::sync::Arc::new(AtomicUsize::new(0));
        let engine = Box::new(MockStorageEngine {
            store_count: store_count.clone(),
        });
        let recorder = AgentRecorder::new_with_storage(engine);

        for i in 0..5 {
            let event = EventFactory::new().create_log_event(
                format!("event-{}", i),
                format!("{}", 1000000 + i),
                EventType::UserInput,
                uuid::Uuid::nil(),
            );
            recorder.append_event(event, uuid::Uuid::nil());
        }

        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        assert_eq!(store_count.load(Ordering::SeqCst), 5);
    }
}
