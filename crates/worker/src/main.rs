mod executor;
use worker::executor::execute_job;
use common::{Job, Language};
use std::time::Duration;

#[tokio::main]
async fn main() {
    let job = Job {
        id: "test".to_string(),
        language: Language::Cpp,
        source_code: r#"
            #include <iostream>
            int main() {
                std::cout << "Hello from worker\n";
                return 0;
            }
        "#
        .to_string(),
        stdin: None,
        time_limit: Duration::from_secs(2),
        memory_limit_mb: 256,
    };

    let result = execute_job(&job).await;
    println!("{result:?}");
}
