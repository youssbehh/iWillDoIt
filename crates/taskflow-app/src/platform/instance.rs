//! Instance unique : un mutex nommé ; la seconde instance réveille la
//! première via un événement nommé puis se termine.

#[cfg(windows)]
mod imp {
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
    use windows_sys::Win32::System::Threading::{
        CreateEventW, CreateMutexW, OpenEventW, SetEvent, WaitForSingleObject, EVENT_MODIFY_STATE, INFINITE,
    };

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    const MUTEX: &str = "Local\\TaskFlow.SingleInstance";
    const EVENT: &str = "Local\\TaskFlow.Show";

    pub struct Guard {
        mutex: HANDLE,
        event: HANDLE,
    }

    unsafe impl Send for Guard {}

    impl Drop for Guard {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.event);
                CloseHandle(self.mutex);
            }
        }
    }

    /// `Some` si nous sommes la première instance, sinon signale l'instance existante.
    pub fn acquire() -> Option<Guard> {
        unsafe {
            let mutex = CreateMutexW(std::ptr::null(), 0, wide(MUTEX).as_ptr());
            if mutex.is_null() {
                return Some(Guard { mutex, event: std::ptr::null_mut() });
            }
            if GetLastError() == ERROR_ALREADY_EXISTS {
                let ev = OpenEventW(EVENT_MODIFY_STATE, 0, wide(EVENT).as_ptr());
                if !ev.is_null() {
                    SetEvent(ev);
                    CloseHandle(ev);
                }
                CloseHandle(mutex);
                return None;
            }
            let event = CreateEventW(std::ptr::null(), 0, 0, wide(EVENT).as_ptr());
            Some(Guard { mutex, event })
        }
    }

    impl Guard {
        /// Appelle `on_show` (depuis un thread dédié) à chaque relance de l'application.
        pub fn listen(&self, on_show: impl Fn() + Send + 'static) {
            let ev = self.event as usize;
            if ev == 0 {
                return;
            }
            std::thread::Builder::new()
                .name("taskflow-instance".into())
                .spawn(move || loop {
                    let r = unsafe { WaitForSingleObject(ev as HANDLE, INFINITE) };
                    if r != 0 {
                        break;
                    }
                    on_show();
                })
                .ok();
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub struct Guard;
    pub fn acquire() -> Option<Guard> {
        Some(Guard)
    }
    impl Guard {
        pub fn listen(&self, _on_show: impl Fn() + Send + 'static) {}
    }
}

pub use imp::{acquire, Guard};
