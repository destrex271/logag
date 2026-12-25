use std::collections::HashMap;

use crate::shared_log::log::LogContent;
use crate::shared_log::user_embedding_model::SlimUserEmbeddingInput;
use crate::storage::traits::{StorageEngine, StorageEngineErrors};
use chrono::{DateTime, Utc};
use log::LevelFilter;
use sqlx::migrate::Migrator;
use sqlx::{Pool, Postgres, Row, pool::PoolConnection, postgres::PgPoolOptions};
use uuid::{Timestamp, Uuid};

const MAX_CONNECTIONS: u8 = 5;
static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

#[derive(Clone)]
pub struct PostgresStorage {
    connection_pool: Pool<Postgres>,
}

impl PostgresStorage {
    fn new(connection_string: String) -> Self {
        let connection_pool: Pool<Postgres> = match PgPoolOptions::new()
            .max_connections(MAX_CONNECTIONS as u32)
            .acquire_slow_level(LevelFilter::Error)
            .connect_lazy(connection_string.as_str())
        {
            Err(_) => panic!("unable to initialize connection pool for postgres memory backend"),
            Ok(pool) => pool,
        };

        PostgresStorage { connection_pool }
    }

    async fn run_migration(&self) -> Result<(), StorageEngineErrors> {
        match MIGRATOR.run(&self.connection_pool).await {
            Ok(_) => Ok(()),
            Err(err) => Err(StorageEngineErrors::UnableToExecuteMigrations(format!(
                "unable to execute migrations: {}",
                err
            ))),
        }
    }

    async fn acquire_connection(&self) -> Result<PoolConnection<Postgres>, StorageEngineErrors> {
        match self.connection_pool.acquire().await {
            Ok(conn) => Ok(conn),
            Err(err) => Err(StorageEngineErrors::UnableToAcquireConnection(format!(
                "unable to acquire connection from Postgres connection pool: {}",
                err
            ))),
        }
    }
}

#[async_trait::async_trait]
impl StorageEngine for PostgresStorage {
    async fn load_storage(config: crate::global_config::GlobalConfig) -> Self {
        let storage_engine = PostgresStorage::new(config.database_connection_string);

        match storage_engine.run_migration().await {
            Ok(_) => storage_engine,
            Err(err) => panic!("{}", err),
        }
    }

    async fn store_event(
        &self,
        event: &dyn crate::shared_log::traits::Event,
        project_lane: uuid::Uuid,
    ) -> Result<(), StorageEngineErrors> {
        let timestamp: isize = event.get_timestamp();
        let content: String = event.get_content();
        let event_type: String = event.get_event_type().to_string();
        let id: Uuid = event.get_id();

        let datetime: DateTime<Utc> = DateTime::from_timestamp(timestamp as i64, 0)
            .ok_or(StorageEngineErrors::InvalidTimestamp(timestamp))?;

        let mut connection = self.acquire_connection().await?;

        sqlx::query(
            r#"
            INSERT INTO LogEvent (id, content, timestamp, event_type, project_lane)
            VALUES ($1, $2, $3, $4, $5)
            "#,
        )
        .bind(id)
        .bind(content)
        .bind(datetime)
        .bind(event_type)
        .bind(project_lane)
        .execute(&mut *connection)
        .await
        .map_err(|e| StorageEngineErrors::DatabaseError(Box::new(e)))?;

        Ok(())
    }

    async fn store_user_input_embedding(
        &self,
        user_event_id: uuid::Uuid,
        embedding: &[f32],
        project_lane: uuid::Uuid,
    ) -> Result<(), StorageEngineErrors> {
        let mut connection = self.acquire_connection().await?;

        let embedding_str: String = format!(
            "[{}]",
            embedding
                .iter()
                .map(|v| v.to_string())
                .collect::<Vec<_>>()
                .join(",")
        );

        sqlx::query(
            "INSERT INTO UserInputEmbedding (user_event_id, embedding, project_lane) VALUES ($1, $2::vector, $3)",
        )
        .bind(user_event_id)
        .bind(&embedding_str)
        .bind(project_lane)
        .execute(&mut *connection)
        .await
        .map_err(|e| StorageEngineErrors::DatabaseError(Box::new(e)))?;

        Ok(())
    }

    async fn store_cached_agent_response(
        &self,
        log_event_id: uuid::Uuid,
        user_query_id: uuid::Uuid,
        project_lane: uuid::Uuid,
    ) -> Result<(), StorageEngineErrors> {
        let mut connection = self.acquire_connection().await?;

        sqlx::query(
            r#"
            INSERT INTO CachedAgentResponse (log_event_id, user_query_id, project_lane)
            VALUES ($1, $2, $3)
            "#,
        )
        .bind(log_event_id)
        .bind(user_query_id)
        .bind(project_lane)
        .execute(&mut *connection)
        .await
        .map_err(|e| StorageEngineErrors::DatabaseError(Box::new(e)))?;

        Ok(())
    }

    async fn get_similar_user_input_embedding(
        &self,
        embedding: Vec<f32>,
        project_lane: uuid::Uuid,
    ) -> Result<SlimUserEmbeddingInput, StorageEngineErrors> {
        let events = self
            .get_all_similar_user_input_embedding(embedding, project_lane)
            .await?;
        match events.last().cloned() {
            Some(result) => Ok(result),
            None => Err(StorageEngineErrors::NoDataForField(String::from(
                "No similar user embeddings found.",
            ))),
        }
    }

    async fn get_agent_output_for_user_input(
        &self,
        user_input_id: uuid::Uuid,
        project_lane: uuid::Uuid,
    ) -> Result<LogContent, StorageEngineErrors> {
        let query1 = sqlx::query(
            r#"
            SELECT log_event_id FROM CachedAgentResponse where user_query_id = $1 AND project_lane = $2;
            "#,
        )
        .bind(user_input_id)
        .bind(project_lane);

        let mut connection = self.acquire_connection().await?;
        let rows = query1
            .fetch_one(&mut *connection)
            .await
            .map_err(|error| StorageEngineErrors::DatabaseError(Box::new(error)))?;

        let event_id: uuid::Uuid;
        if let Ok(id) = rows.try_get("log_event_id") {
            event_id = id;
        } else {
            return Err(StorageEngineErrors::NoDataForField(format!(
                "No log event id found for user event id {}",
                user_input_id
            )));
        }

        let query2 = sqlx::query(
            r#"
            SELECT content FROM LogEvent WHERE id=$1 AND project_lane = $2
            "#,
        )
        .bind(event_id)
        .bind(project_lane);
        let row = query2
            .fetch_one(&mut *connection)
            .await
            .map_err(|err| StorageEngineErrors::DatabaseError(Box::new(err)))?;

        if let Ok(content) = row.try_get("content") {
            return Ok(LogContent::new(content));
        };

        Err(StorageEngineErrors::NoDataForField(format!(
            "no content found for agent event {}",
            event_id
        )))
    }

    async fn store_project_lane(
        &self,
        project_name: String,
        timestamp: String,
    ) -> Result<uuid::Uuid, StorageEngineErrors> {
        let mut connection = self.acquire_connection().await?;
        let seconds = timestamp.parse::<isize>().unwrap();
        let uuid = uuid::Uuid::new_v7(Timestamp::from_unix_time(seconds as u64, 0, 0, 0));
        sqlx::query(
            r#"
            INSERT INTO ProjectLane (id, name) VALUES ($1, $2)
            "#,
        )
        .bind(uuid)
        .bind(project_name)
        .execute(&mut *connection)
        .await
        .map_err(|err| StorageEngineErrors::DatabaseError(Box::new(err)))?;
        Ok(uuid)
    }

    async fn get_all_project_lanes(
        &self,
    ) -> Result<HashMap<uuid::Uuid, String>, StorageEngineErrors> {
        let mut connection = self.acquire_connection().await?;
        let mut lanes = HashMap::new();
        let rows = sqlx::query(
            r#"
            SELECT id, name FROM ProjectLane
            "#,
        )
        .fetch_all(&mut *connection)
        .await
        .map_err(|err| StorageEngineErrors::DatabaseError(Box::new(err)))?;
        for row in rows {
            lanes.insert(
                row.try_get("id")
                    .map_err(|err| StorageEngineErrors::DatabaseError(Box::new(err)))?,
                row.try_get("name")
                    .map_err(|err| StorageEngineErrors::DatabaseError(Box::new(err)))?,
            );
        }
        Ok(lanes)
    }
    async fn get_all_user_events_for_project_lane(
        &self,
        project_lane: uuid::Uuid,
    ) -> Result<Vec<(uuid::Uuid, String)>, StorageEngineErrors> {
        let mut connection = self.acquire_connection().await?;
        let mut user_events: Vec<(uuid::Uuid, String)> = Vec::new();
        let rows = sqlx::query(
            r#"
            SELECT id, content FROM LogEvent WHERE project_lane=$1
            "#,
        )
        .bind(project_lane)
        .fetch_all(&mut *connection)
        .await
        .map_err(|err| StorageEngineErrors::DatabaseError(Box::new(err)))?;

        for row in rows {
            let id = row
                .try_get("id")
                .map_err(|err| StorageEngineErrors::DatabaseError(Box::new(err)))?;
            let content = row
                .try_get("content")
                .map_err(|err| StorageEngineErrors::DatabaseError(Box::new(err)))?;
            let unit = (id, content);
            user_events.push(unit);
        }
        Ok(user_events)
    }

    async fn get_all_similar_user_input_embedding(
        &self,
        embedding: Vec<f32>,
        project_lane: uuid::Uuid,
    ) -> Result<Vec<SlimUserEmbeddingInput>, StorageEngineErrors> {
        let embedding_as_vec: String = format!(
            "[{}]",
            embedding
                .iter()
                .map(|v| v.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        );

        let query = sqlx::query(
            r#"
            WITH closest_matches AS (
                SELECT user_event_id FROM UserInputEmbedding WHERE project_lane = $2 ORDER BY embedding <=> $1::vector ASC LIMIT 1
            )
            SELECT * FROM closest_matches ORDER BY user_event_id DESC;
            "#,
        )
        .bind(&embedding_as_vec)
        .bind(project_lane);

        let mut connection = self.acquire_connection().await?;
        let rows = query
            .fetch_all(&mut *connection)
            .await
            .map_err(|error| StorageEngineErrors::DatabaseError(Box::new(error)))?;

        let input_reference: Vec<SlimUserEmbeddingInput> = rows
            .iter()
            .map(|row| {
                let user_event_id: uuid::Uuid = row.try_get("user_event_id").map_err(|_| {
                    StorageEngineErrors::NoDataForField(
                        "no user event id reference found".to_string(),
                    )
                })?;

                Ok(SlimUserEmbeddingInput { user_event_id })
            })
            .collect::<Result<Vec<SlimUserEmbeddingInput>, StorageEngineErrors>>()?
            .into_iter()
            .collect();
        Ok(input_reference)
    }

    async fn bulk_get_log_content(
        &self,
        ids: Vec<uuid::Uuid>,
    ) -> Result<Vec<(uuid::Uuid, LogContent)>, StorageEngineErrors> {
        let mut connection = self.acquire_connection().await?;
        let query = sqlx::query(
            r#"
            SELECT id, content FROM LogEvent WHERE id = ANY($1)
            "#,
        )
        .bind(ids);

        let rows = query
            .fetch_all(&mut *connection)
            .await
            .map_err(|err| StorageEngineErrors::DatabaseError(Box::new(err)))?;

        let iref = rows
            .iter()
            .map(|row| {
                let id: uuid::Uuid = row
                    .try_get("id")
                    .map_err(|_| StorageEngineErrors::NoDataForField("no id found".to_string()))?;
                let user_content: String = row.try_get("content").map_err(|_| {
                    StorageEngineErrors::NoDataForField("no data found".to_string())
                })?;
                Ok((
                    id,
                    LogContent {
                        content: user_content,
                    },
                ))
            })
            .collect::<Result<Vec<(uuid::Uuid, LogContent)>, StorageEngineErrors>>()?;
        Ok(iref)
    }

    async fn bulk_get_ai_content_ids(
        &self,
        ids: Vec<uuid::Uuid>,
    ) -> Result<Vec<uuid::Uuid>, StorageEngineErrors> {
        let mut connection = self.acquire_connection().await?;
        let query = sqlx::query(
            r#"
            SELECT log_event_id FROM CachedAgentResponse WHERE user_query_id = ANY($1)
            "#,
        )
        .bind(ids);

        let rows = query
            .fetch_all(&mut *connection)
            .await
            .map_err(|err| StorageEngineErrors::DatabaseError(Box::new(err)))?;

        let iref = rows
            .iter()
            .map(|row| {
                let id: uuid::Uuid = row.try_get("log_event_id").map_err(|_| {
                    StorageEngineErrors::NoDataForField("no ai event found".to_string())
                })?;
                Ok(id)
            })
            .collect::<Result<Vec<uuid::Uuid>, StorageEngineErrors>>()?
            .into_iter()
            .collect();

        Ok(iref)
    }

    async fn store_fact_user_question(
        &self,
        user_question: String,
        generated_on: String,
    ) -> Result<uuid::Uuid, StorageEngineErrors> {
        let seconds = generated_on.parse::<isize>().map_err(|_| {
            StorageEngineErrors::NoDataForField(format!("invalid timestamp: {}", generated_on))
        })?;
        let datetime = DateTime::from_timestamp(seconds as i64, 0)
            .ok_or(StorageEngineErrors::InvalidTimestamp(seconds))?
            .naive_utc();

        let mut connection = self.acquire_connection().await?;
        let row = sqlx::query(
            r#"
            INSERT INTO FactUserQuestion (user_question, generated_on)
            VALUES ($1, $2)
            RETURNING id
            "#,
        )
        .bind(user_question)
        .bind(datetime)
        .fetch_one(&mut *connection)
        .await
        .map_err(|err| StorageEngineErrors::DatabaseError(Box::new(err)))?;

        row.try_get("id").map_err(|_| {
            StorageEngineErrors::NoDataForField("no fact user question id found".to_string())
        })
    }

    async fn store_fact_agent_response(
        &self,
        agent_response: String,
        generated_on: String,
        user_event_id: uuid::Uuid,
    ) -> Result<(), StorageEngineErrors> {
        let seconds = generated_on.parse::<isize>().map_err(|_| {
            StorageEngineErrors::NoDataForField(format!("invalid timestamp: {}", generated_on))
        })?;
        let datetime = DateTime::from_timestamp(seconds as i64, 0)
            .ok_or(StorageEngineErrors::InvalidTimestamp(seconds))?
            .naive_utc();

        let mut connection = self.acquire_connection().await?;
        sqlx::query(
            r#"
            INSERT INTO FactAgentResponse (agent_response, generated_on, user_event_id)
            VALUES ($1, $2, $3)
            "#,
        )
        .bind(agent_response)
        .bind(datetime)
        .bind(user_event_id)
        .execute(&mut *connection)
        .await
        .map_err(|err| StorageEngineErrors::DatabaseError(Box::new(err)))?;

        Ok(())
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::shared_log::log::LogEvent;
    use crate::shared_log::traits::{Event, EventType};
    use testcontainers::core::{IntoContainerPort, WaitFor};
    use testcontainers::runners::AsyncRunner;
    use testcontainers::{ContainerAsync, GenericImage, ImageExt};

    async fn setup_postgres_container() -> (ContainerAsync<GenericImage>, String) {
        let container = GenericImage::new("pgvector/pgvector", "pg18")
            .with_exposed_port(5432.tcp())
            .with_wait_for(WaitFor::message_on_stdout(
                "database system is ready to accept connections",
            ))
            .with_env_var("POSTGRES_USER", "testuser")
            .with_env_var("POSTGRES_PASSWORD", "testpassword")
            .with_env_var("POSTGRES_DB", "testdatabase")
            .start()
            .await
            .expect("Failed to start Postgres container");

        let port = container
            .get_host_port_ipv4(5432.tcp())
            .await
            .expect("Failed to get host port");

        let connection_string =
            format!("postgres://testuser:testpassword@127.0.0.1:{port}/testdatabase");

        // Wait a moment for the pool to stabilize
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;

        (container, connection_string)
    }

    #[tokio::test]
    async fn test_postgres_storage_get_similar_user_input_embedding() {
        let (_container, conn_string) = setup_postgres_container().await;
        let storage = PostgresStorage::new(conn_string.clone());
        storage.run_migration().await.unwrap();

        let project_lane = uuid::Uuid::new_v4();
        let timestamp = "1000000".to_string();
        let user_event = LogEvent::new(
            EventType::UserInput,
            "test user input".to_string(),
            timestamp.clone(),
            project_lane,
        );

        storage
            .store_event(&user_event, project_lane)
            .await
            .unwrap();

        let embedding: Vec<f32> = (0..384).map(|i| i as f32 / 384.0).collect();
        let user_event_id = user_event.get_id();
        storage
            .store_user_input_embedding(user_event_id, &embedding, project_lane)
            .await
            .unwrap();

        let similar_embedding: Vec<f32> = (0..384).map(|i| (i as f32 + 0.5) / 384.0).collect();
        let result = storage
            .get_similar_user_input_embedding(similar_embedding, project_lane)
            .await
            .unwrap();

        assert_eq!(result.user_event_id, user_event_id);
    }

    #[tokio::test]
    async fn test_postgres_storage_get_agent_output_for_user_input() {
        let (_container, conn_string) = setup_postgres_container().await;
        let storage = PostgresStorage::new(conn_string.clone());
        storage.run_migration().await.unwrap();

        let project_lane = uuid::Uuid::new_v4();
        let user_timestamp = "1000000".to_string();
        let user_event = LogEvent::new(
            EventType::UserInput,
            "test user input".to_string(),
            user_timestamp.clone(),
            project_lane,
        );

        storage
            .store_event(&user_event, project_lane)
            .await
            .unwrap();
        let user_event_id = user_event.get_id();

        let agent_timestamp = "2000000".to_string();
        let agent_event = LogEvent::new(
            EventType::AgentOutput,
            "test agent output".to_string(),
            agent_timestamp.clone(),
            project_lane,
        );

        storage
            .store_event(&agent_event, project_lane)
            .await
            .unwrap();
        let agent_event_id = agent_event.get_id();

        storage
            .store_cached_agent_response(agent_event_id, user_event_id, project_lane)
            .await
            .unwrap();

        let log_content = storage
            .get_agent_output_for_user_input(user_event_id, project_lane)
            .await
            .unwrap();

        assert_eq!(log_content.get_content(), "test agent output");
    }

    #[tokio::test]
    async fn test_postgres_storage_get_all_project_lanes() {
        let n = 10;
        let (_container, conn_string) = setup_postgres_container().await;
        let storage = PostgresStorage::new(conn_string.clone());
        storage.run_migration().await.unwrap();

        // generate mock lanes.
        for i in 1..n {
            storage
                .store_project_lane(format!("lane_{}", i), "2000000".to_string())
                .await
                .unwrap();
        }

        let lanes = storage.get_all_project_lanes().await.unwrap();
        assert_eq!(lanes.len(), n);
    }

    #[tokio::test]
    async fn test_postgres_storage_bulk_get_log_content() {
        let (_container, conn_string) = setup_postgres_container().await;
        let storage = PostgresStorage::new(conn_string.clone());
        storage.run_migration().await.unwrap();

        let project_lane = uuid::Uuid::new_v4();

        let first_event = LogEvent::new(
            EventType::UserInput,
            "first content".to_string(),
            "1000000".to_string(),
            project_lane,
        );
        let second_event = LogEvent::new(
            EventType::UserInput,
            "second content".to_string(),
            "2000000".to_string(),
            project_lane,
        );
        let ignored_event = LogEvent::new(
            EventType::UserInput,
            "ignored content".to_string(),
            "3000000".to_string(),
            project_lane,
        );

        storage
            .store_event(&first_event, project_lane)
            .await
            .unwrap();
        storage
            .store_event(&second_event, project_lane)
            .await
            .unwrap();
        storage
            .store_event(&ignored_event, project_lane)
            .await
            .unwrap();

        let ids = vec![first_event.get_id(), second_event.get_id()];
        let contents = storage.bulk_get_log_content(ids).await.unwrap();

        assert_eq!(contents.len(), 2);
        let contents_by_id: HashMap<uuid::Uuid, String> = contents
            .into_iter()
            .map(|(id, content)| (id, content.get_content()))
            .collect();
        assert_eq!(
            contents_by_id.get(&first_event.get_id()),
            Some(&"first content".to_string())
        );
        assert_eq!(
            contents_by_id.get(&second_event.get_id()),
            Some(&"second content".to_string())
        );
        assert!(!contents_by_id.contains_key(&ignored_event.get_id()));
    }

    #[tokio::test]
    async fn test_postgres_storage_bulk_get_ai_content_ids() {
        let (_container, conn_string) = setup_postgres_container().await;
        let storage = PostgresStorage::new(conn_string.clone());
        storage.run_migration().await.unwrap();

        let project_lane = uuid::Uuid::new_v4();

        let first_user_event = LogEvent::new(
            EventType::UserInput,
            "first user input".to_string(),
            "1000000".to_string(),
            project_lane,
        );
        let first_agent_event = LogEvent::new(
            EventType::AgentOutput,
            "first agent output".to_string(),
            "2000000".to_string(),
            project_lane,
        );
        let second_user_event = LogEvent::new(
            EventType::UserInput,
            "second user input".to_string(),
            "3000000".to_string(),
            project_lane,
        );
        let second_agent_event = LogEvent::new(
            EventType::AgentOutput,
            "second agent output".to_string(),
            "4000000".to_string(),
            project_lane,
        );
        let ignored_user_event = LogEvent::new(
            EventType::UserInput,
            "ignored user input".to_string(),
            "5000000".to_string(),
            project_lane,
        );
        let ignored_agent_event = LogEvent::new(
            EventType::AgentOutput,
            "ignored agent output".to_string(),
            "6000000".to_string(),
            project_lane,
        );

        storage
            .store_event(&first_user_event, project_lane)
            .await
            .unwrap();
        storage
            .store_event(&first_agent_event, project_lane)
            .await
            .unwrap();
        storage
            .store_event(&second_user_event, project_lane)
            .await
            .unwrap();
        storage
            .store_event(&second_agent_event, project_lane)
            .await
            .unwrap();
        storage
            .store_event(&ignored_user_event, project_lane)
            .await
            .unwrap();
        storage
            .store_event(&ignored_agent_event, project_lane)
            .await
            .unwrap();

        storage
            .store_cached_agent_response(
                first_agent_event.get_id(),
                first_user_event.get_id(),
                project_lane,
            )
            .await
            .unwrap();
        storage
            .store_cached_agent_response(
                second_agent_event.get_id(),
                second_user_event.get_id(),
                project_lane,
            )
            .await
            .unwrap();
        storage
            .store_cached_agent_response(
                ignored_agent_event.get_id(),
                ignored_user_event.get_id(),
                project_lane,
            )
            .await
            .unwrap();

        let ids = vec![first_user_event.get_id(), second_user_event.get_id()];
        let ai_content_ids = storage.bulk_get_ai_content_ids(ids).await.unwrap();

        assert_eq!(ai_content_ids.len(), 2);
        let returned_ids: std::collections::HashSet<uuid::Uuid> =
            ai_content_ids.into_iter().collect();
        assert!(returned_ids.contains(&first_agent_event.get_id()));
        assert!(returned_ids.contains(&second_agent_event.get_id()));
        assert!(!returned_ids.contains(&ignored_agent_event.get_id()));
    }
}
