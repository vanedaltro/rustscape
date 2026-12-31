//! The engine that answers questions about the text, and those who wait for it.
//!
//! It works on one question at a time and cannot be interrupted, so the order
//! is made here: what somebody waits for comes before what is looked up by
//! itself, and a question whose answer nobody wants any more is never asked.

use futures::StreamExt as _;
use futures::channel::oneshot;
use gpui::{Context, Task};

use super::{Engine, Event, Kind, Question};
use crate::document::Shapes;

/// A question on its way to the engine.
struct Waiting {
    number: u64,
    question: Question,
    answer: oneshot::Sender<String>,
}

/// Questions in the order in which they are asked.
#[derive(Default)]
struct Queue {
    waiting: Vec<Waiting>,
    /// The question that the engine works on.
    busy: Option<Waiting>,
    last: u64,
}

impl Queue {
    fn add(&mut self, question: Question) -> oneshot::Receiver<String> {
        let (answer, wanted) = oneshot::channel();
        self.last += 1;
        self.waiting.push(Waiting { number: self.last, question, answer });
        wanted
    }

    /// Takes the next question if the engine has nothing to do. Those that
    /// nobody waits for are dropped.
    fn next(&mut self) -> Option<(u64, &Question)> {
        self.waiting.retain(|own| !own.answer.is_canceled());
        if self.busy.is_some() {
            return None;
        }
        let order = |own: &(usize, &Waiting)| (own.1.question.rank(), own.1.number);
        let (index, _) = self.waiting.iter().enumerate().min_by_key(order)?;
        let own = self.waiting.remove(index);
        let own = self.busy.insert(own);
        Some((own.number, &own.question))
    }

    fn answered(&mut self, number: u64, text: String) {
        if let Some(own) = self.busy.take_if(|own| own.number == number) {
            // Whoever asked may have gone on.
            let _ = own.answer.send(text);
        }
    }
}

/// The second engine of the window. It starts with the first question, and
/// again after it had to be ended.
#[derive(Default)]
pub struct Helper {
    kind: Kind,
    engine: Option<Box<dyn Engine>>,
    listening: Option<Task<()>>,
    queue: Queue,
    trouble: Option<String>,
    /// The CAD files that the engine has.
    given: Shapes,
    /// Those with which the last engine ended. The next ones do without them, so
    /// that there is help for the text at least.
    refused: Option<Shapes>,
}

impl Helper {
    /// One whose questions have numbers from here on, so that nobody who looks at
    /// all engines takes them for those of another one.
    pub fn from(last: u64) -> Self {
        Self { queue: Queue { last, ..Queue::default() }, ..Self::default() }
    }

    /// One of another kind, whose questions have numbers from here on.
    pub fn of_kind(kind: Kind, last: u64) -> Self {
        Self { kind, ..Self::from(last) }
    }

    /// Ends the engine, also in the middle of a question. Those who wait get no
    /// answer.
    pub fn end(&mut self) {
        self.engine = None;
        self.listening = None;
        self.queue.busy = None;
        self.queue.waiting.clear();
    }

    /// The number of the last question.
    pub fn last(&self) -> u64 {
        self.queue.last
    }

    /// Whether the answers leave out the CAD files of the model.
    pub fn is_without_shapes(&self) -> bool {
        self.refused.is_some()
    }

    /// Asks something. The answer is JSON for [`read_answer`](super::read_answer);
    /// there is none if the engine gives up. Who drops the receiver takes the
    /// question back.
    pub fn ask(&mut self, question: Question, cx: &mut Context<Self>) -> oneshot::Receiver<String> {
        let wanted = self.queue.add(question);
        self.go_on(cx);
        wanted
    }

    /// Why the last question has no answer, if this is so.
    pub fn trouble(&self) -> Option<&str> {
        self.trouble.as_deref()
    }

    fn go_on(&mut self, cx: &mut Context<Self>) {
        let Some((number, question)) = self.queue.next() else { return };
        if self.engine.is_none() {
            self.given = Shapes::default();
        }
        let wanted = question.shapes().map(|own| {
            if self.refused.as_ref() != Some(own) {
                self.refused = None;
                return own.clone();
            }
            Shapes::default()
        });
        let engine = self.engine.get_or_insert_with(|| {
            let (engine, mut events) = super::start(self.kind);
            self.listening = Some(cx.spawn(async move |own, cx| {
                while let Some(event) = events.next().await {
                    if own.update(cx, |own, cx| own.hear(event, cx)).is_err() {
                        return;
                    }
                }
            }));
            engine
        });
        if let Some(wanted) = wanted {
            for (path, bytes) in self.given.changes(&wanted) {
                engine.file(path, bytes);
            }
            self.given = wanted;
        }
        engine.ask(number, question.request(), question.needs_packages());
    }

    fn hear(&mut self, event: Event, cx: &mut Context<Self>) {
        match event {
            Event::Answer { number, text } => {
                self.trouble = None;
                self.queue.answered(number, text);
            }
            Event::Broken(trouble) => {
                if trouble.ended {
                    self.engine = None;
                    // A fit says nothing without its tables, and a test nothing right.
                    let needs_all = matches!(self.kind, Kind::Fit | Kind::Tests);
                    if !self.given.is_empty() && !needs_all {
                        self.refused = Some(self.given.clone());
                    }
                }
                self.trouble = Some(trouble.said());
                self.queue.busy = None;
            }
            _ => return,
        }
        self.go_on(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Shape;
    use crate::engine::{Check, Drawing, Subject, Trouble, read_answer};
    use gpui::{AppContext as _, TestAppContext};

    fn subject(text: &str) -> Subject {
        Subject { text: text.to_owned(), path: "a.scape".to_owned(), ..Subject::default() }
    }

    #[test]
    fn urgent_questions_come_first_and_unwanted_ones_never() {
        let mut queue = Queue::default();
        let mut check = queue.add(Question::Messages(subject("1")));
        assert_eq!(queue.next().map(|own| own.0), Some(1));
        let old = queue.add(Question::Messages(subject("2")));
        let _sheet = queue.add(Question::Sheet { subject: subject("3"), component: None });
        let _word = queue.add(Question::Complete { subject: subject("3"), at: 0 });
        assert_eq!(queue.next(), None, "one after the other");
        queue.answered(7, "of an engine that has ended".to_owned());
        assert_eq!(check.try_recv(), Ok(None));
        queue.answered(1, "yes".to_owned());
        assert_eq!(check.try_recv(), Ok(Some("yes".to_owned())));
        drop(old);
        let mut order = Vec::new();
        while let Some((number, _)) = queue.next() {
            order.push(number);
            queue.answered(number, String::new());
        }
        assert_eq!(order, [4, 3]);
    }

    #[gpui::test]
    fn only_a_fit_keeps_the_files_with_which_an_engine_ended(cx: &mut TestAppContext) {
        for (kind, is_without) in [(Kind::Usual, true), (Kind::Fit, false)] {
            let helper = cx.new(|_| Helper::of_kind(kind, 0));
            helper.update(cx, |own, cx| {
                own.given.insert("a.csv".to_owned(), Shape::new(b"t\n1\n".to_vec()));
                let trouble = Trouble { ended: true, ..Trouble::default() };
                own.hear(Event::Broken(trouble), cx);
                assert_eq!((own.is_without_shapes(), own.trouble().is_some()), (is_without, true));
            });
        }
    }

    #[gpui::test]
    async fn the_engine_answers_from_its_thread(cx: &mut TestAppContext) {
        // The thread is none of those that the test controls.
        cx.executor().allow_parking();
        let helper = cx.new(|_| Helper::default());
        let text = "component a\n components\n  é = battery.cell;\n end\nend\n";
        let question = Question::Messages(subject(text));
        let check = helper.update(cx, |own, cx| own.ask(question, cx)).await.unwrap();
        assert_ne!(read_answer::<Check>(&check).unwrap().messages.len(), 0);
        let sheet = Question::Sheet { subject: subject("component a\nend\n"), component: None };
        let sheet = helper.update(cx, |own, cx| own.ask(sheet, cx)).await.unwrap();
        assert_eq!(read_answer::<Drawing>(&sheet).unwrap().sheet.unwrap().name, "a");
    }
}
