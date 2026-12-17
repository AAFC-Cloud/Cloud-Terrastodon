/// Identifies a failed model or tool turn after shell admission. The error chain retains its cause.
#[derive(Debug)]
pub struct OllamaTurnError;
impl std::fmt::Display for OllamaTurnError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Ollama turn failed")
    }
}
impl std::error::Error for OllamaTurnError {}
