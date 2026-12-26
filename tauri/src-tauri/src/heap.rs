//! Keeps glibc from holding on to freed memory. Left alone, it opens a separate heap for each
//! thread, and what a scan or a cover needed for a moment stays counted as used.

/// To be called before any other thread starts.
pub fn limit() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    unsafe {
        libc::mallopt(libc::M_ARENA_MAX, 2);
        // Setting it also stops glibc from raising it after each large block.
        libc::mallopt(libc::M_MMAP_THRESHOLD, 128 * 1024);
        libc::mallopt(libc::M_TRIM_THRESHOLD, 128 * 1024);
    }
}

/// Gives freed memory back to the system, after work that used a lot of it.
pub fn release() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    unsafe {
        libc::malloc_trim(0);
    }
}
