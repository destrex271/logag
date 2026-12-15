// Shared Pool limits the number of LLM workers we spawn.
// In an ideal world each request should have its own, but we want to limit it
// to a few workers dictated by the LLMWorker integration itself.

use crate::{
    global_config::GlobalConfig,
    llm::workers::{LLMWorker, LLMWorkerManager},
};
use tokio::sync::Mutex;

type Worker = Box<dyn LLMWorker>;

#[allow(dead_code)]
pub struct SharedPoolExecutor {
    store_worker: tokio::sync::mpsc::Sender<Worker>,
    issue_worker: Mutex<tokio::sync::mpsc::Receiver<Worker>>,
    global_config: GlobalConfig,
}

#[allow(dead_code)]
pub enum PoolErrors {
    UnableToReturnWorker(String),
    NoWorkersAvailable(String),
    UnableToStartPool(String),
}

#[allow(dead_code)]
impl SharedPoolExecutor {
    async fn new(pool_size: usize, global_config: GlobalConfig) -> SharedPoolExecutor {
        let worker_manager = LLMWorkerManager::new();
        let (store, release) = tokio::sync::mpsc::channel::<Worker>(pool_size);
        for _ in 0..pool_size {
            let worker = worker_manager.return_concrete_worker(
                global_config.llm_provider.clone(),
                global_config.model_indentifier.clone(),
            );
            let _ = store
                .send(worker)
                .await
                .map_err(|err| PoolErrors::UnableToStartPool(err.to_string()));
        }

        SharedPoolExecutor {
            store_worker: store,
            issue_worker: Mutex::new(release),
            global_config: global_config,
        }
    }

    async fn checkout_worker(&self) -> Result<Worker, PoolErrors> {
        match self.issue_worker.lock().await.recv().await {
            Some(worker) => Ok(worker),
            None => Err(PoolErrors::NoWorkersAvailable(format!(
                "No workers available yet"
            ))),
        }
    }

    async fn free_worker(&self, worker: Worker) -> Result<(), PoolErrors> {
        let _ = self
            .store_worker
            .send(worker)
            .await
            .map_err(|err| PoolErrors::UnableToReturnWorker(err.to_string()));
        Ok(())
    }
}
