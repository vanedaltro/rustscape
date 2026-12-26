//! Stands for the writer of units in a browser, which has no use for them.

/// Always fails.
pub fn write(_: &[(String, &[u8])]) -> std::io::Result<Vec<u8>> {
    Err(std::io::ErrorKind::Unsupported.into())
}
