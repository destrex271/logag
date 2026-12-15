Based on the commits pushed in the past 24 hours, here are the documentation updates corresponding to the changes in `src/`.

---

### `docs/global_config.md`

```markdown
# Global Configuration

The `global_config` module defines the centralized configuration settings for the application.

## Configuration Structure

### `GlobalConfig`

| Field | Type | Description |
| :--- | :--- | :--- |
| `storage_backend` | `StorageBackend` | The storage backend implementation (e.g., Postgres). |
| `database_connection_string` | `String` | Database connection URI string. |
| `llm_provider` | `LLMProvider` | The selected LLM provider backend (`Cloudflare`, `Dummy`). |
| `model_indentifier` | `String` | Identifier name/path of the target LLM model. |

## Constants

- `CONFIG_PATH`: Default path for configuration files (`config/`).
```

---

### `docs/llm/overview.md`

```markdown
# LLM Module Overview

The `llm` module provides integrations, worker abstractions, and execution pooling for interacting with Large Language Models.

## Module Structure

- **`workers` (`docs/llm/workers.md`)**: Defines the `LLMWorker` trait, worker management (`LLMWorkerManager`), response structures, and supported provider types (`LLMProvider`).
- **`executor` (`docs/llm/executor.md`)**: Manages concurrency and worker lifecycle via the `SharedPoolExecutor`.
- **`cloudflare` (`docs/llm/cloudflare.md`)**: Cloudflare Workers AI integration backend.
```

---

### `docs/llm/executor.md`

```markdown
# Shared Pool Executor (`src/llm/executor.rs`)

The `executor` module manages worker resource pooling to limit concurrent LLM worker instances to a bounded pool size.

## Structs

### `SharedPoolExecutor`

A thread-safe worker pool leveraging Tokio MPSC channels to checkout and check in worker instances.

#### Fields
- `store_worker: tokio::sync::mpsc::Sender<Worker>`: Sender channel used to return workers back to the pool.
- `issue_worker: Mutex<tokio::sync::mpsc::Receiver<Worker>>`: Mutex-guarded receiver used to dispense available workers.
- `global_config: GlobalConfig`: Application global configuration.

#### Methods
- `async fn new(pool_size: usize, global_config: GlobalConfig) -> SharedPoolExecutor`: Initializes the worker pool by creating `pool_size` concrete workers through `LLMWorkerManager` configured with `llm_provider` and `model_indentifier`.
- `async fn checkout_worker(&self) -> Result<Worker, PoolErrors>`: Acquires an available worker from the pool.
- `async fn free_worker(&self, worker: Worker) -> Result<(), PoolErrors>`: Returns a previously checked-out worker back into the pool.

## Types & Errors

### `Worker`
- Type alias: `Box<dyn LLMWorker>`

### `PoolErrors`
- `UnableToReturnWorker(String)`: Failed to return a worker back to the pool channel.
- `NoWorkersAvailable(String)`: Worker checkout failed or the channel closed.
- `UnableToStartPool(String)`: Failed to enqueue workers during pool initialization.
```

---

### `docs/llm/workers.md`

```markdown
# LLM Workers (`src/llm/workers.rs`)

The `workers` module defines interfaces and common types for LLM provider implementations.

## Enums

### `LLMProvider`

Represents supported LLM backend providers:
- `Cloudflare`: Cloudflare Workers AI backend.
- `Dummy`: Mock provider for testing and development.

### `LLMWorkerErrors`

- `ProviderError(String)`: Error returned by the underlying LLM provider.

## Structs

### `LLMResponse`

Represents a completed response from an LLM invocation.

- `raw_response: String`: Raw text output from the model.
- `new_user_prompts: Option<Vec<String>>`: Optional follow-up prompts generated.
```
