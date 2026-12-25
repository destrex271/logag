use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::post;
use serde::Deserialize;

use crate::dreamer::service::{MemoryConsolidator, ProcessTier};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TriggerDreamsPayload {
    #[serde(alias = "projectLane")]
    pub project_id: String,
}

pub struct DreamerHTTPHandler {
    consolidator: Arc<MemoryConsolidator>,
}

impl DreamerHTTPHandler {
    pub fn new(consolidator: Arc<MemoryConsolidator>) -> Self {
        Self { consolidator }
    }

    pub fn router(self: Arc<Self>) -> axum::Router {
        axum::Router::new()
            .route(
                "/trigger_dreams",
                post(DreamerHTTPHandler::handle_trigger_dreams),
            )
            .with_state(self)
    }

    pub async fn handle_trigger_dreams(
        State(handler): State<Arc<DreamerHTTPHandler>>,
        body: String,
    ) -> Result<String, (StatusCode, String)> {
        let payload: TriggerDreamsPayload = serde_json::from_str(&body).map_err(|err| {
            (
                StatusCode::BAD_REQUEST,
                format!("Failed to parse body as TriggerDreamsPayload: {}", err),
            )
        })?;
        let project_id = uuid::Uuid::parse_str(&payload.project_id).map_err(|err| {
            (
                StatusCode::BAD_REQUEST,
                format!("Invalid project id: {}", err),
            )
        })?;

        handler
            .consolidator
            .trigger_dreams_for_project(vec![ProcessTier::Tier3], project_id)
            .await
            .map_err(|err| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    format!("Failed to trigger dreams: {}", err),
                )
            })?;

        Ok("Ok".to_string())
    }
}
