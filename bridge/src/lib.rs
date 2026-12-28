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

use session::Next;

/// Bump on any change to an exported signature, status value or view encoding. The Blood package
/// declares the version it was written for and [`bloodrune_open`] refuses any other.
const ABI_VERSION: u32 = 2;

/// Timeout value for [`bloodrune_next`] that waits until something happens.
const WAIT_FOREVER: u32 = u32::MAX;

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Status {
    Ok = 0,
    TimedOut = 1,
    Closed = 2,
    Pressed = 3,
    AbiMismatch = -1,
    StaleHandle = -2,
    InvalidArgument = -3,
    InvalidView = -4,
    WindowFailed = -5,
    Panicked = -6,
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

/// Opens a native window and writes its handle to `out`. The version check happens before any
/// thread, device or window exists. A window that cannot be created is reported by
/// [`bloodrune_next`].
///
/// # Safety
/// `title` must point to `title_len` readable bytes and `out` to a writable `u64`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bloodrune_open(
    abi: u32,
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
        // SAFETY: forwarded from this function's contract.
        let title = std::str::from_utf8(unsafe { bytes(title, title_len)? }).map_err(|e| {
            (
                Status::InvalidArgument,
                format!("window title is not UTF-8: {e}"),
            )
        })?;
        if !(width.is_finite() && height.is_finite() && width >= 1.0 && height >= 1.0) {
            return Err((
                Status::InvalidArgument,
                format!("invalid window size {width} x {height}"),
            ));
        }
        let handle = session::open(title.to_owned(), (width, height))?;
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
        session.submit(view::decode(batch).map_err(|e| (Status::InvalidView, e))?);
        Ok(Status::Ok)
    })
}

/// Waits up to `timeout_ms` (`u32::MAX`: no limit) and returns `Pressed`, `TimedOut` or `Closed`,
/// or `WindowFailed` when Rune could not create or keep the window. `Pressed` writes the button's
/// number in the newest submitted view to `action`.
///
/// # Safety
/// `action` must point to a writable `u32`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bloodrune_next(handle: u64, timeout_ms: u32, action: *mut u32) -> i32 {
    export(|| {
        let session = session::get(handle)?;
        if action.is_null() {
            return Err((Status::InvalidArgument, "null action output".into()));
        }
        let limit = (timeout_ms != WAIT_FOREVER).then(|| Duration::from_millis(timeout_ms.into()));
        match session.next(limit) {
            Next::TimedOut => Ok(Status::TimedOut),
            Next::Closed => Ok(Status::Closed),
            Next::Failed(message) => Err((Status::WindowFailed, message)),
            Next::Pressed(number) => {
                // SAFETY: checked non-null above; the caller guarantees it is writable.
                unsafe { action.write(number) };
                Ok(Status::Pressed)
            }
        }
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
        let status =
            unsafe { bloodrune_open(abi, title.as_ptr(), title.len(), width, 100.0, &mut handle) };
        (status, handle)
    }

    #[test]
    fn a_different_abi_is_refused_before_a_session_exists() {
        let (status, handle) = open(ABI_VERSION + 1, b"title", 100.0);
        assert_eq!((status, handle), (Status::AbiMismatch as i32, 0));
        assert!(
            last_error().contains("expects bridge ABI 3"),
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
            unsafe { bloodrune_open(ABI_VERSION, std::ptr::null(), 4, 100.0, 100.0, &mut 0) };
        assert_eq!(status, Status::InvalidArgument as i32);
    }

    #[test]
    fn unknown_handles_are_stale_for_every_operation() {
        for handle in [0, 7, u64::MAX] {
            assert_eq!(unsafe { bloodrune_submit(handle, std::ptr::null(), 0) }, -2);
            assert_eq!(unsafe { bloodrune_next(handle, 0, &mut 0) }, -2);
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
