//! Units in processes of their own.
//!
//! The library of a unit can crash, never return or print without end. In a
//! process of its own this ends only that process, and the simulation with a
//! message. The other side of the conversation is another run of a program that
//! calls [`host`], which is `rustscape` unless somebody names another one.
//!
//! Requests go to the standard input of the process and answers come from its
//! standard output. Whatever else the library prints comes from there too, so
//! every answer begins with a number that only the two programs know. A process
//! ends by itself when its standard input ends, which also happens when this
//! program is killed. This protects against mistakes in a unit, not against one
//! that was made to do harm: its process has all rights of the user.

use std::collections::VecDeque;
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use super::driver::{Driver, Reply, Request, Worker};
use super::native::{Loaded, Outcome, Setup, Trouble};
use super::unpack::random;
use super::wire::{pack, unpack};

/// The argument with which the program is started.
pub const ARGUMENT: &str = "host-unit";

/// The first answer, which tells that the program is the right one.
const GREETING: &str = "rustscape-unit-host-1";

/// Bytes that a unit may print during one request.
const MOST_OUTPUT: u64 = 16 << 20;

/// Bytes of the output that messages can show.
const SHOWN: usize = 500;

/// Bytes of one message between the processes.
const MOST_BYTES: u64 = 2 << 30;

/// The time that a process gets to end by itself.
const PATIENCE: Duration = Duration::from_secs(2);

type Mark = [u8; 16];

/// How to run a unit in a process of its own.
#[derive(Debug, Clone, PartialEq)]
pub struct Isolation {
    /// The program that hosts the unit, which calls [`host`] when its first
    /// argument is [`HOST_ARGUMENT`](super::HOST_ARGUMENT). Without a name it is
    /// this program if that is `rustscape`, or the `rustscape` beside it or in
    /// the search path of the system.
    pub program: Option<PathBuf>,
    /// The longest time that the unit may take for one answer, such as one step
    /// of Co-Simulation.
    pub time_limit: Duration,
}

impl Default for Isolation {
    /// A minute for each answer.
    fn default() -> Self {
        Self { program: None, time_limit: Duration::from_secs(60) }
    }
}

/// The program to start if nobody names one.
fn usual_program() -> PathBuf {
    let name = format!("rustscape{}", std::env::consts::EXE_SUFFIX);
    let Ok(own) = std::env::current_exe() else { return name.into() };
    if own.file_name().is_some_and(|own| *own == *name) {
        return own;
    }
    let beside = own.with_file_name(&name);
    if beside.is_file() { beside } else { name.into() }
}

/// The end of what a unit printed since the last answer.
#[derive(Debug, Default)]
struct Output {
    count: AtomicU64,
    end: Mutex<VecDeque<u8>>,
}

impl Output {
    /// Adds bytes. Returns whether there are not too many yet.
    fn add(&self, bytes: &[u8]) -> bool {
        let mut end = self.end.lock().unwrap_or_else(PoisonError::into_inner);
        end.extend(&bytes[bytes.len().saturating_sub(SHOWN)..]);
        let extra = end.len().saturating_sub(SHOWN);
        end.drain(..extra);
        let count = bytes.len() as u64;
        self.count.fetch_add(count, Ordering::Relaxed) + count <= MOST_OUTPUT
    }

    /// What messages can show, as one line.
    fn shown(&self) -> String {
        let end = self.end.lock().unwrap_or_else(PoisonError::into_inner);
        let bytes: Vec<u8> = end.iter().copied().collect();
        let text = String::from_utf8_lossy(&bytes);
        let clean = text.trim().chars().map(|c| if c.is_control() { ' ' } else { c });
        match clean.collect::<String>() {
            text if text.is_empty() => String::new(),
            text => format!("; it printed at the end: {text}"),
        }
    }
}

enum Answer {
    Bytes(Vec<u8>),
    TooMuchOutput,
}

/// Separates answers from everything else that a process prints.
fn listen(mut from: impl Read, mark: Mark, output: &Output, to: &Sender<Answer>) {
    let mut waiting: Vec<u8> = Vec::new();
    let mut piece = vec![0; 64 << 10];
    loop {
        let count = match from.read(&mut piece) {
            Ok(0) => break,
            Ok(count) => count,
            Err(problem) if problem.kind() == ErrorKind::Interrupted => continue,
            Err(_) => break,
        };
        waiting.extend(&piece[..count]);
        loop {
            let found = waiting.windows(mark.len()).position(|part| part == mark);
            // The beginning of a mark may be at the end.
            let noise = found.unwrap_or(waiting.len().saturating_sub(mark.len() - 1));
            let fine = output.add(&waiting[..noise]);
            waiting.drain(..noise);
            if !fine {
                let _ = to.send(Answer::TooMuchOutput);
                return;
            }
            let head = mark.len() + 8;
            if found.is_none() || waiting.len() < head {
                break;
            }
            let size = waiting[mark.len()..head].try_into().map_or(u64::MAX, u64::from_le_bytes);
            if size > MOST_BYTES {
                return;
            }
            #[allow(clippy::cast_possible_truncation, reason = "it was compared above")]
            let end = head + size as usize;
            if waiting.len() < end {
                // The rest is read at once, without looking for marks in it.
                let have = waiting.len();
                waiting.resize(end, 0);
                if from.read_exact(&mut waiting[have..]).is_err() {
                    return;
                }
            }
            let answer = waiting[head..end].to_vec();
            waiting.drain(..end);
            output.count.store(0, Ordering::Relaxed);
            if to.send(Answer::Bytes(answer)).is_err() {
                return;
            }
        }
    }
    output.add(&waiting);
}

/// A process that is ended with everything that it started.
struct Process {
    child: Child,
    input: Option<ChildStdin>,
}

impl Process {
    /// Whether the process has ended. It keeps its number until `end`.
    fn has_ended(&mut self) -> bool {
        #[cfg(unix)]
        {
            use rustix::process::{Pid, WaitId, WaitIdOptions, waitid};
            let options = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
            matches!(
                waitid(WaitId::Pid(Pid::from_child(&self.child)), options),
                Ok(Some(_)) | Err(_)
            )
        }
        #[cfg(not(unix))]
        matches!(self.child.try_wait(), Ok(Some(_)) | Err(_))
    }

    fn wait(&mut self, time: Duration) -> bool {
        let end = Instant::now() + time;
        loop {
            if self.has_ended() {
                return true;
            }
            if Instant::now() >= end {
                return false;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Ends it at once and tells how it ended.
    fn end(&mut self) -> String {
        self.input = None;
        // The process has its own group, which contains what the unit started.
        #[cfg(unix)]
        let _ = rustix::process::kill_process_group(
            rustix::process::Pid::from_child(&self.child),
            rustix::process::Signal::KILL,
        );
        let _ = self.child.kill();
        self.child.wait().map_or_else(|problem| problem.to_string(), |status| status.to_string())
    }

    fn send(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        // Writing to a process that has ended could end this one too, if the
        // program does not ignore the signal for that.
        if self.has_ended() {
            return Err(ErrorKind::BrokenPipe.into());
        }
        let Some(input) = &mut self.input else { return Err(ErrorKind::BrokenPipe.into()) };
        input.write_all(&(bytes.len() as u64).to_le_bytes())?;
        input.write_all(bytes)?;
        input.flush()
    }
}

/// An instance in a process of its own.
pub struct Remote {
    /// `None` after a failure.
    process: Option<Process>,
    answers: Receiver<Answer>,
    output: Arc<Output>,
    time_limit: Duration,
}

impl Remote {
    pub fn new(setup: &Setup, isolation: &Isolation) -> Outcome<Self> {
        let program = isolation.program.clone().unwrap_or_else(usual_program);
        let shown = program.display().to_string();
        let mut command = Command::new(&program);
        command.arg(ARGUMENT).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        let mut child = command.spawn().map_err(|problem| {
            Trouble::Broken(format!(
                "the program `{shown}`, which hosts it, cannot be started: {problem}"
            ))
        })?;
        let (input, out, errors) = (child.stdin.take(), child.stdout.take(), child.stderr.take());
        let mut process = Process { child, input };
        let mut mark = Mark::default();
        mark[..8].copy_from_slice(&random().to_le_bytes());
        mark[8..].copy_from_slice(&random().to_le_bytes());
        let output = Arc::new(Output::default());
        let (sender, answers) = channel();
        let second = sender.clone();
        let own = Arc::clone(&output);
        let listening = move || {
            if let Some(out) = out {
                listen(out, mark, &own, &sender);
            }
        };
        let own = Arc::clone(&output);
        let reading = move || {
            let Some(mut errors) = errors else { return };
            let mut piece = vec![0; 16 << 10];
            while let Ok(count @ 1..) = errors.read(&mut piece) {
                if !own.add(&piece[..count]) {
                    let _ = second.send(Answer::TooMuchOutput);
                    return;
                }
            }
        };
        for work in [Box::new(listening) as Box<dyn FnOnce() + Send>, Box::new(reading)] {
            let thread = std::thread::Builder::new().name("unit".to_owned()).spawn(work);
            if let Err(problem) = thread {
                process.end();
                return Err(Trouble::Broken(format!("cannot start a thread: {problem}")));
            }
        }
        let time_limit = isolation.time_limit;
        let mut own = Self { process: Some(process), answers, output, time_limit };
        let greeting: String = own.exchange(&mark).map_err(|trouble| match trouble {
            Trouble::Broken(text) | Trouble::Discard(text) => {
                Trouble::Broken(format!("`{shown}` cannot host it: {text}"))
            }
        })?;
        if greeting != GREETING {
            own.fail(String::new());
            return Err(Trouble::Broken(format!("`{shown}` is another version of rustscape")));
        }
        own.exchange::<Result<bool, Trouble>>(&pack(setup))??;
        Ok(own)
    }

    /// Ends the process and explains why.
    fn fail(&mut self, reason: String) -> Trouble {
        let status = self.process.take().map(|mut process| process.end());
        // What it printed last may still be on its way.
        std::thread::sleep(Duration::from_millis(20));
        let reason = match status {
            Some(status) if reason.is_empty() => format!("its process ended with {status}"),
            _ => reason,
        };
        Trouble::Broken(reason + &self.output.shown())
    }

    /// Waits for an answer. The end of the process shows by itself only if
    /// nothing that the unit started holds its outputs open.
    fn receive(&mut self) -> Result<Answer, RecvTimeoutError> {
        let start = Instant::now();
        let mut pause = Duration::from_millis(50);
        loop {
            let left = self.time_limit.saturating_sub(start.elapsed());
            match self.answers.recv_timeout(left.min(pause)) {
                Err(RecvTimeoutError::Timeout) if left > pause => {}
                result => return result,
            }
            if self.process.as_mut().is_none_or(Process::has_ended) {
                // What it wrote before is on its way.
                return self
                    .answers
                    .recv_timeout(Duration::from_millis(200))
                    .map_err(|_| RecvTimeoutError::Disconnected);
            }
            pause = (2 * pause).min(Duration::from_millis(500));
        }
    }

    /// Sends bytes and waits for the answer.
    fn exchange<T: super::wire::Pack>(&mut self, bytes: &[u8]) -> Outcome<T> {
        let Some(process) = &mut self.process else {
            return Err(Trouble::Broken("its process has ended".to_owned()));
        };
        if process.send(bytes).is_err() {
            return Err(self.fail(String::new()));
        }
        match self.receive() {
            Ok(Answer::Bytes(bytes)) => match unpack(&bytes) {
                Some(answer) => Ok(answer),
                None => Err(self.fail("its process gave an answer that makes no sense".to_owned())),
            },
            Ok(Answer::TooMuchOutput) => {
                let most = MOST_OUTPUT >> 20;
                Err(self.fail(format!("it printed more than {most} MB without an answer")))
            }
            Err(RecvTimeoutError::Timeout) => {
                let limit = self.time_limit.as_secs_f64();
                Err(self.fail(format!("it gave no answer within {limit} s")))
            }
            Err(RecvTimeoutError::Disconnected) => {
                // Both outputs are closed, so the process has ended or does so.
                if let Some(process) = &mut self.process {
                    process.wait(PATIENCE);
                }
                Err(self.fail(String::new()))
            }
        }
    }
}

impl Worker for Remote {
    fn ask(&mut self, request: &Request) -> Outcome<Reply> {
        self.exchange::<Result<Reply, Trouble>>(&pack(request))?
    }
}

impl Drop for Remote {
    fn drop(&mut self) {
        let Some(mut process) = self.process.take() else { return };
        // The end of its input tells the process to end.
        process.input = None;
        process.wait(PATIENCE);
        process.end();
    }
}

impl<T: super::wire::Pack> super::wire::Pack for Result<T, Trouble> {
    fn pack(&self, to: &mut super::wire::Writer) {
        to.put(&self.is_ok());
        match self {
            Ok(value) => to.put(value),
            Err(trouble) => to.put(trouble),
        }
    }

    fn unpack(from: &mut super::wire::Reader<'_>) -> Option<Self> {
        if from.get()? { from.get().map(Ok) } else { from.get().map(Err) }
    }
}

// --- The other side

fn read_message(from: &mut impl Read) -> Option<Vec<u8>> {
    let mut size = [0; 8];
    from.read_exact(&mut size).ok()?;
    let size = u64::from_le_bytes(size);
    if size > MOST_BYTES {
        return None;
    }
    let mut bytes = Vec::new();
    let read = from.take(size).read_to_end(&mut bytes).ok()?;
    (read as u64 == size).then_some(bytes)
}

fn answer(mark: &[u8], bytes: &[u8]) -> Option<()> {
    let mut to = std::io::stdout().lock();
    // One piece, so that prints of the unit do not come in between.
    let mut message = mark.to_vec();
    message.extend((bytes.len() as u64).to_le_bytes());
    message.extend(bytes);
    to.write_all(&message).ok()?;
    to.flush().ok()
}

/// Hosts a unit for another program, until that closes the standard input of
/// this one. A program that names itself in [`Isolation::program`] calls this
/// at once if its first argument is
/// [`HOST_ARGUMENT`](super::HOST_ARGUMENT).
#[must_use]
pub fn host() -> ExitCode {
    let (sender, messages) = channel();
    let listening = move || {
        let mut input = std::io::stdin().lock();
        while let Some(message) = read_message(&mut input) {
            if sender.send(message).is_err() {
                return;
            }
        }
        // The other program is gone or wants no more. The unit may never return
        // from its last call.
        drop(sender);
        std::thread::sleep(PATIENCE);
        end_all();
        std::process::abort();
    };
    if std::thread::Builder::new().spawn(listening).is_err() {
        return ExitCode::FAILURE;
    }
    let result = converse(&messages);
    if result.is_none() {
        return ExitCode::FAILURE;
    }
    end_all();
    ExitCode::SUCCESS
}

/// Ends this process and what the unit started, which the other program cannot
/// do if it was killed.
fn end_all() {
    #[cfg(unix)]
    {
        use rustix::process::{Signal, getpgrp, getpid, kill_process_group};
        let own = getpid();
        if getpgrp() == own {
            let _ = kill_process_group(own, Signal::KILL);
        }
    }
}

fn converse(messages: &Receiver<Vec<u8>>) -> Option<()> {
    let mark = messages.recv().ok()?;
    answer(&mark, &pack(&GREETING.to_owned()))?;
    let setup: Arc<Setup> = Arc::new(unpack(&messages.recv().ok()?)?);
    let library = match Loaded::new(&setup.library) {
        Ok(library) => Arc::new(library),
        Err(reason) => {
            let result: Result<bool, Trouble> = Err(Trouble::Broken(reason));
            return answer(&mark, &pack(&result));
        }
    };
    answer(&mark, &pack(&Ok::<bool, Trouble>(true)))?;
    let mut driver = Driver::new(setup, library);
    while let Ok(message) = messages.recv() {
        let result = match unpack::<Request>(&message) {
            Some(request) => driver.ask(&request),
            None => Err(Trouble::Broken("the request makes no sense".to_owned())),
        };
        answer(&mark, &pack(&result))?;
    }
    Some(())
}

/// Makes the instance that a setup describes.
pub fn worker(
    setup: Setup,
    isolation: Option<&Isolation>,
    load: impl FnOnce(&Path) -> Result<Arc<Loaded>, String>,
) -> Outcome<Box<dyn Worker>> {
    if let Some(isolation) = isolation {
        return Ok(Box::new(Remote::new(&setup, isolation)?));
    }
    let library = load(&setup.library).map_err(Trouble::Broken)?;
    Ok(Box::new(Driver::new(Arc::new(setup), library)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Gives a few bytes at a time.
    struct Slow<'a>(&'a [u8], usize);

    impl Read for Slow<'_> {
        fn read(&mut self, to: &mut [u8]) -> std::io::Result<usize> {
            let count = self.1.min(to.len());
            self.0.read(&mut to[..count])
        }
    }

    #[test]
    fn answers_are_found_between_other_output() {
        let mark = *b"0123456789abcdef";
        let message = |bytes: &[u8]| {
            let mut all = mark.to_vec();
            all.extend((bytes.len() as u64).to_le_bytes());
            all.extend(bytes);
            all
        };
        // An answer can contain the mark, and the unit can print its beginning.
        let long = [mark.as_slice(), vec![7; 200_000].as_slice()].concat();
        let all = [
            b"before 01234".to_vec(),
            message(b"first"),
            message(b""),
            b"0123456789".to_vec(),
            message(&long),
            b"after".to_vec(),
        ]
        .concat();
        for step in [1, 7, 100_000] {
            let output = Output::default();
            let (sender, answers) = channel();
            listen(Slow(&all, step), mark, &output, &sender);
            drop(sender);
            let found: Vec<Vec<u8>> = answers
                .iter()
                .map(|answer| match answer {
                    Answer::Bytes(bytes) => bytes,
                    Answer::TooMuchOutput => panic!("there is little output"),
                })
                .collect();
            assert_eq!(found, [b"first".to_vec(), Vec::new(), long.clone()]);
            assert_eq!(output.shown(), "; it printed at the end: before 012340123456789after");
        }
    }

    #[test]
    fn endless_output_is_noticed() {
        let output = Output::default();
        let (sender, answers) = channel();
        listen(std::io::repeat(b'x'), [1; 16], &output, &sender);
        assert!(matches!(answers.recv(), Ok(Answer::TooMuchOutput)));
        // A size that no answer has ends the conversation.
        let (sender, answers) = channel();
        let bytes = [[1; 16].as_slice(), &[255; 8]].concat();
        listen(&*bytes, [1; 16], &Output::default(), &sender);
        drop(sender);
        assert!(answers.recv().is_err());
    }
}
