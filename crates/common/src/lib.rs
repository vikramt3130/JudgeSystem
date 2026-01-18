use serde::{Serialize, Deserialize};
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Language {
    Cpp,
    Python,
}

#[derive(Debug, Clone)]
pub struct Job {
    pub id: String,
    pub language: Language,
    pub source_code: String,
    pub stdin: Option<String>,
    pub time_limit: Duration,
    pub memory_limit_mb: u32,
}

#[derive(Debug, Clone, Serialize)]
pub enum JobStatus {
    Success,
    CompilationError,
    RuntimeError,
    TimeLimitExceeded,
}

#[derive(Debug, Clone, Serialize)]
pub struct JobResult {
    pub status: JobStatus,
    pub stdout: String,
    pub stderr: String,
}
