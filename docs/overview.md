Based on the code changes pushed in the past 24 hours, here are the updated and new documentation files under `docs/`.

---

### Added: `docs/dreamer/http_handler.md`

```markdown
# Dreamer HTTP Handler (`src/dreamer/http_handler.rs`)

The `DreamerHTTPHandler` provides HTTP REST endpoints for triggering memory consolidation routines ("dreams") across project lanes.

## Endpoints

### `POST /trigger_dreams`

Triggers memory consolidation for a specified project lane.

- **Request Body (JSON):**
  - `projectLane` (string, UUID): The target project lane ID to consolidate.
- **Responses:**
  - `200 OK`: `"Ok"` on successful consolidation execution.
  - `400 Bad Request`: When the payload fails to parse or `projectLane` is an invalid UUID format.
  - `500 Internal Server Error`: Returned when memory consolidation fails during execution.

## Components

### `TriggerDreamsPayload`
```rust
pub struct TriggerDreamsPayload {
    pub project_lane: String,
}
```
Deserializes camelCase JSON requests specifying the target project lane.

### `DreamerHTTPHandler`
Wraps an `Arc<MemoryConsolidator>` instance and provides routing:
- `DreamerHTTPHandler::new(consolidator: Arc<MemoryConsolidator>) -> Self`
- `router(self: Arc<Self>) -> axum::Router`: Sets up the `/trigger_dreams` POST route with handler state.
- `handle_trigger_dreams(State, body: String) -> Result<String, (StatusCode, String)>`: Parses the request, validates the lane UUID, and triggers consolidation at `ProcessTier::Tier3`.
```

---

### Updated: `docs/dreamer/overview.md`

```markdown
# Dreamer Module

The `dreamer` module handles background memory consolidation and synthesis ("dreaming") to extract facts and compress historic conversation events into long-term structured memory.

## Modules

- [`service.md`](./service.md): Core consolidation logic, prompting templates, and interactions with LLM workers and storage.
- [`http_handler.md`](./http_handler.md): HTTP interface exposing consolidation endpoints (e.g. `/trigger_dreams`).

## High-Level Flow

1. An external trigger hits `POST /trigger_dreams` with a `projectLane` identifier.
2. `DreamerHTTPHandler` dispatches the execution to `MemoryConsolidator::trigger_dreams_for_project`.
3. `MemoryConsolidator` queries user inputs from `AgentRecorder` grouped by semantic similarity and gathers corresponding agent response events.
4. Payload prompts are formatted against the consolidation tier instructions (e.g., `static/tier3_prompt.md`) and submitted to the configured `LLMWorker`.
5. The extracted fact pairs (user question and agent response) are persisted into storage via `store_fact_user_question` and `store_fact_agent_response`.
```

---

### Updated: `docs/dreamer/service.md`

```markdown
# Memory Consolidator Service (`src/dreamer/service.rs`)

The `service` module contains the domain logic for memory consolidation, orchestrating retrieval of past interactions, batching prompts for the LLM worker, and storing newly synthesized facts.

## Key Types

### `ProcessTier`
Specifies the consolidation tier. Currently supports:
- `ProcessTier::Tier3` (mapped to `<bin_root>/static/tier3_prompt.md`).

### `ConsolidationPayload` & `AgentPromptPayload`
Structure sent to construct the consolidation prompt for the LLM:
- `user_prompt`: Concatenated user prompts grouped by similarity.
- `agent_prompts`: Vector of `AgentPromptPayload` containing timestamps and content.

### `ConsolidatedResponse` & `ConsolidateResponseSlice`
Response format received from the LLM worker:
- `response`: List of slices containing extracted `user_prompt` and `agent_response` fact pairs.

### `ConsolidationError`
Enum capturing consolidation errors:
- `LLMFailure(LLMWorkerErrors)`
- `UnableToReadInstructions(String)`
- `UnableToGenerateConsolidationPayload(String)`
- `UnreadableInputPrompt(String)`
- `UnableToPraseFinalPrompt(String)`
- `UnableToParseConsolidationResponse(String)`
- `UnableToStoreFactUserQuestion(String)`
- `UnableToStoreFactAgentResponse(String)`
- `NotImplemented(String)`

## `MemoryConsolidator`

Main engine for consolidating log interactions.

### Methods

- `pub fn new(worker: Box<dyn LLMWorker>, global_config: &GlobalConfig) -> Self`
  Initializes the consolidator with an LLM worker, internal `AgentRecorder` initialized with the global configuration, and sets up tier-to-prompt file mappings.
- `pub async fn trigger_dreams_for_project(&self, expected_tiers: Vec<ProcessTier>, project_id: uuid::Uuid) -> Result<(), ConsolidationError>`
  - Retrieves all user events grouped by semantic similarity for the given project lane.
  - Fetches related AI responses for those user prompts.
  - Generates consolidation requests per tier, dispatches them to the LLM worker, and persists the extracted facts.
- `pub async fn store_consolidation_facts(&self, user_question: String, agent_response: String) -> Result<(), ConsolidationError>`
  Persists generated question-response facts into the configured storage backend under `FactUserQuestion` and `FactAgentResponse`.
- `fn send_memory_consolidation_request(&self, payload: LLMPayload) -> Result<ConsolidatedResponse, ConsolidationError>`
  Serializes the consolidation payload, executes the LLM request, and deserializes the worker's JSON response into `ConsolidatedResponse`.
```

---

### Updated: `docs/shared_log/traits.md`

```markdown
# Shared Log Traits (`src/shared_log/traits.rs`)

Defines interfaces for event logging and user prompt clustering across agents.

## Trait: `SharedLog`

```rust
pub trait SharedLog {
    fn record(&self, event: Box<dyn Event>) -> Result<(), SharedLogErrors>;
    fn retrieve(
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
```

### New Methods
- `find_all_user_events_grouped_by_similar_for_project`: Clusters user events in a project lane based on vector embedding similarity.
- `get_all_ai_prompts_for_user_prompt_ids`: Retrieves all agent response events related to a specified set of user event UUIDs.
```

---

### Updated: `docs/shared_log/agent_recorder.md`

```markdown
# Agent Recorder (`src/shared_log/agent_recorder.rs`)

Implements `SharedLog` to provide event ingestion, vector embeddings generation, and clustered event retrieval for agents.

## Key Methods & Updates

- `storage(&self) -> Option<&Box<dyn StorageEngine>>`: Internal accessor returning a reference to the active storage engine.
- `get_embeddings(&self, user_content: String) -> Result<Vec<f32>, SharedLogErrors>`: Helper to generate embeddings using the initialized embedding model.
- `find_all_user_events_grouped_by_similar_for_project(&self, project_lane: uuid::Uuid) -> Result<Vec<Vec<(uuid::Uuid, String)>>, SharedLogErrors>`:
  Fetches all user events for a project lane, computes embeddings, finds similar user entries using storage vector similarity search, and deduplicates and groups the results into sets of similar prompts.
- `get_all_ai_prompts_for_user_prompt_ids(&self, user_event_ids: Vec<uuid::Uuid>) -> Result<Vec<LogEvent>, SharedLogErrors>`:
  Retrieves AI content UUIDs mapped to user prompt IDs through cached responses and loads their contents into `LogEvent` instances.
```

---

### Updated: `docs/storage/traits.md`

```markdown
# Storage Engine Traits (`src/storage/traits.rs`)

Defines abstraction for persistence engines handling raw event logging, vector embedding references, and consolidated facts.

## Updated Methods on `StorageEngine`

```rust
pub trait StorageEngine: Send + Sync + 'static {
    // ... existing storage methods ...

    async fn get_all_user_events_for_project_lane(
        &self,
        project_lane: uuid::Uuid,
    ) -> Result<Vec<(uuid::Uuid, String)>, StorageEngineErrors>;

    async fn get_all_similar_user_input_embedding(
        &self,
        embedding: Vec<f32>,
        project_lane: uuid::Uuid,
    ) -> Result<Vec<SlimUserEmbeddingInput>, StorageEngineErrors>;

    async fn bulk_get_log_content(
        &self,
        ids: Vec<uuid::Uuid>,
    ) -> Result<Vec<(uuid::Uuid, LogContent)>, StorageEngineErrors>;

    async fn bulk_get_ai_content_ids(
        &self,
        ids: Vec<uuid::Uuid>,
    ) -> Result<Vec<uuid::Uuid>, StorageEngineErrors>;

    async fn store_fact_user_question(
        &self,
        user_question: String,
        generated_on: String,
    ) -> Result<uuid::Uuid, StorageEngineErrors>;

    async fn store_fact_agent_response(
        &self,
        agent_response: String,
        generated_on: String,
        user_event_id: uuid::Uuid,
    ) -> Result<(), StorageEngineErrors>;
}
```
```

---

### Updated: `docs/storage/postgres.md`

```markdown
# Postgres Storage Backend (`src/storage/postgres.rs`)

Implements `StorageEngine` targeting PostgreSQL with `pgvector` support.

## Newly Implemented Operations

- `get_all_user_events_for_project_lane`: Queries `LogEvent` for `(id, content)` matching a given `project_lane`.
- `get_all_similar_user_input_embedding`: Uses `UserInputEmbedding` cosine distance (`<=>`) ordering to fetch matching `SlimUserEmbeddingInput` records.
- `bulk_get_log_content`: Queries `LogEvent` by `id = ANY($1)` and maps results to `LogContent`.
- `bulk_get_ai_content_ids`: Queries `CachedAgentResponse` for `log_event_id` where `user_query_id = ANY($1)`.
- `store_fact_user_question`: Inserts a generated user question into `FactUserQuestion` with a parsed UTC timestamp and returns the generated UUID.
- `store_fact_agent_response`: Inserts an agent response into `FactAgentResponse` linking to the corresponding `user_event_id` and timestamp.
```
