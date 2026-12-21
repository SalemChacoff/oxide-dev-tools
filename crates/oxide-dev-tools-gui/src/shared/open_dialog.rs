//! `open_dialog` — the platform open-dialog seam behind the file-type
//! validator's `Choose file…` command. Pages ask the OS for a source path
//! through a trait, so tests can replace the real dialog with a fixed path
//! while the production implementation opens the native panel (Explorer on
//! Windows, `NSOpenPanel` on macOS, XDG Desktop Portal on Linux) via `rfd`.
//!
//! Threading: `pick_file` is called on the GPUI main thread (rfd recommends
//! creating macOS dialogs there) and returns a boxed future the caller awaits
//! on the GPUI executor. Cancelling the dialog resolves to `None`.

use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;

/// Picks a source file through the platform's native open dialog.
pub trait OpenFileDialog: 'static {
    /// Opens the native open dialog and resolves to the picked path; `None`
    /// means the user cancelled.
    fn pick_file(&self) -> Pin<Box<dyn Future<Output = Option<PathBuf>> + Send>>;
}

/// The production picker: `rfd`'s async dialog over the OS-native panels.
#[derive(Clone, Copy, Debug)]
pub struct NativeOpenFileDialog;

impl OpenFileDialog for NativeOpenFileDialog {
    fn pick_file(&self) -> Pin<Box<dyn Future<Output = Option<PathBuf>> + Send>> {
        // Built on the caller's thread (the click handler) per rfd's macOS
        // guidance; only the future crosses to the executor.
        let dialog = rfd::AsyncFileDialog::new().pick_file();
        Box::pin(async move { dialog.await.map(|file| file.path().to_path_buf()) })
    }
}
