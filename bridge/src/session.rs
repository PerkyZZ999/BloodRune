//! Open windows: the handle registry, and the UI thread behind each handle.

use std::collections::{HashMap, VecDeque};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use rune::tooling::{HeadlessStepper, HeadlessStepperConfig};
use rune::{App, AppHandle, AppSpec, FramePixels, KeyEvent, Runtime, Tx};

use crate::view::{self, Action, Actions, Ui, View};
use crate::{Fallible, Status, panic_text};

/// Input waiting for the caller. Further input is dropped, as nobody is reading it.
const MAX_INPUTS: usize = 1024;

/// What the user did, by the key of the item.
#[derive(Debug, PartialEq)]
pub enum Input {
    Press(Arc<str>),
    /// The field's whole new text, and how many edits it has had.
    Change {
        key: Arc<str>,
        text: String,
        edit: u64,
    },
    /// A list needs these rows.
    Scroll {
        key: Arc<str>,
        first: u32,
        count: u32,
    },
}

#[derive(Debug, PartialEq)]
pub enum Next {
    TimedOut,
    Pressed(u32),
    /// The field's number and its text.
    Changed(u32, String),
    /// The list's number, and the first row and row count it needs.
    Scrolled(u32, u32, u32),
    Woken,
    Closed,
    Failed(String),
}

#[derive(Default)]
struct Inbox {
    /// Oldest first.
    inputs: VecDeque<Input>,
    /// Another thread of the caller asked for attention.
    woken: bool,
    /// The caller closed the session, so nothing more is delivered.
    cancelled: bool,
    /// How the UI thread ended; `None` while it runs.
    ending: Option<Result<(), String>>,
}

/// What the UI thread tells the caller.
#[derive(Default)]
pub struct Signal {
    inbox: Mutex<Inbox>,
    changed: Condvar,
}

impl Signal {
    /// Queues input. A newer request for the same list, and an edit right after another edit of
    /// the same field, replace the older one, so neither can pile up.
    pub fn push(&self, input: Input) {
        let mut inbox = lock(&self.inbox);
        if inbox.cancelled {
            return;
        }
        if let Input::Scroll { key, .. } = &input {
            let same = |i: &Input| matches!(i, Input::Scroll { key: old, .. } if old == key);
            inbox.inputs.retain(|i| !same(i));
        }
        if let Input::Change { key, .. } = &input
            && let Some(Input::Change { key: last, .. }) = inbox.inputs.back()
            && last == key
        {
            inbox.inputs.pop_back();
        }
        if inbox.inputs.len() < MAX_INPUTS {
            inbox.inputs.push_back(input);
            self.changed.notify_all();
        }
    }

    pub fn wake(&self) {
        lock(&self.inbox).woken = true;
        self.changed.notify_all();
    }

    fn end(&self, result: Result<(), String>) {
        lock(&self.inbox).ending = Some(result);
        self.changed.notify_all();
    }

    fn cancel(&self) {
        let mut inbox = lock(&self.inbox);
        inbox.cancelled = true;
        inbox.inputs.clear();
        self.changed.notify_all();
    }

    #[cfg(test)]
    pub fn take(&self) -> Vec<Input> {
        lock(&self.inbox).inputs.drain(..).collect()
    }
}

/// Longest a request to the UI thread may take before it is reported as an error.
const REPLY_LIMIT: Duration = Duration::from_secs(10);

type Job<T> = Box<dyn FnOnce(&mut T) + Send>;

/// How to reach the UI thread.
enum Host {
    Native(AppHandle<Ui>),
    /// Dropping the sender ends the thread.
    Headless(Mutex<Option<mpsc::Sender<Job<HeadlessStepper<Ui>>>>>),
}

pub struct Session {
    host: Host,
    /// The newest capture, until the caller has copied it.
    captured: Mutex<Vec<u8>>,
    signal: Arc<Signal>,
    /// The interactive items of the newest submitted view.
    actions: Mutex<Actions>,
    /// The newest edit of each field that [`Session::next`] has returned.
    seen: Mutex<HashMap<Arc<str>, u64>>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

/// A slot is reused with a new generation, so an old handle never reaches a later window.
struct Slot {
    generation: u32,
    session: Option<Arc<Session>>,
}

static SLOTS: Mutex<Vec<Slot>> = Mutex::new(Vec::new());

/// Every critical section leaves its data valid, so a poisoned lock stays usable.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The occupied slot `handle` names: generation in the high half, index in the low half.
fn find(slots: &mut [Slot], handle: u64) -> Fallible<&mut Option<Arc<Session>>> {
    slots
        .get_mut(handle as u32 as usize)
        .filter(|slot| u64::from(slot.generation) == handle >> 32 && slot.session.is_some())
        .map(|slot| &mut slot.session)
        .ok_or_else(|| {
            (
                Status::StaleHandle,
                "the window handle is closed or unknown".into(),
            )
        })
}

pub fn get(handle: u64) -> Fallible<Arc<Session>> {
    let mut slots = lock(&SLOTS);
    Ok(find(&mut slots, handle)?
        .clone()
        .expect("find returns occupied slots"))
}

pub fn take(handle: u64) -> Fallible<Arc<Session>> {
    let mut slots = lock(&SLOTS);
    Ok(find(&mut slots, handle)?
        .take()
        .expect("find returns occupied slots"))
}

/// Makes [`Session::next`] return in every open window. Safe from any thread.
pub fn wake_all() {
    let sessions: Vec<_> = lock(&SLOTS)
        .iter()
        .filter_map(|s| s.session.clone())
        .collect();
    for session in sessions {
        session.signal.wake();
    }
}

fn insert(session: Arc<Session>) -> u64 {
    let mut slots = lock(&SLOTS);
    // A slot whose generation is exhausted is retired instead of wrapping to an old handle.
    let free = slots
        .iter()
        .position(|s| s.session.is_none() && s.generation < u32::MAX);
    let index = free.unwrap_or_else(|| {
        slots.push(Slot {
            generation: 0,
            session: None,
        });
        slots.len() - 1
    });
    let slot = &mut slots[index];
    slot.generation += 1;
    slot.session = Some(session);
    u64::from(slot.generation) << 32 | index as u64
}

#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    Native,
    Headless,
}

pub fn open(title: String, size: (f32, f32), mode: Mode) -> Fallible<u64> {
    let signal = Arc::new(Signal::default());
    let (send, receive) = mpsc::channel();
    let ui_signal = Arc::clone(&signal);
    let thread = std::thread::Builder::new()
        .name("bloodrune-ui".into())
        .spawn(move || {
            let result = catch_unwind(AssertUnwindSafe(|| {
                let app = app(title, size, &ui_signal);
                match mode {
                    Mode::Native => run_window(app, &send),
                    Mode::Headless => run_headless(app, &send),
                }
            }))
            .unwrap_or_else(|p| Err(format!("the UI thread panicked: {}", panic_text(&*p))));
            ui_signal.end(result);
        })
        .map_err(|e| {
            (
                Status::WindowFailed,
                format!("cannot start the UI thread: {e}"),
            )
        })?;
    let Ok(host) = receive.recv() else {
        let _ = thread.join();
        let message = match lock(&signal.inbox).ending.take() {
            Some(Err(message)) => message,
            _ => "the UI thread ended early".into(),
        };
        return Err((Status::WindowFailed, message));
    };
    Ok(insert(Arc::new(Session {
        host,
        captured: Mutex::default(),
        signal,
        actions: Mutex::default(),
        seen: Mutex::default(),
        thread: Mutex::new(Some(thread)),
    })))
}

fn app(title: String, size: (f32, f32), signal: &Arc<Signal>) -> App<Ui> {
    // Rune registers its paint and accessibility hooks in an `.init_array` constructor. Nothing
    // refers to it, so linking this crate as a static archive drops it and windows stay blank.
    rune::ensure_el_hooks();
    // Rune's default minimum of 420 x 400 would override a smaller requested size.
    let spec = AppSpec {
        min_size: Some(size),
        ..AppSpec::without_init(title, size, view::build)
    };
    let ui = Ui::new(Arc::clone(signal));
    // Rune would otherwise parse the host program's own command line.
    spec.with_state(ui).args(Vec::<String>::new())
}

fn run_window(app: App<Ui>, ready: &mpsc::Sender<Host>) -> Result<(), String> {
    // Rune otherwise ends the whole process on quit, before the caller's cleanup.
    rune::orderly_exit();
    let _ = ready.send(Host::Native(app.handle()));
    app.try_run()
}

fn run_headless(app: App<Ui>, ready: &mpsc::Sender<Host>) -> Result<(), String> {
    let mut stepper = HeadlessStepper::new(app, HeadlessStepperConfig::default())?;
    stepper.set_record_history(false);
    let (send, jobs) = mpsc::channel::<Job<_>>();
    let _ = ready.send(Host::Headless(Mutex::new(Some(send))));
    for job in jobs {
        job(&mut stepper);
    }
    stepper.finish()
}

/// What [`Session::capture`] can record.
#[derive(Clone, Copy)]
pub enum Capture {
    /// The accessibility tree as JSON.
    Tree,
    /// The settled picture as a PNG file.
    Png,
    /// Accessibility problems, one per line; empty when there are none.
    Audit,
}

fn not_found(message: impl Into<String>) -> (Status, String) {
    (Status::NotFound, message.into())
}

/// One frame at 60 Hz, in seconds.
const FRAME: f64 = 1.0 / 60.0;

/// Draws until motion such as a focus ring has settled, so pictures are reproducible.
fn png(stepper: &mut HeadlessStepper<Ui>) -> Result<Vec<u8>, String> {
    for _ in 0..120 {
        if stepper.step_frame()?.settled {
            break;
        }
    }
    let frame = stepper.read_rgba_buffer()?;
    let pixels = FramePixels {
        width: frame.width,
        height: frame.height,
        scale: 1.0,
        rgba: frame.bytes.into(),
    };
    pixels.to_png().ok_or_else(|| "empty picture".into())
}

impl Session {
    pub fn submit(&self, mut view: View) -> Fallible<()> {
        *lock(&self.actions) = std::mem::take(&mut view.actions);
        let seen = lock(&self.seen).clone();
        let apply = move |ui: &mut Ui, _: &mut Tx| ui.show(view, &seen);
        match &self.host {
            Host::Native(app) => {
                app.update_if(apply);
                Ok(())
            }
            // Waiting for the layout makes a list's request for rows visible to the next call.
            Host::Headless(_) => self.on_stepper(|stepper| {
                stepper.runtime_mut().update_if(apply);
                stepper.runtime_mut().frame(0.0);
                stepper.runtime_mut().frame(0.0);
            }),
        }
    }

    /// Input comes before the end of the window, in the order it happened. It names its item by
    /// key and gets that item's number in the newest view, so quick clicks survive a view change
    /// in between, and a click never reaches another item that took the same place. Input to an
    /// item that is gone is dropped.
    pub fn next(&self, limit: Option<Duration>) -> Next {
        let start = Instant::now();
        let mut inbox = lock(&self.signal.inbox);
        loop {
            while let Some(input) = inbox.inputs.pop_front() {
                let (Input::Press(key) | Input::Change { key, .. } | Input::Scroll { key, .. }) =
                    &input;
                let action = lock(&self.actions).get(key).copied();
                match (input, action) {
                    (Input::Press(_), Some(Action::Press(number))) => return Next::Pressed(number),
                    (Input::Change { key, text, edit }, Some(Action::Change(number))) => {
                        lock(&self.seen).insert(key, edit);
                        return Next::Changed(number, text);
                    }
                    (Input::Scroll { first, count, .. }, Some(Action::Scroll(number))) => {
                        return Next::Scrolled(number, first, count);
                    }
                    _ => {}
                }
            }
            match &inbox.ending {
                Some(Err(message)) => return Next::Failed(message.clone()),
                Some(Ok(())) => return Next::Closed,
                None if inbox.cancelled => return Next::Closed,
                None => {}
            }
            if std::mem::take(&mut inbox.woken) {
                return Next::Woken;
            }
            let changed = &self.signal.changed;
            inbox = match limit.map(|limit| limit.saturating_sub(start.elapsed())) {
                None => changed.wait(inbox).unwrap_or_else(PoisonError::into_inner),
                Some(Duration::ZERO) => return Next::TimedOut,
                Some(left) => {
                    let waited = changed.wait_timeout(inbox, left);
                    waited.unwrap_or_else(PoisonError::into_inner).0
                }
            };
        }
    }

    /// Runs `work` on the UI thread, after every view submitted so far, and waits for its result.
    fn on_runtime<R: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Runtime<Ui>) -> R + Send + 'static,
    ) -> Fallible<R> {
        let (reply, answer) = mpsc::channel();
        let run = move |runtime: &mut Runtime<Ui>| {
            let _ = reply.send(work(runtime));
        };
        match &self.host {
            Host::Native(app) => app.inspect(run),
            Host::Headless(_) => self.on_stepper(|stepper| run(stepper.runtime_mut()))?,
        }
        self.answer(&answer)
    }

    fn on_stepper<R: Send + 'static>(
        &self,
        work: impl FnOnce(&mut HeadlessStepper<Ui>) -> R + Send + 'static,
    ) -> Fallible<R> {
        let Host::Headless(jobs) = &self.host else {
            let message = "only a headless window can record its picture";
            return Err((Status::InvalidArgument, message.into()));
        };
        let (reply, answer) = mpsc::channel();
        if let Some(jobs) = &*lock(jobs) {
            let _ = jobs.send(Box::new(move |stepper| {
                let _ = reply.send(work(stepper));
            }));
        }
        self.answer(&answer)
    }

    fn answer<R>(&self, answer: &mpsc::Receiver<R>) -> Fallible<R> {
        let start = Instant::now();
        loop {
            match answer.recv_timeout(Duration::from_millis(20)) {
                Ok(result) => return Ok(result),
                Err(mpsc::RecvTimeoutError::Disconnected) => {}
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if lock(&self.signal.inbox).ending.is_none() && start.elapsed() < REPLY_LIMIT {
                        continue;
                    }
                }
            }
            return Err((Status::WindowFailed, "the window did not answer".into()));
        }
    }

    /// Clicks the middle of the element with `key` through Rune's hit testing, so a covered or
    /// hidden element is an error. The resulting events are queued when this returns.
    pub fn click(&self, key: String) -> Fallible<()> {
        self.on_runtime(move |runtime| {
            runtime
                .try_click(&key)
                .map_err(|e| not_found(format!("cannot click '{key}': {e}")))
        })?
    }

    /// Turns the wheel over the element with `key` `dy` points down, and lets the scroll settle.
    pub fn scroll(&self, key: String, dy: f32) -> Fallible<()> {
        self.on_runtime(move |runtime| {
            let (x, y) = runtime
                .find(&key)
                .ok_or_else(|| not_found(format!("cannot scroll '{key}': not on screen")))?;
            runtime.wheel(x, y, -dy);
            for _ in 0..240 {
                if !runtime.frame(FRAME) {
                    break;
                }
            }
            Ok(())
        })?
    }

    pub fn keys(&self, keys: Vec<KeyEvent>) -> Fallible<()> {
        self.on_runtime(move |runtime| {
            for key in keys {
                runtime.key(key);
                runtime.frame(FRAME);
            }
        })
    }

    /// Records `what` and returns its size in bytes. Read it with [`Self::take_captured`].
    pub fn capture(&self, what: Capture) -> Fallible<usize> {
        let bytes = match what {
            Capture::Tree => self.on_runtime(|runtime| {
                runtime.frame(0.0);
                runtime.accessibility_json().to_string().into_bytes()
            })?,
            Capture::Audit => self.on_runtime(|runtime| {
                runtime.frame(0.0);
                view::audit(runtime).into_bytes()
            })?,
            Capture::Png => self
                .on_stepper(png)?
                .map_err(|e| (Status::WindowFailed, format!("cannot draw the window: {e}")))?,
        };
        let len = bytes.len();
        *lock(&self.captured) = bytes;
        Ok(len)
    }

    /// Copies the newest capture into `out` if it fits exactly, and drops it.
    pub fn take_captured(&self, out: &mut [u8]) -> Fallible<()> {
        let mut captured = lock(&self.captured);
        if captured.len() != out.len() {
            let message = format!(
                "the capture has {} bytes, not {}",
                captured.len(),
                out.len()
            );
            return Err((Status::InvalidArgument, message));
        }
        out.copy_from_slice(&std::mem::take(&mut *captured));
        Ok(())
    }

    /// Makes `text` the newest capture and returns its size in bytes.
    pub fn hold(&self, text: String) -> usize {
        let mut captured = lock(&self.captured);
        *captured = text.into_bytes();
        captured.len()
    }

    pub fn close(&self) {
        self.signal.cancel();
        match &self.host {
            Host::Native(app) => app.quit(),
            Host::Headless(jobs) => drop(lock(jobs).take()),
        }
        if let Some(thread) = lock(&self.thread).take() {
            // `run_window` catches panics, so joining only fails if that guarantee is broken.
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::tests::Batch;

    fn decode(batch: Batch) -> View {
        view::decode(&batch.bytes()).unwrap()
    }

    fn rss_kib() -> u64 {
        let status = std::fs::read_to_string("/proc/self/status").unwrap();
        let line = status.lines().find(|l| l.starts_with("VmRSS")).unwrap();
        line.split_whitespace().nth(1).unwrap().parse().unwrap()
    }

    /// Clicks `key` once the window shows it.
    fn click(session: &Session, key: &str) {
        for _ in 0..500 {
            if session.click(key.into()).is_ok() {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("'{key}' never became clickable");
    }

    /// R-004 and W-008. Every cycle leaves a press unread while it closes, then checks that
    /// neither the old handle nor the next window can see it.
    #[test]
    #[ignore = "opens windows; tests/interop/run.sh runs it in a private compositor"]
    fn closing_during_input_never_reaches_another_window() {
        let limit = Some(Duration::from_secs(5));
        let mut old = Vec::new();
        for cycle in 1..=100u32 {
            let handle = open("BloodRune cycles".into(), (320.0, 200.0), Mode::Native).unwrap();
            let session = get(handle).unwrap();
            session
                .submit(decode(Batch::default().button("go", "Go")))
                .unwrap();
            let start = Instant::now();
            let Host::Native(app) = &session.host else {
                unreachable!()
            };
            while app.gpu_adapter_info().is_none() {
                assert!(
                    start.elapsed() < Duration::from_secs(5),
                    "no GPU in cycle {cycle}"
                );
                std::thread::sleep(Duration::from_millis(2));
            }
            assert_eq!(
                session.next(Some(Duration::ZERO)),
                Next::TimedOut,
                "{cycle}"
            );
            click(&session, "go");
            assert_eq!(session.next(limit), Next::Pressed(0), "cycle {cycle}");

            // The same button may move in the view between the click and its delivery.
            click(&session, "go");
            let moved = Batch::default().button("new", "New").button("go", "Go");
            session.submit(decode(moved)).unwrap();
            assert_eq!(session.next(limit), Next::Pressed(1), "cycle {cycle}");

            click(&session, "go");
            take(handle).unwrap().close();
            assert_eq!(session.next(limit), Next::Closed, "cycle {cycle}");
            old.push(handle);
            for &handle in &old {
                assert!(matches!(get(handle), Err((Status::StaleHandle, _))));
            }
            if cycle == 1 || cycle % 20 == 0 {
                eprintln!("cycle {cycle}: {} KiB RSS", rss_kib());
            }
        }
    }

    #[test]
    fn a_full_inbox_drops_new_input_and_a_cancelled_one_drops_all() {
        let signal = Signal::default();
        for _ in 0..MAX_INPUTS + 5 {
            signal.push(Input::Press("go".into()));
        }
        assert_eq!(lock(&signal.inbox).inputs.len(), MAX_INPUTS);
        signal.cancel();
        signal.push(Input::Press("go".into()));
        assert_eq!(signal.take(), []);
    }
}
