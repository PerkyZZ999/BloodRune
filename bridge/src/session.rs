//! Open windows: the handle registry, and the UI thread behind each handle.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use rune::{App, AppHandle, AppSpec};

use crate::view::{self, Node};
use crate::{Fallible, Status, panic_text};

pub enum Next {
    TimedOut,
    Closed,
    Failed(String),
}

/// How the UI thread ended; `None` while it runs.
type Ending = Option<Result<(), String>>;

#[derive(Default)]
struct Signal {
    ending: Mutex<Ending>,
    changed: Condvar,
}

pub struct Session {
    app: AppHandle<Vec<Node>>,
    signal: Arc<Signal>,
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

pub fn open(title: String, size: (f32, f32)) -> Fallible<u64> {
    let signal = Arc::new(Signal::default());
    let (send, receive) = mpsc::channel();
    let ui_signal = Arc::clone(&signal);
    let thread = std::thread::Builder::new()
        .name("bloodrune-ui".into())
        .spawn(move || {
            let result = catch_unwind(AssertUnwindSafe(|| run_window(title, size, &send)))
                .unwrap_or_else(|p| Err(format!("the UI thread panicked: {}", panic_text(&*p))));
            *lock(&ui_signal.ending) = Some(result);
            ui_signal.changed.notify_all();
        })
        .map_err(|e| {
            (
                Status::WindowFailed,
                format!("cannot start the UI thread: {e}"),
            )
        })?;
    let Ok(app) = receive.recv() else {
        let _ = thread.join();
        let message = match lock(&signal.ending).take() {
            Some(Err(message)) => message,
            _ => "the UI thread ended early".into(),
        };
        return Err((Status::WindowFailed, message));
    };
    Ok(insert(Arc::new(Session {
        app,
        signal,
        thread: Mutex::new(Some(thread)),
    })))
}

fn run_window(
    title: String,
    size: (f32, f32),
    ready: &mpsc::Sender<AppHandle<Vec<Node>>>,
) -> Result<(), String> {
    // Rune registers its paint and accessibility hooks in an `.init_array` constructor. Nothing
    // refers to it, so linking this crate as a static archive drops it and windows stay blank.
    rune::ensure_el_hooks();
    // Rune otherwise ends the whole process on quit, before the caller's cleanup.
    rune::orderly_exit();
    // Rune's default minimum of 420 x 400 would override a smaller requested size.
    let spec = AppSpec {
        min_size: Some(size),
        ..AppSpec::new(title, size, Vec::new, view::build)
    };
    // Rune would otherwise parse the host program's own command line.
    let app = App::new(spec).args(Vec::<String>::new());
    let _ = ready.send(app.handle());
    app.try_run()
}

impl Session {
    pub fn submit(&self, nodes: Vec<Node>) {
        self.app.update_if(move |current, _| {
            let changed = *current != nodes;
            *current = nodes;
            changed
        });
    }

    pub fn next(&self, limit: Option<Duration>) -> Next {
        let start = Instant::now();
        let mut ending = lock(&self.signal.ending);
        loop {
            match &*ending {
                Some(Ok(())) => return Next::Closed,
                Some(Err(message)) => return Next::Failed(message.clone()),
                None => {}
            }
            ending = match limit.map(|limit| limit.saturating_sub(start.elapsed())) {
                None => self
                    .signal
                    .changed
                    .wait(ending)
                    .unwrap_or_else(PoisonError::into_inner),
                Some(Duration::ZERO) => return Next::TimedOut,
                Some(left) => {
                    let waited = self.signal.changed.wait_timeout(ending, left);
                    waited.unwrap_or_else(PoisonError::into_inner).0
                }
            };
        }
    }

    pub fn close(&self) {
        self.app.quit();
        if let Some(thread) = lock(&self.thread).take() {
            // `run_window` catches panics, so joining only fails if that guarantee is broken.
            let _ = thread.join();
        }
    }
}
