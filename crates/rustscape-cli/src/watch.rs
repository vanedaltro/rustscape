//! `rustscape run --watch`: a page in the browser that follows the run.
//!
//! The page may read the model and change its inputs, so nobody else may ask
//! for it. The server listens only to this computer, under a link with a secret
//! that no other page can guess. Pages from elsewhere are refused even if they
//! have the link: by the host that they asked for, which finds names that were
//! made to point here, and by the origin that the browser names. Whatever is
//! wrong with a request, the answer is the same and says nothing.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use rustscape::session::{
    InputChange, Simulation, Watch, WatchOptions, read_changes, write_changes,
};
use rustscape::solver::Cancel;
use serde_json::{Value, json};

use crate::arguments::{Arguments, Flag};
use crate::quantity::number;
use crate::report::complain;
use crate::{Outcome, refuse};

pub const FLAGS: [Flag; 5] = [
    Flag::switch(
        "--watch",
        "show the mechanisms of the model in a browser while the run goes on; it starts\n\
         when the page is opened, which only works on this computer. `--plot` adds\n\
         curves; the table is written only with `--output`",
    ),
    Flag::with(
        "--pace",
        "NUMBER",
        "with `--watch`: seconds of the model in a second of the clock, as in `1`\n\
         (default: as fast as possible)",
    ),
    Flag::list(
        "--tunable",
        "NAME",
        "let a parameter be changed during the run, with `--watch` or `--changes`; inputs\n\
         always can",
    ),
    Flag::with(
        "--save-changes",
        "FILE.csv",
        "with `--watch`: write which inputs were changed, when and to what",
    ),
    Flag::with(
        "--changes",
        "FILE.csv",
        "change inputs as such a file says, which repeats the run exactly",
    ),
];

/// The largest head of a request. Browsers send all cookies of this address.
const HEAD: usize = 64 << 10;
/// The largest wish of a page.
const BODY: usize = 4 << 10;
/// How many requests are answered at once.
const CONNECTIONS: usize = 32;
/// How long a request may take to arrive.
const PATIENCE: Duration = Duration::from_secs(5);
/// How long a page waits for a new picture before it asks again.
const LONG: Duration = Duration::from_millis(500);

/// Refuses the options for something that cannot be watched.
pub fn none(arguments: &Arguments, what: &str) -> Outcome<()> {
    match FLAGS.iter().find(|own| arguments.has(own.name)) {
        Some(own) => refuse(format!("`{}` has no meaning for {what}", own.name)),
        None => Ok(()),
    }
}

/// What the options say, before anything runs.
#[derive(Debug, Default)]
pub struct Wishes {
    pace: Option<f64>,
    changes: Vec<InputChange>,
}

pub fn wishes(arguments: &Arguments) -> Outcome<Wishes> {
    let watch = arguments.has("--watch");
    let changes = arguments.raw("--changes");
    if arguments.has("--pace") && !watch {
        return refuse("`--pace` has a meaning only with `--watch`");
    }
    for name in ["--tunable", "--save-changes"] {
        if arguments.has(name) && !watch && changes.is_none() {
            return refuse(format!("`{name}` has a meaning only with `--watch` or `--changes`"));
        }
    }
    let pace = number(arguments, "--pace")?;
    let changes = match changes {
        None => Vec::new(),
        Some(path) => {
            let path = std::path::Path::new(path);
            match std::fs::read_to_string(path) {
                Ok(text) => read_changes(&text)?,
                Err(problem) => {
                    return refuse(format!("cannot read `{}`: {problem}", path.display()));
                }
            }
        }
    };
    Ok(Wishes { pace, changes })
}

/// Prepares a run for what the options say, and serves its page if somebody
/// wants to watch.
pub fn begin(
    arguments: &Arguments,
    wishes: &Wishes,
    run: &mut Simulation,
) -> Outcome<Result<Option<Server>, rustscape::session::Error>> {
    let plots: Vec<String> = arguments.texts("--plot")?.into_iter().map(str::to_owned).collect();
    let prepare = || {
        run.repeat(&wishes.changes)?;
        if !arguments.has("--watch") {
            return Ok(None);
        }
        let options =
            WatchOptions { variables: plots, pace: wishes.pace, ..WatchOptions::default() };
        let watch = run.watch(&options)?;
        let page = run.watch_page(&watch, None)?;
        Ok(Some((watch, page)))
    };
    let (watch, page) = match prepare() {
        Ok(Some(own)) => own,
        Ok(None) => return Ok(Ok(None)),
        Err(error) => return Ok(Err(error)),
    };
    // The run waits until somebody looks.
    watch.pause();
    let server = Server::start(watch, page, run.canceller())?;
    complain(&format!("open {} in a browser of this computer; the run starts then", server.link));
    Ok(Ok(Some(server)))
}

/// Writes the changes of a run, if somebody wants them.
pub fn save(arguments: &Arguments, run: &Simulation) -> Outcome<()> {
    let Some(path) = arguments.raw("--save-changes") else { return Ok(()) };
    match std::fs::write(path, write_changes(run.changes())) {
        Ok(()) => Ok(()),
        Err(problem) => {
            let path = std::path::Path::new(path);
            refuse(format!("cannot write `{}`: {problem}", path.display()))
        }
    }
}

/// Says that changes from a file did not happen, since the run ended before.
pub fn tell_missed(wishes: &Wishes, run: &Simulation) {
    let end = run.time();
    let missed = wishes.changes.iter().filter(|own| own.time >= end).count();
    if missed > 0 {
        let what = if missed == 1 { "1 change" } else { &format!("{missed} changes") };
        complain(&format!(
            "note: {what} of `--changes` did not happen, since the run ended at {end} s"
        ));
    }
}

/// What all requests share.
struct Desk {
    watch: Watch,
    page: String,
    /// The path of the page, with the secret.
    path: String,
    /// `127.0.0.1:PORT`.
    host: String,
    /// The last wish for each input, for a page that is loaded again and for a
    /// second one.
    given: Mutex<BTreeMap<String, Value>>,
    cancel: Cancel,
    /// Somebody looked, so that the run could start.
    begun: AtomicBool,
    /// The run has ended.
    over: AtomicBool,
    /// Somebody was told so.
    told: AtomicBool,
    /// Somebody ended the run from the page.
    stopped: AtomicBool,
    /// No more requests.
    closed: AtomicBool,
    connections: AtomicUsize,
}

/// The page while it can be reached.
pub struct Server {
    link: String,
    desk: Arc<Desk>,
    thread: Option<JoinHandle<()>>,
}

impl Server {
    fn start(watch: Watch, page: String, cancel: Cancel) -> Outcome<Self> {
        let failed = |problem| format!("cannot serve a page on this computer: {problem}");
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .and_then(|own| own.set_nonblocking(true).and(Ok((own.local_addr()?, own))));
        let (address, listener) = match listener {
            Ok(own) => own,
            Err(problem) => return refuse(failed(problem.to_string())),
        };
        let mut secret = [0; 16];
        if let Err(problem) = getrandom::fill(&mut secret) {
            return refuse(failed(problem.to_string()));
        }
        let secret = format!("{:032x}", u128::from_be_bytes(secret));
        let desk = Arc::new(Desk {
            watch,
            page,
            path: format!("/{secret}/"),
            host: address.to_string(),
            given: Mutex::default(),
            cancel,
            begun: AtomicBool::new(false),
            over: AtomicBool::new(false),
            told: AtomicBool::new(false),
            stopped: AtomicBool::new(false),
            closed: AtomicBool::new(false),
            connections: AtomicUsize::new(0),
        });
        let link = format!("http://{}{}", desk.host, desk.path);
        let own = Arc::clone(&desk);
        let thread = std::thread::Builder::new().spawn(move || listen(&listener, &own));
        match thread {
            Ok(thread) => Ok(Self { link, desk, thread: Some(thread) }),
            Err(problem) => refuse(failed(problem.to_string())),
        }
    }

    /// Whether the run was ended from the page.
    pub fn is_stopped(&self) -> bool {
        self.desk.stopped.load(Ordering::Acquire)
    }
}

/// The page learns that the run has ended, and then nobody listens any more.
impl Drop for Server {
    fn drop(&mut self) {
        self.desk.over.store(true, Ordering::Release);
        let begin = Instant::now();
        while self.desk.begun.load(Ordering::Acquire)
            && !self.desk.told.load(Ordering::Acquire)
            && begin.elapsed() < 2 * LONG
        {
            std::thread::sleep(Duration::from_millis(5));
        }
        self.desk.closed.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Takes connections until the end. It looks for them again and again instead
/// of waiting for one, which only a connection from here could end.
fn listen(listener: &TcpListener, desk: &Arc<Desk>) {
    while !desk.closed.load(Ordering::Acquire) {
        let Ok((stream, _)) = listener.accept() else {
            std::thread::sleep(Duration::from_millis(10));
            continue;
        };
        if desk.connections.fetch_add(1, Ordering::AcqRel) >= CONNECTIONS {
            desk.connections.fetch_sub(1, Ordering::AcqRel);
            continue;
        }
        let own = Arc::clone(desk);
        let work = move || {
            // A reader who leaves is no mistake.
            let _ = serve(stream, &own);
            own.connections.fetch_sub(1, Ordering::AcqRel);
        };
        if std::thread::Builder::new().spawn(work).is_err() {
            desk.connections.fetch_sub(1, Ordering::AcqRel);
        }
    }
}

/// A request, as far as it matters here.
struct Request {
    method: String,
    target: String,
    /// Names in small letters.
    fields: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Request {
    /// The only field with a name. Two of them are as bad as a wrong one.
    fn field(&self, name: &str) -> Result<Option<&str>, ()> {
        let mut all = self.fields.iter().filter(|own| own.0 == name).map(|own| own.1.as_str());
        match (all.next(), all.next()) {
            (own, None) => Ok(own),
            _ => Err(()),
        }
    }
}

/// Reads a request that arrives in time and is not too long. `bytes` are those
/// that came after the last one.
fn receive(stream: &mut TcpStream, bytes: &mut Vec<u8>) -> std::io::Result<Option<Request>> {
    let begin = Instant::now();
    let mut more = |bytes: &mut Vec<u8>| -> std::io::Result<bool> {
        let left = PATIENCE.saturating_sub(begin.elapsed());
        if left.is_zero() {
            return Err(ErrorKind::TimedOut.into());
        }
        stream.set_read_timeout(Some(left))?;
        let mut part = [0; 4096];
        let count = stream.read(&mut part)?;
        bytes.extend_from_slice(&part[..count]);
        Ok(count > 0)
    };
    let end = loop {
        if let Some(end) = bytes.windows(4).position(|own| own == b"\r\n\r\n") {
            break end;
        }
        if bytes.len() > HEAD {
            return Ok(None);
        }
        if !more(bytes)? {
            // Whoever left between two requests gets no answer.
            return if bytes.is_empty() { Err(ErrorKind::UnexpectedEof.into()) } else { Ok(None) };
        }
    };
    let Ok(head) = std::str::from_utf8(&bytes[..end]) else { return Ok(None) };
    let mut lines = head.split("\r\n");
    let first: Vec<&str> = lines.next().unwrap_or_default().split(' ').collect();
    let [method, target, "HTTP/1.1"] = first[..] else { return Ok(None) };
    let field = |line: &str| {
        let (name, value) = line.split_once(':')?;
        Some((name.to_ascii_lowercase(), value.trim().to_owned()))
    };
    let Some(fields) = lines.map(field).collect::<Option<Vec<_>>>() else { return Ok(None) };
    let mut request =
        Request { method: method.to_owned(), target: target.to_owned(), fields, body: Vec::new() };
    let length = match request.field("content-length") {
        Ok(None) => 0,
        Ok(Some(own)) => own.parse().unwrap_or(usize::MAX),
        Err(()) => usize::MAX,
    };
    if length > BODY || request.field("transfer-encoding") != Ok(None) {
        return Ok(None);
    }
    let end = end + 4;
    while bytes.len() < end + length {
        if !more(bytes)? {
            return Ok(None);
        }
    }
    request.body = bytes[end..end + length].to_vec();
    bytes.drain(..end + length);
    Ok(Some(request))
}

/// Compares without telling by its time how much is right.
fn is_same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |all, (a, b)| all | (a ^ b)) == 0
}

/// What follows the secret, if the request comes from the page itself or from
/// who opens it.
fn admitted<'r>(request: &'r Request, desk: &Desk) -> Option<&'r str> {
    // Another name for this address belongs to somebody else's page.
    if request.field("host") != Ok(Some(&desk.host)) {
        return None;
    }
    let origin = request.field("origin").ok()?;
    let is_own = origin.is_some_and(|own| own.strip_prefix("http://") == Some(&desk.host));
    // Only pages name an origin, and a change always comes from one.
    if !is_own && (origin.is_some() || request.method != "GET") {
        return None;
    }
    let site = request.field("sec-fetch-site").ok()?;
    if !matches!(site, None | Some("same-origin" | "none")) {
        return None;
    }
    let (secret, rest) = request.target.split_at_checked(desk.path.len())?;
    is_same(secret, &desk.path).then_some(rest)
}

/// Answers the requests of one connection. A page has many, and a connection for
/// each would use up the ports of the computer.
fn serve(mut stream: TcpStream, desk: &Desk) -> std::io::Result<()> {
    // Some systems hand this down from the listener.
    stream.set_nonblocking(false)?;
    stream.set_write_timeout(Some(PATIENCE))?;
    stream.set_nodelay(true)?;
    let mut bytes = Vec::new();
    while !desk.closed.load(Ordering::Acquire) {
        let request = receive(&mut stream, &mut bytes)?;
        let admitted = request.as_ref().and_then(|own| Some((own, admitted(own, desk)?)));
        let known = admitted.and_then(|(request, rest)| respond(request, rest, desk));
        let Some(own) = known else {
            answer(&mut stream, "404 Not Found", "text/plain", "", false)?;
            return Ok(());
        };
        answer(&mut stream, own.status, own.kind, &own.text, !own.is_last)?;
        if own.is_last {
            desk.told.store(true, Ordering::Release);
            return Ok(());
        }
    }
    Ok(())
}

struct Answer {
    status: &'static str,
    kind: &'static str,
    text: String,
    /// The run is over, and the page knows it with this.
    is_last: bool,
}

/// The answer for a request of the page, if there is one.
fn respond(request: &Request, rest: &str, desk: &Desk) -> Option<Answer> {
    let good = |kind, text| Answer { status: "200 OK", kind, text, is_last: false };
    if request.method == "POST" {
        let plain = "text/plain";
        return (rest == "do").then(|| match wish(desk, &request.body) {
            Ok(()) => good(plain, String::new()),
            Err(text) => Answer { status: "400 Bad Request", kind: plain, text, is_last: false },
        });
    }
    if request.method != "GET" {
        return None;
    }
    if rest.is_empty() {
        return Some(good("text/html", desk.page.clone()));
    }
    let after = rest.strip_prefix("next?after=")?.parse().ok()?;
    let (text, is_last) = next(desk, after);
    Some(Answer { is_last, ..good("application/json", text) })
}

fn answer(
    stream: &mut TcpStream,
    status: &str,
    kind: &str,
    text: &str,
    goes_on: bool,
) -> std::io::Result<()> {
    let connection = if goes_on { "keep-alive" } else { "close" };
    let mut answer = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}; charset=utf-8\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nReferrer-Policy: no-referrer\r\n\
         X-Content-Type-Options: nosniff\r\nCross-Origin-Resource-Policy: same-origin\r\n\
         Cross-Origin-Opener-Policy: same-origin\r\n\
         Content-Security-Policy: frame-ancestors 'none'\r\nConnection: {connection}\r\n\r\n",
        text.len()
    );
    answer.push_str(text);
    stream.write_all(answer.as_bytes())?;
    stream.flush()
}

/// The newest picture after the one with a number, and whether it is the last.
fn next(desk: &Desk, after: u64) -> (String, bool) {
    if !desk.begun.swap(true, Ordering::AcqRel) {
        desk.watch.resume();
    }
    let begin = Instant::now();
    let mut watch = desk.watch.clone();
    let mut picture = watch.latest();
    loop {
        // In this order, since the last picture comes before the end.
        let over = desk.over.load(Ordering::Acquire);
        picture = watch.latest().or(picture);
        let new = picture.as_ref().filter(|own| own.number > after);
        if over || new.is_some() || begin.elapsed() > LONG {
            let mut text =
                new.map_or_else(|| json!({ "number": after }).to_string(), |own| own.to_json());
            // Both are objects.
            text.pop();
            let _ = write!(text, ",\"pace\":{}", json!(desk.watch.pace()));
            let given = desk.given.lock().unwrap_or_else(PoisonError::into_inner);
            if !given.is_empty() {
                let _ = write!(text, ",\"inputs\":{}", json!(*given));
            }
            text.push_str(if over { ",\"over\":true}" } else { "}" });
            return (text, over);
        }
        picture = watch.wait(0.05).or(picture);
        if watch.is_over() {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

/// Does what the reader wants, or says why not.
fn wish(desk: &Desk, body: &[u8]) -> Result<(), String> {
    let nonsense = || "This wish makes no sense.".to_owned();
    let wish: Value = serde_json::from_slice(body).map_err(|_| nonsense())?;
    let wish = wish.as_object().ok_or_else(nonsense)?;
    let said = |error: rustscape::session::Error| error.message().to_owned();
    if let Some(paused) = wish.get("paused") {
        if paused.as_bool().ok_or_else(nonsense)? {
            desk.watch.pause();
        } else {
            desk.watch.resume();
        }
    } else if let Some(pace) = wish.get("pace") {
        let pace = if pace.is_null() { None } else { Some(pace.as_f64().ok_or_else(nonsense)?) };
        desk.watch.set_pace(pace).map_err(said)?;
    } else if wish.get("stop") == Some(&Value::Bool(true)) {
        desk.stopped.store(true, Ordering::Release);
        desk.cancel.cancel();
    } else {
        let name = wish.get("name").and_then(Value::as_str).ok_or_else(nonsense)?;
        let value = wish.get("value").and_then(Value::as_f64).ok_or_else(nonsense)?;
        let unit = wish.get("unit").and_then(Value::as_str);
        let mut given = desk.given.lock().unwrap_or_else(PoisonError::into_inner);
        desk.watch.set(name, value, unit).map_err(said)?;
        given.insert(name.to_owned(), json!({ "value": value, "unit": unit }));
    }
    Ok(())
}
