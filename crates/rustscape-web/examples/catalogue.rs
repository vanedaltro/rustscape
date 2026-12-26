//! Writes the catalogue of all components as JSON, for the model editor.
//!
//! Describing them takes the engine seconds in a browser, so the site has the
//! answer as a file. `cargo xtask site editor` calls this with the folder in
//! which the packages of the site are, one file in JSON for each.

use std::fs;
use std::io::Write as _;

use rustscape_web::Engine;
use serde_json::{Value, json};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let place = std::env::args().nth(1).ok_or("name the folder with the packages")?;
    let mut engine = Engine::new();
    for entry in fs::read_dir(place)? {
        let path = entry?.path();
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let files: Value = serde_json::from_slice(&fs::read(&path)?)?;
        let request = json!({"do": "package", "name": name, "files": files});
        let answer: Value = serde_json::from_slice(&engine.answer(request.to_string().as_bytes()))?;
        if answer["ok"] != true {
            return Err(format!("{}: {answer}", path.display()).into());
        }
    }
    let answer = engine.answer(json!({"do": "catalogue"}).to_string().as_bytes());
    std::io::stdout().write_all(&answer)?;
    Ok(())
}
