use common::{Job, JobResult, JobStatus, Language};

use std::fs::File;
use std::io::Write;
use std::process::Command;
use tempfile::tempdir;

/// Public entry point called by API workers
pub async fn execute_job(job: &Job) -> JobResult {
    let dir = match tempdir() {
        Ok(d) => d,
        Err(e) => {
            return runtime_err(format!("Failed to create temp dir: {e}"));
        }
    };

    match job.language {
        Language::Cpp => execute_cpp(job, &dir).await,
        Language::Python => execute_python(job, &dir).await,
    }
}

/* =========================
   Language implementations
   ========================= */

async fn execute_cpp(job: &Job, dir: &tempfile::TempDir) -> JobResult {
    let source_path = dir.path().join("main.cpp");

    if let Err(e) = write_file(&source_path, &job.source_code) {
        return runtime_err(format!("Failed to write C++ source: {e}"));
    }

    let cmd = format!(
        "g++ /work/main.cpp -O2 -std=c++17 -o /work/a.out && /work/a.out"
    );

    run_in_docker("gcc:latest", dir.path(), &cmd, job).await
}

async fn execute_python(job: &Job, dir: &tempfile::TempDir) -> JobResult {
    let source_path = dir.path().join("main.py");

    if let Err(e) = write_file(&source_path, &job.source_code) {
        return runtime_err(format!("Failed to write Python source: {e}"));
    }

    run_in_docker(
        "python:3.11-slim",
        dir.path(),
        "python3 /work/main.py",
        job,
    )
    .await
}

/* =========================
   Docker execution
   ========================= */

async fn run_in_docker(
    image: &str,
    host_dir: &std::path::Path,
    command: &str,
    job: &Job,
) -> JobResult {
    let mut cmd = Command::new("docker");

    cmd.args([
        "run",
        "--rm",
        "--network=none",
        "--memory",
        &format!("{}m", job.memory_limit_mb),
        "--cpus",
        "1.0",
        "-v",
        &format!("{}:/work", host_dir.display()),
        image,
        "sh",
        "-c",
        command,
    ]);

    setup_stdio(&mut cmd, job);
    run_and_collect(cmd, job).await
}

/* =========================
   Process execution + timeout
   ========================= */

async fn run_and_collect(mut cmd: Command, job: &Job) -> JobResult {
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            return runtime_err(format!("Failed to start process: {e}"));
        }
    };

    // Capture PID before moving child
    let pid = child.id();

    // Write stdin if present
    if let Some(mut stdin) = child.stdin.take() {
        if let Some(input) = &job.stdin {
            let _ = stdin.write_all(input.as_bytes());
        }
    }

    // Move child into blocking task
    let wait_future = tokio::task::spawn_blocking(move || {
        child.wait_with_output()
    });

    match tokio::time::timeout(job.time_limit, wait_future).await {
        // Completed within time
        Ok(Ok(Ok(output))) => JobResult {
            status: JobStatus::Success,
            stdout: String::from_utf8_lossy(&output.stdout).to_string(),
            stderr: String::from_utf8_lossy(&output.stderr).to_string(),
        },

        // Process execution error
        Ok(Ok(Err(e))) => runtime_err(format!("Execution failed: {e}")),

        // Worker thread panic
        Ok(Err(_)) => runtime_err("Worker thread panicked".to_string()),

        // Timeout hit → kill process
        Err(_) => {
            let _ = Command::new("kill")
    		.arg("-9")
    		.arg(pid.to_string())
		.status();


            JobResult {
                status: JobStatus::TimeLimitExceeded,
                stdout: String::new(),
                stderr: "Time limit exceeded".to_string(),
            }
        }
    }
}


/* =========================
   Helpers
   ========================= */

fn setup_stdio(cmd: &mut Command, job: &Job) {
    use std::process::Stdio;

    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

    if job.stdin.is_some() {
        cmd.stdin(Stdio::piped());
    }
}

fn write_file(path: &std::path::Path, contents: &str) -> std::io::Result<()> {
    let mut file = File::create(path)?;
    file.write_all(contents.as_bytes())?;
    Ok(())
}

fn runtime_err(msg: String) -> JobResult {
    JobResult {
        status: JobStatus::RuntimeError,
        stdout: String::new(),
        stderr: msg,
    }
}
