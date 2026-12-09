//! GPU state built under a wgpu error scope (#199), so a driver that refuses
//! a pipeline or a texture says so to the caller instead of to iced's handler,
//! which only logs it in a release build.
//!
//! CLEAN ROOM DECLARATION
//! This module was written without reference to GPL-licensed software.
//! Sources: wgpu public docs.

use std::pin::pin;
use std::task::{Context, Poll, Waker};

/// What `build` makes on `device`, or the first error it caused there.
///
/// An error scope belongs to the device and the thread, so `build` must make
/// everything on `device` and on this thread. Out of memory is the cause when
/// there is one: it comes before what follows from it.
pub fn checked<T>(device: &wgpu::Device, build: impl FnOnce() -> T) -> Result<T, wgpu::Error> {
    let scopes = [
        wgpu::ErrorFilter::Validation,
        wgpu::ErrorFilter::Internal,
        wgpu::ErrorFilter::OutOfMemory,
    ]
    .map(|filter| device.push_error_scope(filter));
    let built = build();
    let mut error = None;
    for scope in scopes.into_iter().rev() {
        error = error.or(now(scope.pop()).flatten());
    }
    match error {
        None => Ok(built),
        Some(error) => Err(error),
    }
}

/// [`checked`], for the render pipelines of a mount: tests can make it fail
/// (see [`test_hooks::failing`]).
pub fn checked_pipelines<T>(
    device: &wgpu::Device,
    build: impl FnOnce() -> T,
) -> Result<T, wgpu::Error> {
    checked(device, || {
        let built = build();
        #[cfg(any(test, feature = "test-support"))]
        if test_hooks::is_failing() {
            test_hooks::fail(device);
        }
        built
    })
}

/// The outcome of a future that has one already, as an error scope's has
/// everywhere but in a browser. `None` there: no error seen.
pub(crate) fn now<T>(future: impl Future<Output = T>) -> Option<T> {
    match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(outcome) => Some(outcome),
        Poll::Pending => None,
    }
}

#[cfg(any(test, feature = "test-support"))]
pub mod test_hooks {
    //! What a test forces on the pipelines its own thread builds.

    use std::cell::Cell;

    thread_local! {
        static FAILING: Cell<bool> = const { Cell::new(false) };
    }

    /// `f`, in which every [`super::checked_pipelines`] meets a real
    /// validation error, as from a driver that refuses a shader.
    pub fn failing<R>(f: impl FnOnce() -> R) -> R {
        FAILING.set(true);
        let result = f();
        FAILING.set(false);
        result
    }

    pub(super) fn is_failing() -> bool {
        FAILING.get()
    }

    /// An error of the device's own: a buffer no usage allows.
    pub(super) fn fail(device: &wgpu::Device) {
        drop(device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("signex_gfx_refused_on_purpose"),
            size: 4,
            usage: wgpu::BufferUsages::empty(),
            mapped_at_creation: false,
        }));
    }
}
