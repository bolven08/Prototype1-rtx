use std::cell::UnsafeCell;
use std::ops::{Deref, DerefMut};
use std::sync::Once;
use windows_sys::Win32::System::Threading::{
    AcquireSRWLockExclusive, AcquireSRWLockShared, EnterCriticalSection,
    InitializeCriticalSection, LeaveCriticalSection, ReleaseSRWLockExclusive,
    ReleaseSRWLockShared, CRITICAL_SECTION, SRWLOCK, SRWLOCK_INIT,
};

/// Zero-allocation Windows SRWLOCK wrapper suitable for `static` globals.
pub struct SrwLock<T> {
    lock: UnsafeCell<SRWLOCK>,
    data: UnsafeCell<T>,
}

unsafe impl<T: Send> Send for SrwLock<T> {}
unsafe impl<T: Send> Sync for SrwLock<T> {}

impl<T> SrwLock<T> {
    pub const fn new(value: T) -> Self {
        Self {
            lock: UnsafeCell::new(SRWLOCK_INIT),
            data: UnsafeCell::new(value),
        }
    }

    #[inline]
    pub fn write(&self) -> SrwWriteGuard<'_, T> {
        unsafe { AcquireSRWLockExclusive(self.lock.get()) };
        SrwWriteGuard { lock: self }
    }

    #[inline]
    pub fn read(&self) -> SrwReadGuard<'_, T> {
        unsafe { AcquireSRWLockShared(self.lock.get()) };
        SrwReadGuard { lock: self }
    }
}

pub struct SrwWriteGuard<'a, T> {
    lock: &'a SrwLock<T>,
}

impl<T> Deref for SrwWriteGuard<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        unsafe { &*self.lock.data.get() }
    }
}

impl<T> DerefMut for SrwWriteGuard<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        unsafe { &mut *self.lock.data.get() }
    }
}

impl<T> Drop for SrwWriteGuard<'_, T> {
    fn drop(&mut self) {
        unsafe { ReleaseSRWLockExclusive(self.lock.lock.get()) };
    }
}

pub struct SrwReadGuard<'a, T> {
    lock: &'a SrwLock<T>,
}

impl<T> Deref for SrwReadGuard<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        unsafe { &*self.lock.data.get() }
    }
}

impl<T> Drop for SrwReadGuard<'_, T> {
    fn drop(&mut self) {
        unsafe { ReleaseSRWLockShared(self.lock.lock.get()) };
    }
}

/// Reentrant mutex backed by Win32 `CRITICAL_SECTION` (equivalent to `std::recursive_mutex`).
pub struct RecursiveMutex {
    init: Once,
    cs: UnsafeCell<CRITICAL_SECTION>,
}

unsafe impl Send for RecursiveMutex {}
unsafe impl Sync for RecursiveMutex {}

impl RecursiveMutex {
    pub const fn new() -> Self {
        Self {
            init: Once::new(),
            cs: UnsafeCell::new(unsafe { std::mem::zeroed() }),
        }
    }

    #[inline]
    pub fn lock(&self) -> RecursiveGuard<'_> {
        self.init.call_once(|| unsafe {
            InitializeCriticalSection(self.cs.get());
        });
        unsafe { EnterCriticalSection(self.cs.get()) };
        RecursiveGuard { mutex: self }
    }
}

pub struct RecursiveGuard<'a> {
    mutex: &'a RecursiveMutex,
}

impl Drop for RecursiveGuard<'_> {
    fn drop(&mut self) {
        unsafe { LeaveCriticalSection(self.mutex.cs.get()) };
    }
}
