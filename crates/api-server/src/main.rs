use axum::{routing::post, Json, Router};
use common::{Job, JobResult, JobStatus, Language};
use serde::Deserialize;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::{mpsc, oneshot, Mutex};
use worker::executor::execute_job;

type SharedReceiver = Arc<Mutex<mpsc::Receiver<QueueMessage>>>;

#[derive(Deserialize)]
struct ExecuteRequest {
    language: String,
    source_code: String,
    stdin: Option<String>,
}
struct QueueMessage {
    job: Job,
    respond_to: oneshot::Sender<JobResult>,
}

#[tokio::main]
async fn main() {
    let (tx, rx) = mpsc::channel::<QueueMessage>(32);
    let rx: SharedReceiver = Arc::new(Mutex::new(rx));

    let worker_count = 4;

    for _ in 0..worker_count {
        let rx = Arc::clone(&rx);
        tokio::spawn(async move {
            loop {
                let msg = {
                    let mut locked = rx.lock().await;
                    locked.recv().await
                };

                match msg {
                    Some(msg) => {
                        let result = execute_job(&msg.job).await;
                        let _ = msg.respond_to.send(result);
                    }
                    None => break,
                }
            }
        });
    }

    let app = Router::new()
        .route("/execute", post(execute_handler))
        .with_state(Arc::new(tx));

    let listener = TcpListener::bind("127.0.0.1:3000")
        .await
        .expect("failed to bind address");

    println!("API server running on http://127.0.0.1:3000");

    axum::serve(listener, app)
        .await
        .unwrap();
}

async fn execute_handler(
    axum::extract::State(tx): axum::extract::State<Arc<mpsc::Sender<QueueMessage>>>,
    Json(req): Json<ExecuteRequest>,
) -> impl axum::response::IntoResponse {
    let language = match req.language.as_str() {
        "cpp" => Language::Cpp,
        "python" => Language::Python,
        _ => {
            return Json(JobResult {
                status: JobStatus::RuntimeError,
                stdout: String::new(),
                stderr: "Unsupported language".to_string(),
            });
        }
    };

    let job = Job {
        id: "queued-job".to_string(),
        language,
        source_code: req.source_code,
        stdin: req.stdin,
        time_limit: Duration::from_secs(2),
        memory_limit_mb: 256,
    };

    let (resp_tx, resp_rx) = oneshot::channel();

    let msg = QueueMessage {
        job,
        respond_to: resp_tx,
    };

    if tx.send(msg).await.is_err() {
        return Json(JobResult {
            status: JobStatus::RuntimeError,
            stdout: String::new(),
            stderr: "Worker unavailable".to_string(),
        });
    }

    match resp_rx.await {
        Ok(result) => Json(result),
        Err(_) => Json(JobResult {
            status: JobStatus::RuntimeError,
            stdout: String::new(),
            stderr: "Worker failed".to_string(),
        }),
    }
}
