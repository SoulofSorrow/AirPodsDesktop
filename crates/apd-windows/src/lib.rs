//! Windows access for AirPodsDesktop: Bluetooth LE advertisements, paired devices and their
//! connection, media sessions and the settings of the Qt version.
//!
//! Every call blocks; run them on worker threads, never on the UI thread.
#![cfg(windows)]

pub mod advertisement;
pub mod audio;
pub mod devices;
pub mod legacy;
pub mod media;
pub mod taskbar;
pub mod window;

use windows::Win32::System::Com::CoIncrementMTAUsage;

pub use windows::core::Error as WinError;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Windows API call failed: {0}")]
    Windows(#[from] WinError),
    #[error("no audio output is named after {0}")]
    NoOutput(String),
    #[error("cannot start a thread: {0}")]
    Thread(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

/// Keeps a multithreaded COM apartment alive for the whole process, so that WinRT can be used
/// from any thread that did not initialize COM itself. Call once at startup.
pub fn init() -> Result<()> {
    // SAFETY: plain FFI call without arguments; the cookie is intentionally never released.
    unsafe { CoIncrementMTAUsage() }.map(|_| ()).map_err(Error::from)
}
