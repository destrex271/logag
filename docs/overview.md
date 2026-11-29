Based on the commits pushed in the past 24 hours, here are the documentation updates for the affected components in the `docs` directory.

---

### `docs/global_config.md`

```markdown
# Global Config

The `global_config` module handles loading, parsing, and exposing application-wide configuration settings.

## Methods

### `GlobalConfig::load(config_path: &str) -> Self`
Loads and parses configuration data from a given file path. Panics if the file cannot be read or parsed.

### `GlobalConfig::fetch_bin_root(&self) -> String`
Returns the parent directory path of the currently executing binary as a `String`. Used for locating runtime assets and static instruction templates relative to the application binary.
```

---

### `docs/llm/overview.md`

```markdown
# LLM Module Overview

The `llm` module provides abstractions and provider implementations for interfacing with Large Language Models and executing hierarchical memory consolidation workflows.

## Submodules

- **`workers`**: Defines the core `LLMWorker` trait, memory consolidation orchestration (`MemoryConsolidator`), tiered processing representations (`ProcessTier`), and prompt/response data models.
- **`cloudflare`**: Cloudflare Workers AI integration implementing the asynchronous `LLMWorker` interface.

## Architecture

Memory processing is organized around consolidation tiers (e.g., `ProcessTier::Tier3`). The `MemoryConsolidator` pairs an `LLMWorker` provider backend with static instruction templates located in the application's binary directory to assemble and dispatch structured memory consolidation requests.
```

---

### `docs/llm/workers.md`

```markdown
# LLM Workers (`llm/workers.rs`)

The `workers` module defines the base contract for LLM communication and provides the `MemoryConsolidator` pipeline for multi-tiered memory consolidation.

## Interfaces & Traits

### `LLMWorker`

An asynchronous trait required to be implemented by all LLM backend providers:

```rust
#[async_trait::async_trait]
pub trait LLMWorker: Send + Sync {
    async fn send_request(&self, body: String) -> Result<LLMResponse, LLMWorkerErrors>;
}
```

## Data Types

### `LLMResponse`
Wraps raw provider output and optional parsed responses:
- `raw_response: String`: Raw response received from the model provider.
- `new_user_prompts: Option<Vec<String>>`: Optional extracted prompt variants.
- `consolidated_ai_response: Option<String>`: Optional processed AI output.

### `ProcessTier`
Defines the memory processing tier:
- `Tier3`: Processing tier associated with `static/tier3_prompt.md`.

### Payload Models
- `AgentPromptPayload`: Holds `timestamp: usize` and `content: String`.
- `ConsolidationPayload`: Bundles the `user_prompt` with the associated `agent_prompts: AgentPromptPayload`.
- `LLMPayload`: Ready-to-send payload with `system_prompt` and serialized `user_prompt`.
- `ConsolidatedResponse` / `ConsolidateResponseSlice`: Structured representation of consolidated prompts and agent responses.

### Error Handling
- `LLMWorkerErrors::ProviderError(String)`: Errors emitted during provider transport or execution.
- `ConsolidationError`: Errors encountered during prompt resolution or consolidation parsing:
  - `LLMFailure(LLMWorkerErrors)`
  - `UnableToReadInstructions(String)`
  - `UnreadableInputPrompt(String)`
  - `UnableToPraseFinalPrompt(String)`
  - `NotImplemented(String)`

## Components

### `MemoryConsolidator`

Orchestrates prompt assembly and execution for memory consolidation across different tiers.

#### Methods
- `new(worker: Box<dyn LLMWorker>, global_config: &GlobalConfig) -> Self`: Initializes the consolidator and registers tier template paths mapped via `global_config.fetch_bin_root()`.
- `read_base_instruction_file(&self, tier_level: &ProcessTier) -> Result<String, ConsolidationError>`: Reads the markdown instruction template associated with the specified tier.
- `create_memory_consolidation_request(&self, tier_level: &ProcessTier, consolidation_request: ConsolidationPayload) -> Result<LLMPayload, ConsolidationError>`: Assembles base instructions and serialized consolidation inputs into an `LLMPayload`.
- `async send_memory_consolidation_request(&self, payload: LLMPayload) -> Result<ConsolidatedResponse, ConsolidationError>`: Sends the consolidated prompt to the worker backend.
```

---

### `docs/llm/cloudflare.md`

```markdown
# Cloudflare Worker AI Client (`llm/cloudflare.rs`)

Client implementation for interacting with Cloudflare Workers AI.

## Implementation Details

`CloudflareWorker` implements the `LLMWorker` trait using `async_trait`:

- **`send_request(&self, body: String) -> Result<LLMResponse, LLMWorkerErrors>`**: 
  - Wraps the incoming prompt into a `CFWorkerAIRequest` JSON object.
  - Dispatches an asynchronous POST request using `reqwest::Client` with Bearer authentication to the Cloudflare Workers AI REST endpoint.
  - Deserializes the Cloudflare response into `CFResponse` and returns an `LLMResponse` containing the text result.
```
