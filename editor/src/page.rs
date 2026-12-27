//! What the page around the program does for it, in `web/page.js`: files of the
//! site and of the visitor, links, and the storage of the browser.

use js_sys::{Array, Function, Promise, Reflect, Uint8Array};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use wasm_bindgen_futures::JsFuture;

use crate::save::Given;

fn page() -> JsValue {
    Reflect::get(&js_sys::global(), &"editorPage".into()).unwrap_or(JsValue::UNDEFINED)
}

/// Calls a function of the page. Without the page there is no answer.
fn call(name: &str, arguments: &[JsValue]) -> Result<JsValue, JsValue> {
    let page = page();
    let own: Function = Reflect::get(&page, &name.into())?.dyn_into()?;
    own.apply(&page, &arguments.iter().collect::<Array>())
}

/// What the browser said, in words.
fn words(problem: &JsValue) -> String {
    let text = Reflect::get(problem, &"message".into()).ok().and_then(|own| own.as_string());
    text.unwrap_or_else(|| "The browser did not do it".to_owned())
}

/// Calls a function that answers later.
async fn wait(name: &str, arguments: &[JsValue]) -> Result<JsValue, String> {
    let promise = call(name, arguments).and_then(JsCast::dyn_into::<Promise>);
    let promise = promise.map_err(|problem| words(&problem))?;
    JsFuture::from(promise).await.map_err(|problem| words(&problem))
}

/// A file of the site, by its place beside the page.
pub async fn load(path: &str) -> Result<String, String> {
    wait("load", &[path.into()]).await?.as_string().ok_or_else(|| "This is no text".to_owned())
}

/// The work that this tab had last.
pub fn kept() -> Option<String> {
    call("kept", &[]).ok()?.as_string()
}

/// Keeps the work in the storage of the browser. Whether that was possible.
pub fn keep(title: &str, work: &str) -> bool {
    call("keep", &[title.into(), work.into()]).is_ok_and(|own| own.is_truthy())
}

/// A CAD file of that work, which the page has loaded before the program.
pub fn loaded(id: &str) -> Option<Vec<u8>> {
    Some(call("loaded", &[id.into()]).ok()?.dyn_into::<Uint8Array>().ok()?.to_vec())
}

/// A CAD file in the storage of the browser.
pub async fn stored(id: &str) -> Option<Vec<u8>> {
    let own = wait("stored", &[id.into()]).await.ok()?;
    Some(own.dyn_into::<Uint8Array>().ok()?.to_vec())
}

/// Keeps a CAD file in the storage of the browser. Whether that was possible.
pub async fn store(id: &str, bytes: &[u8]) -> bool {
    let own = wait("store", &[id.into(), Uint8Array::from(bytes).into()]).await;
    own.is_ok_and(|own| own.is_truthy())
}

/// Gives the next work a name of its own, so that the present one stays.
pub fn fresh() {
    let _ = call("fresh", &[]);
}

/// Work of other tabs and of earlier models, in JSON.
pub fn earlier() -> Option<String> {
    call("earlier", &[]).ok()?.as_string()
}

/// One of them, by its name there.
pub fn take(id: &str) -> Option<String> {
    call("take", &[id.into()]).ok()?.as_string()
}

/// Files as pairs of a name and bytes.
fn given(own: &JsValue) -> Given {
    let pairs = Array::from(own).into_iter().filter_map(|own| {
        let own = Array::from(&own);
        Some((own.get(0).as_string()?, own.get(1).dyn_into::<Uint8Array>().ok()?.to_vec()))
    });
    pairs.collect()
}

/// Lets somebody choose files.
pub async fn choose() -> Result<Given, String> {
    Ok(given(&wait("choose", &[]).await?))
}

/// Hears files that are dropped on the page, or why they cannot be read.
pub fn dropped(mut hear: impl FnMut(Result<Given, String>) + 'static) {
    let heard = Closure::<dyn FnMut(JsValue, JsValue)>::new(move |files: JsValue, why: JsValue| {
        hear(why.as_string().map_or_else(|| Ok(given(&files)), Err));
    });
    let _ = call("dropped", &[heard.into_js_value()]);
}

/// Puts a model into the address of the page. Whether the browser also copied it.
pub async fn share(plan: &str) -> Result<bool, String> {
    Ok(wait("share", &[plan.into()]).await?.is_truthy())
}

/// Hears the model of the address of the page, now and when it gets another one,
/// or why it cannot be read.
pub fn linked(mut hear: impl FnMut(Result<String, String>) + 'static) {
    let heard = Closure::<dyn FnMut(JsValue, JsValue)>::new(move |plan: JsValue, why: JsValue| {
        let plan = plan.as_string().ok_or_else(|| why.as_string().unwrap_or_default());
        hear(plan);
    });
    let _ = call("linked", &[heard.into_js_value()]);
}
