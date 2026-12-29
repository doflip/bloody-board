//! Frees the data file after the core has trapped in the middle of a write.
//!
//! A trap leaves the core's connection as it was, with the lock on writing, and what the core has in
//! memory can't be trusted to roll anything back. SQLite is made for a program that ends in the middle
//! of a transaction: the system drops its lock then, and the next writer passes over what was never
//! committed. This does the same while the window stays open.

use std::os::fd::RawFd;

use crate::bridge::file_at;

/// The bytes of the `-shm` file that SQLite locks to write, to move the log into the data file, and to
/// recover the log.
const WRITE: i64 = 120;
const WRITE_LOCKS: i64 = 3;

/// Drops the write lock that this program holds on the data file at `location`. Only for a connection
/// that is lost and that was the only one here to write.
pub fn free(location: &str) {
    let real = std::fs::canonicalize(location);
    let index = real
        .ok()
        .and_then(|path| Some(format!("{}-shm", path.to_str()?)));
    let Some(index) = index.and_then(|path| file_at(&path)) else {
        return;
    };
    let Ok(open) = std::fs::read_dir("/proc/self/fd") else {
        return;
    };
    let numbers = open
        .flatten()
        .filter_map(|entry| entry.file_name().to_str()?.parse().ok());
    for fd in numbers.collect::<Vec<RawFd>>() {
        if file_at(&format!("/proc/self/fd/{fd}")) != Some(index) {
            continue;
        }
        let info = std::fs::read_to_string(format!("/proc/self/fdinfo/{fd}")).unwrap_or_default();
        if !info.lines().any(is_write_lock) {
            continue;
        }
        // SAFETY: all zeros is a valid `flock`, and it outlives the call. The descriptor belongs to the
        // lost connection, which nobody uses or closes any more.
        unsafe {
            let mut lock: libc::flock = std::mem::zeroed();
            lock.l_type = libc::F_UNLCK as _;
            lock.l_whence = libc::SEEK_SET as _;
            lock.l_start = WRITE;
            lock.l_len = WRITE_LOCKS;
            libc::fcntl(fd, libc::F_OFD_SETLK, &lock);
        }
    }
}

/// Whether a line of `fdinfo` is the lock on writing: `lock: 1: OFDLCK ADVISORY WRITE -1 00:2d:77 120 120`.
fn is_write_lock(line: &str) -> bool {
    let words: Vec<&str> = line.split_whitespace().collect();
    let ["lock:", _, "OFDLCK", _, "WRITE", .., first, last] = words[..] else {
        return false;
    };
    let (Ok(first), last) = (first.parse::<i64>(), last.parse().unwrap_or(i64::MAX)) else {
        return false;
    };
    (first..=last).contains(&WRITE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_lock_on_writing_counts() {
        let line = |rest: &str| is_write_lock(&format!("lock:\t1: OFDLCK  ADVISORY  {rest}"));
        assert!(line("WRITE -1 00:2d:77 120 120"));
        assert!(line("WRITE -1 00:2d:77 0 EOF"));
        assert!(!line("READ -1 00:2d:77 120 120"));
        assert!(!line("WRITE -1 00:2d:77 124 124"));
        assert!(!is_write_lock("pos:\t0"));
    }
}
