//! C ABI between the BloodRune Blood package and Rune.
//!
//! The foreign caller owns the process and the application state. Each session runs Rune on its own
//! UI thread, and the caller pulls events with [`bloodrune_next`]. No callback crosses the ABI, and
//! neither side keeps a pointer after a call returns.
//!
//! Functions returning `i32` return a [`Status`]. Negative values are errors, described by
//! [`bloodrune_last_error`] on the same thread.

mod session;
mod view;

use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Duration;

use rune::{Key, KeyEvent, Mods};
use session::{Capture, Mode, Next};

/// Bump on any change to an exported signature, status value or view encoding. The Blood package
/// declares the version it was written for and [`bloodrune_open`] refuses any other.
const ABI_VERSION: u32 = 4;

/// Timeout value for [`bloodrune_next`] that waits until something happens.
const WAIT_FOREVER: u32 = u32::MAX;

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Status {
    Ok = 0,
    TimedOut = 1,
    Closed = 2,
    Pressed = 3,
    Changed = 4,
    Scrolled = 5,
    Woken = 6,
    AbiMismatch = -1,
    StaleHandle = -2,
    InvalidArgument = -3,
    InvalidView = -4,
    WindowFailed = -5,
    Panicked = -6,
    NotFound = -7,
}

type Fallible<T> = Result<T, (Status, String)>;

thread_local! {
    static LAST_ERROR: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Runs one export, turning errors and panics into a status plus a message.
fn export(body: impl FnOnce() -> Fallible<Status>) -> i32 {
    let (status, message) = match catch_unwind(AssertUnwindSafe(body)) {
        Ok(Ok(status)) => return status as i32,
        Ok(Err(error)) => error,
        Err(payload) => (
            Status::Panicked,
            format!("bridge panicked: {}", panic_text(&*payload)),
        ),
    };
    LAST_ERROR.with_borrow_mut(|last| *last = message);
    status as i32
}

fn panic_text(payload: &(dyn std::any::Any + Send)) -> &str {
    payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("no message")
}

/// Borrows foreign bytes for the duration of one call.
///
/// # Safety
/// A non-null `ptr` must point to `len` readable bytes that stay unchanged for `'a`.
unsafe fn bytes<'a>(ptr: *const u8, len: usize) -> Fallible<&'a [u8]> {
    if len == 0 {
        return Ok(&[]);
    }
    if ptr.is_null() || len > isize::MAX as usize {
        return Err((
            Status::InvalidArgument,
            format!("invalid buffer of {len} bytes"),
        ));
    }
    // SAFETY: non-null and within bounds as checked above; the caller guarantees the rest.
    Ok(unsafe { std::slice::from_raw_parts(ptr, len) })
}

/// Copies the start of this thread's last error message into `out` and returns its full length in
/// bytes, which may exceed `cap`.
///
/// # Safety
/// `out` must point to `cap` writable bytes, or `cap` must be zero.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bloodrune_last_error(out: *mut u8, cap: usize) -> u64 {
    LAST_ERROR.with_borrow(|last| {
        let count = last.len().min(cap);
        if count > 0 && !out.is_null() {
            // SAFETY: `count <= cap`, and `last` is a separate Rust allocation.
            unsafe { std::ptr::copy_nonoverlapping(last.as_ptr(), out, count) };
        }
        last.len() as u64
    })
}

/// Reads a UTF-8 argument.
///
/// # Safety
/// As for [`bytes`].
unsafe fn string(what: &str, ptr: *const u8, len: usize) -> Fallible<String> {
    // SAFETY: forwarded from this function's contract.
    let bytes = unsafe { bytes(ptr, len)? };
    String::from_utf8(bytes.to_vec())
        .map_err(|e| (Status::InvalidArgument, format!("{what} is not UTF-8: {e}")))
}

/// Opens a window, on the desktop for `mode` 0 or headless for 1, and writes its handle to `out`. The version check happens before any
/// thread, device or window exists. A window that cannot be created is reported by
/// [`bloodrune_next`].
///
/// # Safety
/// `title` must point to `title_len` readable bytes and `out` to a writable `u64`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bloodrune_open(
    abi: u32,
    mode: u32,
    title: *const u8,
    title_len: usize,
    width: f32,
    height: f32,
    out: *mut u64,
) -> i32 {
    export(|| {
        if abi != ABI_VERSION {
            return Err((
                Status::AbiMismatch,
                format!(
                    "the bloodrune package expects bridge ABI {abi}, but the linked bridge has \
                     ABI {ABI_VERSION}; rebuild it with scripts/setup.sh"
                ),
            ));
        }
        if out.is_null() {
            return Err((Status::InvalidArgument, "null handle output".into()));
        }
        let mode = match mode {
            0 => Mode::Native,
            1 => Mode::Headless,
            _ => return Err((Status::InvalidArgument, format!("unknown mode {mode}"))),
        };
        // SAFETY: forwarded from this function's contract.
        let title = unsafe { string("window title", title, title_len)? };
        if !(width.is_finite() && height.is_finite() && width >= 1.0 && height >= 1.0) {
            return Err((
                Status::InvalidArgument,
                format!("invalid window size {width} x {height}"),
            ));
        }
        let handle = session::open(title, (width, height), mode)?;
        // SAFETY: checked non-null above; the caller guarantees it is writable.
        unsafe { out.write(handle) };
        Ok(Status::Ok)
    })
}

/// Replaces the window's view. The whole batch is validated before anything changes, so an error
/// leaves the previous view in place. See `view.rs` for the encoding.
///
/// # Safety
/// `batch` must point to `len` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bloodrune_submit(handle: u64, batch: *const u8, len: usize) -> i32 {
    export(|| {
        let session = session::get(handle)?;
        // SAFETY: forwarded from this function's contract.
        let batch = unsafe { bytes(batch, len)? };
        session.submit(view::decode(batch).map_err(|e| (Status::InvalidView, e))?)?;
        Ok(Status::Ok)
    })
}

/// Details of an event.
#[repr(C)]
#[derive(Default)]
pub struct Event {
    /// The item's number among those of its sort in the newest submitted view.
    number: u32,
    /// `Scrolled`: the first row the list needs.
    first: u32,
    /// `Scrolled`: how many rows it needs. `Changed`: the size of the new text in bytes, to copy
    /// with [`bloodrune_captured`].
    size: u32,
}

/// Waits up to `timeout_ms` (`u32::MAX`: no limit) and returns `Pressed`, `Changed`, `Scrolled`,
/// `Woken`, `TimedOut` or `Closed`, or `WindowFailed` when Rune could not create or keep the
/// window. The first three fill in `event`.
///
/// # Safety
/// `event` must point to a writable [`Event`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bloodrune_next(handle: u64, timeout_ms: u32, event: *mut Event) -> i32 {
    export(|| {
        let session = session::get(handle)?;
        if event.is_null() {
            return Err((Status::InvalidArgument, "null event output".into()));
        }
        let limit = (timeout_ms != WAIT_FOREVER).then(|| Duration::from_millis(timeout_ms.into()));
        let (status, number, first, size) = match session.next(limit) {
            Next::TimedOut => return Ok(Status::TimedOut),
            Next::Closed => return Ok(Status::Closed),
            Next::Woken => return Ok(Status::Woken),
            Next::Failed(message) => return Err((Status::WindowFailed, message)),
            Next::Pressed(number) => (Status::Pressed, number, 0, 0),
            Next::Scrolled(number, first, count) => (Status::Scrolled, number, first, count),
            Next::Changed(number, text) => (Status::Changed, number, 0, session.hold(text) as u32),
        };
        let details = Event {
            number,
            first,
            size,
        };
        // SAFETY: checked non-null above; the caller guarantees it is writable.
        unsafe { event.write(details) };
        Ok(status)
    })
}

/// Makes [`bloodrune_next`] return `Woken` in every open window. Callable from any thread.
#[unsafe(no_mangle)]
pub extern "C" fn bloodrune_wake() -> i32 {
    export(|| {
        session::wake_all();
        Ok(Status::Ok)
    })
}

/// Clicks the element with the given key, as a user would. Its events are queued on return.
///
/// # Safety
/// `key` must point to `len` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bloodrune_click(handle: u64, key: *const u8, len: usize) -> i32 {
    export(|| {
        let session = session::get(handle)?;
        // SAFETY: forwarded from this function's contract.
        session.click(unsafe { string("key", key, len)? })?;
        Ok(Status::Ok)
    })
}

/// Turns the wheel `dy` points down over the element with the given key, and lets it settle.
///
/// # Safety
/// `key` must point to `len` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bloodrune_scroll(handle: u64, key: *const u8, len: usize, dy: f32) -> i32 {
    export(|| {
        let session = session::get(handle)?;
        if !dy.is_finite() {
            return Err((Status::InvalidArgument, format!("invalid distance {dy}")));
        }
        // SAFETY: forwarded from this function's contract.
        session.scroll(unsafe { string("key", key, len)? }, dy)?;
        Ok(Status::Ok)
    })
}

/// Presses the named key, or types `text` when `named` is 0.
///
/// # Safety
/// `text` must point to `len` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bloodrune_keys(
    handle: u64,
    named: u32,
    text: *const u8,
    len: usize,
) -> i32 {
    export(|| {
        let session = session::get(handle)?;
        // SAFETY: forwarded from this function's contract.
        let text = unsafe { string("text", text, len)? };
        let plain = |key| KeyEvent {
            key,
            mods: Mods::default(),
        };
        let keys = if named == 0 {
            let typed = text.chars().map(|c| plain(Key::Text(c.into())));
            typed.collect()
        } else {
            let mut event = plain(match text.as_str() {
                "Enter" => Key::Enter,
                "Space" => Key::Text(" ".into()),
                "Tab" | "BackTab" => Key::Tab,
                "Escape" => Key::Escape,
                "Backspace" => Key::Backspace,
                "Up" => Key::Up,
                "Down" => Key::Down,
                "Home" => Key::Home,
                "End" => Key::End,
                "PageUp" => Key::PageUp,
                "PageDown" => Key::PageDown,
                _ => return Err((Status::InvalidArgument, format!("unknown key '{text}'"))),
            });
            event.mods.shift = text == "BackTab";
            vec![event]
        };
        session.keys(keys)?;
        Ok(Status::Ok)
    })
}

/// Records the accessibility tree as JSON (`what` 1), the picture as PNG (2, headless only) or
/// accessibility problems as lines of text (3), and writes the size in bytes to `len`. Copy the
/// result with [`bloodrune_captured`].
///
/// # Safety
/// `len` must point to a writable `u64`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bloodrune_capture(handle: u64, what: u32, len: *mut u64) -> i32 {
    export(|| {
        let session = session::get(handle)?;
        let what = match what {
            1 => Capture::Tree,
            2 => Capture::Png,
            3 => Capture::Audit,
            _ => return Err((Status::InvalidArgument, format!("unknown capture {what}"))),
        };
        if len.is_null() {
            return Err((Status::InvalidArgument, "null length output".into()));
        }
        let size = session.capture(what)? as u64;
        // SAFETY: checked non-null above; the caller guarantees it is writable.
        unsafe { len.write(size) };
        Ok(Status::Ok)
    })
}

/// Copies the newest capture, or the text of the last `Changed` event, into `out`, which must have exactly the size it reported.
///
/// # Safety
/// `out` must point to `len` writable bytes that nothing else uses during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bloodrune_captured(handle: u64, out: *mut u8, len: usize) -> i32 {
    export(|| {
        let session = session::get(handle)?;
        let out = if len == 0 {
            &mut []
        } else if out.is_null() || len > isize::MAX as usize {
            let message = format!("invalid buffer of {len} bytes");
            return Err((Status::InvalidArgument, message));
        } else {
            // SAFETY: non-null and within bounds; the caller guarantees the rest.
            unsafe { std::slice::from_raw_parts_mut(out, len) }
        };
        session.take_captured(out)?;
        Ok(Status::Ok)
    })
}

/// Closes the window if it is still open, waits for its UI thread and retires the handle.
#[unsafe(no_mangle)]
pub extern "C" fn bloodrune_close(handle: u64) -> i32 {
    export(|| {
        session::take(handle)?.close();
        Ok(Status::Ok)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn last_error() -> String {
        let mut buffer = [0u8; 512];
        let len = unsafe { bloodrune_last_error(buffer.as_mut_ptr(), buffer.len()) } as usize;
        String::from_utf8(buffer[..len].to_vec()).unwrap()
    }

    fn open(abi: u32, title: &[u8], width: f32) -> (i32, u64) {
        let mut handle = 0;
        let status = unsafe {
            bloodrune_open(
                abi,
                1,
                title.as_ptr(),
                title.len(),
                width,
                100.0,
                &mut handle,
            )
        };
        (status, handle)
    }

    #[test]
    fn a_different_abi_is_refused_before_a_session_exists() {
        let (status, handle) = open(ABI_VERSION + 1, b"title", 100.0);
        assert_eq!((status, handle), (Status::AbiMismatch as i32, 0));
        assert!(
            last_error().contains("expects bridge ABI 5"),
            "{}",
            last_error()
        );
    }

    #[test]
    fn invalid_titles_and_sizes_are_refused() {
        assert_eq!(
            open(ABI_VERSION, b"\xff", 100.0).0,
            Status::InvalidArgument as i32
        );
        assert!(last_error().contains("not UTF-8"));
        for width in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert_eq!(
                open(ABI_VERSION, b"t", width).0,
                Status::InvalidArgument as i32
            );
        }
        let status =
            unsafe { bloodrune_open(ABI_VERSION, 1, std::ptr::null(), 4, 100.0, 100.0, &mut 0) };
        assert_eq!(status, Status::InvalidArgument as i32);
    }

    #[test]
    fn unknown_handles_are_stale_for_every_operation() {
        for handle in [0, 7, u64::MAX] {
            assert_eq!(unsafe { bloodrune_submit(handle, std::ptr::null(), 0) }, -2);
            assert_eq!(
                unsafe { bloodrune_next(handle, 0, &mut Event::default()) },
                -2
            );
            assert_eq!(unsafe { bloodrune_click(handle, std::ptr::null(), 0) }, -2);
            assert_eq!(
                unsafe { bloodrune_keys(handle, 0, std::ptr::null(), 0) },
                -2
            );
            assert_eq!(unsafe { bloodrune_capture(handle, 1, &mut 0) }, -2);
            assert_eq!(
                unsafe { bloodrune_captured(handle, std::ptr::null_mut(), 0) },
                -2
            );
            assert_eq!(bloodrune_close(handle), -2);
        }
    }

    #[test]
    fn panics_become_a_status_and_a_message() {
        assert_eq!(export(|| panic!("boom {}", 1)), Status::Panicked as i32);
        assert_eq!(last_error(), "bridge panicked: boom 1");
    }

    #[test]
    fn a_short_error_buffer_reports_the_full_length() {
        export(|| Err((Status::InvalidArgument, "abcdef".into())));
        let mut buffer = [0u8; 3];
        assert_eq!(unsafe { bloodrune_last_error(buffer.as_mut_ptr(), 3) }, 6);
        assert_eq!(&buffer, b"abc");
        assert_eq!(unsafe { bloodrune_last_error(std::ptr::null_mut(), 0) }, 6);
    }
}
