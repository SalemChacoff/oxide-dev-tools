//! `test_support` — shared helpers for the GUI's headless tests.
//!
//! Since gpui-kit 0.13 `gpui_kit::open_window` is asynchronous: it returns a
//! `Task` and opens the window on a later turn of the foreground executor.
//! The headless tests exercise the same entry point the app uses (`Root`
//! hosting included), so this helper drives the executor to completion and
//! returns the `(window, view)` pair synchronously.

use gpui_kit::{
    AnyWindowHandle, App, Bounds, Entity, Pixels, Render, Task, TestAppContext, Window, WindowBounds, WindowOptions,
};

/// Opens a test window of `bounds` through `gpui_kit::open_window`, runs the
/// foreground executor to completion, and returns the window handle and the
/// built view.
pub(crate) fn open_test_window<V, F>(
    cx: &mut TestAppContext,
    bounds: Bounds<Pixels>,
    build: F,
) -> (AnyWindowHandle, Entity<V>)
where
    V: Render + 'static,
    F: FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
{
    let opening = cx.update(|cx| {
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            cx,
            build,
        )
    });
    cx.run_until_parked();
    ready(opening).expect("open test window")
}

/// Reads the output of a task that has already run to completion, e.g. an
/// `open_window` request after `run_until_parked` (same approach as gpui-kit's
/// own test fixtures).
fn ready<T: 'static>(task: Task<T>) -> T {
    use std::future::Future as _;
    let mut task = std::pin::pin!(task);
    match task
        .as_mut()
        .poll(&mut std::task::Context::from_waker(std::task::Waker::noop()))
    {
        std::task::Poll::Ready(output) => output,
        std::task::Poll::Pending => panic!("the task has not finished; run the executor first"),
    }
}
