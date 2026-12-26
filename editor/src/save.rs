//! Files that somebody gets from the program: a download in a browser, and a
//! place of their choice on the desktop.

use gpui::{App, Task};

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
