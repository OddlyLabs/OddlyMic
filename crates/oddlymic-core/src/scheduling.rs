//! Keep short audio work on Windows' multimedia scheduler, without process-wide priority changes.
use windows_sys::Win32::{
    Foundation::HANDLE,
    System::Threading::{AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW},
};

/// Must be created and dropped on the worker thread it registers. HANDLE is not Send.
#[must_use]
pub struct AudioThread(HANDLE);

impl AudioThread {
    pub fn enter() -> Self {
        let mut index = 0;
        // The UTF-16 task name and output pointer remain valid for the synchronous call.
        let handle = unsafe { AvSetMmThreadCharacteristicsW(windows_sys::w!("Audio"), &mut index) };
        if handle.is_null() {
            eprintln!(
                "Multimedia audio scheduling unavailable: {}",
                std::io::Error::last_os_error()
            );
        }
        Self(handle)
    }
}

impl Drop for AudioThread {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // Restore this thread's original scheduling before it exits.
            unsafe { AvRevertMmThreadCharacteristics(self.0) };
        }
    }
}
