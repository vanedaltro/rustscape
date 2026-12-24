//! Writes units.

use std::io::{Cursor, Write};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipWriter};

/// Puts files into a ZIP archive, in the given order. The same files give the
/// same bytes, so nothing tells when or by whom they were written.
pub fn write(files: &[(String, &[u8])]) -> std::io::Result<Vec<u8>> {
    let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .last_modified_time(DateTime::default())
        .unix_permissions(0o644);
    for (name, contents) in files {
        // Tools extract units and load the libraries in them.
        let is_library = name.starts_with("binaries/");
        let options = if is_library { options.unix_permissions(0o755) } else { options };
        archive.start_file(name.as_str(), options)?;
        archive.write_all(contents)?;
    }
    Ok(archive.finish()?.into_inner())
}
