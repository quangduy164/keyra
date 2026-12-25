//! A high-resolution wake-up only while a direction or scroll key is held.
use std::ptr::null;
use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE, WAIT_FAILED, WAIT_OBJECT_0},
    System::Threading::*,
    UI::WindowsAndMessaging::*,
};

pub struct FrameClock {
    handle: HANDLE,
    period: u32,
}

impl FrameClock {
    pub fn new() -> Self {
        // SAFETY: private unnamed auto-reset timer. Older Windows builds can
        // reject HIGH_RESOLUTION; the timed message wait remains usable.
        let handle = unsafe {
            CreateWaitableTimerExW(
                null(),
                null(),
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS,
            )
        };
        Self { handle, period: 0 }
    }

    pub fn set(&mut self, ms: u32) {
        if self.period == ms {
            return;
        }
        self.period = ms;
        self.arm();
    }

    fn arm(&mut self) {
        let ms = self.period;
        if self.handle.is_null() {
            return;
        }
        // SAFETY: owned timer; relative due times are negative 100 ns units.
        unsafe {
            if ms == 0 {
                CancelWaitableTimer(self.handle);
            } else if SetWaitableTimer(
                self.handle,
                &(-10000 * i64::from(ms)),
                // Periodic timers can round subsequent wakes to a system tick.
                // Re-arm a relative one-shot for each active frame instead.
                0,
                None,
                null(),
                0,
            ) == 0
            {
                CloseHandle(self.handle);
                self.handle = std::ptr::null_mut();
            }
        }
    }

    pub fn active(&self) -> bool {
        self.period != 0
    }

    pub fn wait(&mut self) -> std::io::Result<bool> {
        let count = u32::from(!self.handle.is_null());
        // SAFETY: the handle remains owned during this non-alertable wait.
        let result = unsafe {
            MsgWaitForMultipleObjectsEx(
                count,
                &self.handle,
                if count == 0 { self.period } else { INFINITE },
                QS_ALLINPUT,
                MWMO_INPUTAVAILABLE,
            )
        };
        if result == WAIT_FAILED {
            return Err(std::io::Error::last_os_error());
        }
        let due = result != WAIT_OBJECT_0 + count;
        if due {
            self.arm();
        }
        Ok(due)
    }
}

impl Drop for FrameClock {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe {
                CloseHandle(self.handle);
            }
        }
    }
}
