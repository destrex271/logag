Based on the changes across the commits, the memory consolidation logic (`MemoryConsolidator` and associated structs/enums) has been refactored out of `src/llm/workers.rs` and moved into a new multi-file module `dreamer` (`src/dreamer/mod.rs` and `src/dreamer/service.rs`).

Below are the updated and newly created documentation files under `docs/`.

---

### `docs/dreamer/overview.md`
```markdown
# Dreamer Module

## Overview
The `dreamer` module is responsible for background memory processing, prompt consolidation, and managing consolidation pipelines across different processing tiers.

## Module Structure
- **`service.rs`**: Implements the `MemoryConsolidator` service, associated data structures, and consolidation error handling logic using underlying LLM workers.
```

---

### `docs/dreamer/service.md`
```markdown
# Dreamer Service (`dreamer::service`)

## Overview
The `service` module handles memory consolidation workflows by formatting prompt payloads, loading tier-based instruction templates, and dispatching consolidation requests to LLM workers.

## Types

### `MemoryConsolidator`
Main service struct responsible for orchestrating memory consolidation.

- **Fields**:
  - `worker: Box<dyn LLMWorker>`: The LLM worker instance handling LLM request execution.
  - `tier_to_file_map: HashMap<ProcessTier, String>`: Map linking processing tiers to system instruction files.

- **Methods**:
  - `new(worker: Box<dyn LLMWorker>, global_config: &GlobalConfig) -> Self`: Initializes the consolidator and registers instruction file paths (e.g., mapping `ProcessTier::Tier3` to `static/tier3_prompt.md`).
  - `read_base_instruction_file(&self, tier_level: &ProcessTier) -> Result<String, ConsolidationError>`: Reads the static system instruction markdown file for a given tier.
  - `create_memory_consolidation_request(&self, tier_level: &ProcessTier, consolidation_request: ConsolidationPayload) -> Result<LLMPayload, ConsolidationError>`: Combines base instructions and serialized consolidation payload into an `LLMPayload`.
  - `async send_memory_consolidation_request(&self, payload: LLMPayload) -> Result<ConsolidatedResponse, ConsolidationError>`: Serializes the payload and sends it via the configured `LLMWorker`.

### `ProcessTier`
Enum representing consolidation processing tiers:
- `Tier3`

### `ConsolidationPayload` & Prompt Payloads
- **`AgentPromptPayload`**: Captures agent prompt metadata (`timestamp: usize`, `content: String`).
- **`ConsolidationPayload`**: Combines `user_prompt` with `agent_prompts: AgentPromptPayload`.
- **`LLMPayload`**: Formats the final request with `system_prompt` and `user_prompt`.

### Responses
- **`ConsolidatedResponse`**: Contains a list of `ConsolidateResponseSlice` structs (`user_prompt` and `agent_response`).

### `ConsolidationError`
Error enum covering failure states during memory consolidation:
- `LLMFailure(LLMWorkerErrors)`
- `UnableToReadInstructions(String)`
- `UnreadableInputPrompt(String)`
- `UnableToPraseFinalPrompt(String)`
- `NotImplemented(String)`
```

---

### `docs/llm/workers.md`
```markdown
# LLM Workers (`llm::workers`)

## Overview
Defines core traits and response types for interacting with LLM providers.

> **Note**: Memory consolidation logic previously residing in this module (`MemoryConsolidator`, `ConsolidationError`, etc.) has been moved to `crate::dreamer::service`.

## Interfaces

### `LLMWorker` Trait
Async trait for provider implementations:
```rust
#[async_trait::async_trait]
pub trait LLMWorker: Send + Sync {
    async fn send_request(&self, body: String) -> Result<LLMResponse, LLMWorkerErrors>;
}
```

## Types
- **`LLMResponse`**: Encapsulates raw string response content from the provider.
- **`LLMWorkerErrors`**: Enum representing errors occurring during LLM request handling:
  - `ProviderError(String)`
```
