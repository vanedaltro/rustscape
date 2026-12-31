//! The engine in the worker of the page that runs models, `site/run/worker.js`.

use std::sync::Arc;

use futures::channel::mpsc::UnboundedSender;
use js_sys::{Array, Float64Array, JSON, Object, Reflect, Uint8Array};
use wasm_bindgen::{JsCast as _, JsValue, closure::Closure};
use web_sys::{ErrorEvent, MessageEvent, WorkerOptions, WorkerType};

use super::{Engine, Event, Kind, Part, Plan, Shown, Trouble, Wish, reason};

/// Where the worker is, seen from the page of the editor. It loads the engine
/// and the packages from beside itself.
const PLACE: &str = "../run/worker.js";

/// The bytes of memory at which a run stops with its results. It is half of
/// what the engine can have, as on the page that runs models: lists double when
/// they grow, and an engine without memory ends and loses its results.
const MEMORY: u32 = 256 << 20;

/// A worker with the engine. The first run or question loads the engine.
pub struct Worker {
    inner: Option<web_sys::Worker>,
    // The browser calls these as long as the worker lives.
    _heard: Closure<dyn FnMut(MessageEvent)>,
    _failed: Closure<dyn FnMut(ErrorEvent)>,
}

/// Why the engine is not there, in place of what a browser says about it.
fn lost() -> Event {
    let text = "The engine could not be loaded. Check your connection, then try again.";
    Event::Broken(Trouble { ended: true, text: text.to_owned(), ..Trouble::default() })
}

fn field(object: &JsValue, name: &str) -> JsValue {
    Reflect::get(object, &name.into()).unwrap_or(JsValue::UNDEFINED)
}

/// Reads a message. Those that the window does not know are left out.
#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "small counts")]
fn read(data: &JsValue) -> Option<Event> {
    match field(data, "kind").as_string().as_deref() {
        // Numbers come as they are, since a text of them would take long.
        Some("column") => {
            let values = field(data, "values").dyn_into::<Float64Array>().ok()?.to_vec();
            return Some(Event::Column { index: field(data, "index").as_f64()? as usize, values });
        }
        Some("picture") => {
            let picture = field(data, "picture").as_string();
            let part = |own: JsValue| {
                Some(Part {
                    index: field(&own, "index").as_f64()? as usize,
                    from: field(&own, "from").as_f64()? as usize,
                    values: field(&own, "values").dyn_into::<Float64Array>().ok()?.to_vec(),
                })
            };
            let parts = field(data, "columns").dyn_into::<Array>().ok()?;
            return Some(Event::Picture(Shown {
                picture: picture.and_then(|own| serde_json::from_str(&own).ok()),
                parts: parts.iter().map(part).collect::<Option<_>>()?,
            }));
        }
        Some("table") => {
            let bytes = field(data, "bytes").dyn_into::<Uint8Array>().ok()?.to_vec();
            // The answer is JSON if there is no table.
            let table = if bytes.starts_with(b"{") { Vec::new() } else { bytes };
            return Some(Event::Table(table));
        }
        Some("scene") => {
            let motion = field(data, "motion").as_string();
            let messages = || {
                let text = JSON::stringify(&field(data, "messages")).ok()?.as_string()?;
                serde_json::from_str(&text).ok()
            };
            let scene = motion.ok_or_else(|| reason(messages().unwrap_or_default()));
            return Some(Event::Scene(scene));
        }
        Some("answer") => {
            let text = field(data, "text").as_string()?;
            return Some(Event::Answer { number: field(data, "id").as_f64()? as u64, text });
        }
        _ => {}
    }
    super::read(&JSON::stringify(data).ok()?.as_string()?)
}

impl Worker {
    /// Starts a worker whose messages go to `sender`.
    pub fn start(kind: Kind, sender: UnboundedSender<Event>) -> Self {
        let failed = sender.clone();
        let heard = Closure::<dyn FnMut(MessageEvent)>::new(move |event: MessageEvent| {
            if let Some(event) = read(&event.data()) {
                // Without a receiver, the window has a new engine.
                let _ = sender.unbounded_send(event);
            }
        });
        let options = WorkerOptions::new();
        options.set_type(WorkerType::Module);
        // The worker loads the engine that belongs to its name.
        match kind {
            Kind::Usual => {}
            Kind::Analyses => options.set_name("analyses"),
            Kind::Radio => options.set_name("radio"),
            Kind::Why => options.set_name("why"),
            Kind::Fit => options.set_name("fit"),
            Kind::Tests => options.set_name("tests"),
        }
        let worker = web_sys::Worker::new_with_options(PLACE, &options).ok();
        if worker.is_none() {
            let _ = failed.unbounded_send(lost());
        }
        let failed = Closure::<dyn FnMut(ErrorEvent)>::new(move |event: ErrorEvent| {
            event.prevent_default();
            let _ = failed.unbounded_send(lost());
        });
        if let Some(worker) = &worker {
            worker.set_onmessage(Some(heard.as_ref().unchecked_ref()));
            worker.set_onerror(Some(failed.as_ref().unchecked_ref()));
        }
        Self { inner: worker, _heard: heard, _failed: failed }
    }

    fn send(&self, fields: &[(&str, JsValue)]) {
        let request = Object::new();
        for (name, value) in fields {
            let _ = Reflect::set(&request, &(*name).into(), value);
        }
        if let Some(worker) = &self.inner {
            let _ = worker.post_message(&request);
        }
    }
}

impl Engine for Worker {
    fn file(&mut self, path: String, bytes: Option<Arc<[u8]>>) {
        let bytes = bytes.map_or(JsValue::NULL, |own| Uint8Array::from(&*own).into());
        self.send(&[("do", "file".into()), ("path", path.into()), ("bytes", bytes)]);
    }

    fn run(&mut self, plan: Plan) {
        let own = serde_json::to_string(&plan).unwrap_or_default();
        let own = JSON::parse(&own).unwrap_or(JsValue::NULL);
        self.send(&[("do", "run".into()), ("plan", own), ("memory", MEMORY.into())]);
    }

    fn stop(&mut self) {
        self.send(&[("do", "stop".into())]);
    }

    fn wish(&mut self, wish: Wish) {
        let own = serde_json::to_string(&wish).unwrap_or_default();
        let own = JSON::parse(&own).unwrap_or(JsValue::NULL);
        self.send(&[("do", "wish".into()), ("wish", own)]);
    }

    fn column(&mut self, index: usize) {
        #[expect(clippy::cast_precision_loss, reason = "a small count")]
        self.send(&[("do", "column".into()), ("index", (index as f64).into())]);
    }

    fn table(&mut self) {
        self.send(&[("do", "table".into())]);
    }

    fn scene(&mut self) {
        self.send(&[("do", "scene".into())]);
    }

    fn ask(&mut self, number: u64, request: String, packages: bool) {
        #[expect(clippy::cast_precision_loss, reason = "nobody asks so often")]
        let id = JsValue::from(number as f64);
        self.send(&[
            ("do", "ask".into()),
            ("id", id),
            ("request", request.into()),
            ("packages", packages.into()),
        ]);
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        if let Some(worker) = &self.inner {
            worker.set_onmessage(None);
            worker.set_onerror(None);
            worker.terminate();
        }
    }
}
