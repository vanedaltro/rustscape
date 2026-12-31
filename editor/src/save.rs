//! Files that somebody gets from the program: a download in a browser, and a
//! place of their choice on the desktop.

use gpui::{App, Task};

#[cfg(not(target_family = "wasm"))]
use crate::document::TESTS;

/// How giving a file ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Saved {
    /// It is in this file.
    As(String),
    /// Nobody wanted it any more. Only the dialog of the desktop can say this.
    #[cfg_attr(target_family = "wasm", expect(dead_code, reason = "browsers do not say it"))]
    Not,
}

/// The directory in which the dialog of the desktop begins.
#[cfg(not(target_family = "wasm"))]
fn home() -> std::path::PathBuf {
    std::env::home_dir().or_else(|| std::env::current_dir().ok()).unwrap_or_default()
}

/// Asks where a file should be, and writes it there.
///
/// The error is why it could not be written, in words.
#[cfg(not(target_family = "wasm"))]
pub fn save(name: &str, _kind: &str, bytes: Vec<u8>, cx: &App) -> Task<Result<Saved, String>> {
    let wanted = cx.prompt_for_new_path(&home(), Some(name));
    cx.background_executor().spawn(async move {
        let path = match wanted.await {
            Ok(Ok(Some(path))) => path,
            Ok(Err(problem)) => return Err(format!("There is no dialog for files: {problem}")),
            Ok(Ok(None)) | Err(_) => return Ok(Saved::Not),
        };
        let shown = path.display().to_string();
        match std::fs::write(&path, bytes) {
            Ok(()) => Ok(Saved::As(shown)),
            Err(problem) => Err(format!("{shown} could not be written: {problem}")),
        }
    })
}

/// The most bytes of a file that is read, which can have models and CAD files.
#[cfg(not(target_family = "wasm"))]
const LARGEST: u64 = 48 << 20;

/// Files that somebody has given, by their names.
pub type Given = Vec<(String, Vec<u8>)>;

/// Lets somebody choose files with models. There are none if nobody wants to.
#[cfg(not(target_family = "wasm"))]
pub fn choose(cx: &App) -> Task<Result<Given, String>> {
    let options = gpui::PathPromptOptions {
        files: true,
        directories: false,
        multiple: true,
        prompt: Some("Open".into()),
    };
    let wanted = cx.prompt_for_paths(options);
    cx.background_executor().spawn(async move {
        match wanted.await {
            Ok(Ok(Some(paths))) => read(&paths),
            Ok(Err(problem)) => Err(format!("There is no dialog for files: {problem}")),
            Ok(Ok(None)) | Err(_) => Ok(Vec::new()),
        }
    })
}

/// Reads files from the disk, and with a model the CAD files beside it that its
/// text names. One that cannot be read is left out: the engine then says which
/// file the text misses.
#[cfg(not(target_family = "wasm"))]
pub fn read(paths: &[std::path::PathBuf]) -> Result<Given, String> {
    let one = |path: &std::path::PathBuf| {
        let shown = path.display();
        let failed = |problem| format!("{shown} could not be read: {problem}");
        let about = std::fs::metadata(path).map_err(failed)?;
        if !about.is_file() || about.len() > LARGEST {
            return Err(format!("{shown} is no file with a model, or too large for the editor"));
        }
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        Ok((name, std::fs::read(path).map_err(failed)?))
    };
    let mut all = paths.iter().map(one).collect::<Result<Given, String>>()?;
    for path in paths {
        // The curves of tests are in a folder beside them.
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if let Some(folder) = name.strip_suffix(".toml").filter(|_| name.ends_with(TESTS)) {
            let inside = std::fs::read_dir(path.with_file_name(folder)).into_iter().flatten();
            for own in inside.flatten().map(|own| own.path()) {
                let shown = format!("{folder}/{}", own.file_name().unwrap_or_default().display());
                if crate::document::is_stored(&shown) {
                    all.push((shown, one(&own)?.1));
                }
            }
        }
        if crate::document::end(&path.to_string_lossy()) != "scape" {
            continue;
        }
        let Some((folder, text)) = path.parent().zip(std::fs::read_to_string(path).ok()) else {
            continue;
        };
        for name in crate::document::named(&text) {
            // A text from somebody else must not make the editor read other folders.
            let is_plain = |own| matches!(own, std::path::Component::Normal(_));
            let is_inside = std::path::Path::new(&name).components().all(is_plain);
            if is_inside
                && all.iter().all(|own| own.0 != name)
                && let Ok((_, bytes)) = one(&folder.join(&name))
            {
                all.push((name, bytes));
            }
        }
    }
    Ok(all)
}

/// Lets somebody choose files with models. The browser gives them to the page,
/// and to nobody else.
#[cfg(target_family = "wasm")]
pub fn choose(cx: &App) -> Task<Result<Given, String>> {
    cx.spawn(async move |_| crate::page::choose().await)
}

/// Lets the browser download a file. The page sends nothing: the file is in the
/// memory of the browser.
#[cfg(target_family = "wasm")]
#[expect(clippy::needless_pass_by_value, reason = "the desktop needs them for longer")]
pub fn save(name: &str, kind: &str, bytes: Vec<u8>, _: &App) -> Task<Result<Saved, String>> {
    let done = download(name, kind, &bytes);
    Task::ready(
        done.map(|()| Saved::As(name.to_owned()))
            .ok_or_else(|| "The browser did not take the file".to_owned()),
    )
}

#[cfg(target_family = "wasm")]
fn download(name: &str, kind: &str, bytes: &[u8]) -> Option<()> {
    use js_sys::{Array, Uint8Array};
    use wasm_bindgen::{JsCast as _, closure::Closure};
    use web_sys::{Blob, BlobPropertyBag, HtmlAnchorElement, Url};

    /// How long the browser may need to begin with the file, in milliseconds.
    const PATIENCE: i32 = 60_000;
    let window = web_sys::window()?;
    let options = BlobPropertyBag::new();
    options.set_type(kind);
    let parts = Array::of1(&Uint8Array::from(bytes));
    let blob = Blob::new_with_u8_array_sequence_and_options(&parts, &options).ok()?;
    let place = Url::create_object_url_with_blob(&blob).ok()?;
    let link = window.document()?.create_element("a").ok()?;
    let link = link.dyn_into::<HtmlAnchorElement>().ok()?;
    link.set_href(&place);
    link.set_download(name);
    link.click();
    let free = Closure::once_into_js(move || {
        let _ = Url::revoke_object_url(&place);
    });
    let free = free.unchecked_ref();
    let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(free, PATIENCE);
    Some(())
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;

    #[test]
    fn files_are_read_by_their_names() {
        let path = |own: &str| std::path::Path::new("../docs/examples").join(own);
        let own = read(&[path("motor.scape")]).unwrap();
        assert_eq!((&*own[0].0, own.len()), ("motor.scape", 1));
        let own = read(&[path("motor.test.toml")]).unwrap();
        assert!(own.len() > 2 && own[1..].iter().all(|own| own.0.starts_with("motor.test/")));
        assert!(read(&[path("nothing.scape")]).unwrap_err().contains("could not be read"));
        assert!(read(&[path("")]).unwrap_err().contains("no file with a model"));
    }
}
