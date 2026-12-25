use clap::Parser;
use logag::dreamer::http_handler::DreamerHTTPHandler;
use logag::dreamer::service::MemoryConsolidator;
use logag::event_aggregator::EventAggregator;
use logag::global_config::GlobalConfig;
use logag::llm::workers::LLMWorkerManager;
use logag::observability::Observability;
use logag::project_management::ProjectManagementService;
use logag::recorder_http_resp_handler::RecordHTTPResponseHandler;
use logag::retrieval_engine::RetrievalEngine;
use logag::storage::traits::{StorageBackendProvider, StorageEngine};
use rmcp::transport::StreamableHttpServerConfig;
use rmcp::transport::streamable_http_server::StreamableHttpService;
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use std::sync::Arc;

const MCP_BIND_ADDR: &str = "127.0.0.1:8000";

async fn create_storage_service(config: GlobalConfig) -> Arc<Box<dyn StorageEngine>> {
    let storage = StorageBackendProvider::get_storage_backend(config).await;
    Arc::new(storage)
}

//
// TODO: Add Auth.
// TODO: Add list tools.
//

#[derive(Parser, Debug)]
#[command(author, version, about, long_about=None)]
struct CmdArgs {
    #[arg(short, long, required = true)]
    config_path: String,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args = CmdArgs::parse();

    let config = GlobalConfig::load_config(args.config_path.to_string());

    Observability::init();

    let storage = create_storage_service(config.clone()).await;
    let retrieval_engine = RetrievalEngine::new(config.clone());
    let worker_manager = LLMWorkerManager::new();
    let dreamer_worker = worker_manager.return_concrete_worker(
        config.llm_provider.clone(),
        config.model_indentifier.clone(),
    );
    let dreamer = Arc::new(MemoryConsolidator::new(dreamer_worker, &config));
    let aggregator = EventAggregator::new(config);
    let project_mgmt_service = ProjectManagementService::new(storage).await;

    let mcp_aggregator = aggregator.clone();
    let mcp_retrieval_engine = retrieval_engine.clone();

    let mcp_service = StreamableHttpService::new(
        move || Ok(mcp_aggregator.clone()),
        LocalSessionManager::default().into(),
        StreamableHttpServerConfig::default(),
    );

    let read_mcp_service = StreamableHttpService::new(
        move || Ok(mcp_retrieval_engine.clone()),
        LocalSessionManager::default().into(),
        StreamableHttpServerConfig::default(),
    );
    let project_management_mcp = StreamableHttpService::new(
        move || Ok(project_mgmt_service.clone()),
        LocalSessionManager::default().into(),
        StreamableHttpServerConfig::default(),
    );

    let record_router = Arc::new(RecordHTTPResponseHandler::new(aggregator)).router();
    let dreamer_router = Arc::new(DreamerHTTPHandler::new(dreamer)).router();

    let router: axum::Router = axum::Router::new()
        .nest_service("/mcp", mcp_service)
        .nest_service("/read_mcp", read_mcp_service)
        .nest_service("/project_management", project_management_mcp)
        .merge(record_router)
        .merge(dreamer_router);
    let tcp_listener = tokio::net::TcpListener::bind(MCP_BIND_ADDR).await?;
    tracing::info!("Started HTTP + MCP endpoints at {}", MCP_BIND_ADDR);
    let _ = axum::serve(tcp_listener, router).await;

    Ok(())
}
