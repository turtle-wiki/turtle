//! How Turtle asks the C library's allocator, which Rust allocates through,
//! to hold less memory it no longer uses (docs/memory.md). Only glibc's is
//! told anything; other allocators, such as musl's in the Release archives
//! for Linux, are left as they are.

/// glibc's `M_ARENA_MAX`, from `malloc.h`.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
const M_ARENA_MAX: std::ffi::c_int = -8;

/// The memory pools glibc may keep, for all threads together. By default it
/// keeps up to eight per core, one for each thread that finds the others
/// busy, and holds on to what was freed in each: with many people editing,
/// that tripled what Turtle held, without making it any faster.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
const ARENAS: std::ffi::c_int = 2;

#[cfg(all(target_os = "linux", target_env = "gnu"))]
extern "C" {
    fn mallopt(param: std::ffi::c_int, value: std::ffi::c_int) -> std::ffi::c_int;
    fn malloc_trim(pad: usize) -> std::ffi::c_int;
}

/// Limits the allocator's memory pools, unless whoever runs Turtle set
/// `MALLOC_ARENA_MAX` themselves. Called first thing, before any thread is
/// started: a pool, once made, stays.
pub fn limit_pools() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    if std::env::var_os("MALLOC_ARENA_MAX").is_none() {
        // SAFETY: mallopt only changes the allocator's settings, and is
        // called before any other thread exists.
        unsafe {
            mallopt(M_ARENA_MAX, ARENAS);
        }
    }
}

/// Hands memory freed since to the operating system: for after work that
/// freed much of it in small pieces, which the allocator would otherwise
/// keep for later, so Turtle would go on holding the most it ever took.
pub fn give_back() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: malloc_trim only releases memory the allocator holds free; it
    // touches no memory in use and may be called from any thread.
    unsafe {
        malloc_trim(0);
    }
}
