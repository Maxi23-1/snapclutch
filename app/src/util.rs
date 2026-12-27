use std::{
    sync::{Mutex, MutexGuard, PoisonError},
    time::{SystemTime, UNIX_EPOCH},
};

pub type Id = String;

/// A panic in one command must not take the rest of the app down with it.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_millis() as u64)
}

pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).expect("the system provides random numbers");
    bytes
}

/// Short, and long enough to never repeat in one library.
pub fn new_id() -> Id {
    const LETTERS: &[u8; 32] = b"abcdefghijkmnpqrstuvwxyz23456789";
    random_bytes::<10>()
        .iter()
        .map(|byte| LETTERS[*byte as usize % LETTERS.len()] as char)
        .collect()
}

/// Ids become file names, so one read from a file or a request is checked first.
pub fn is_safe_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

/// Runs `work` on a thread of its own and tells nobody if it cannot be started.
pub fn aside(name: &str, work: impl FnOnce() + Send + 'static) {
    let _ = std::thread::Builder::new().name(name.into()).spawn(work);
}

/// A folder for one test, gone when it is dropped.
#[cfg(test)]
pub struct TestFolder(pub std::path::PathBuf);

#[cfg(test)]
impl TestFolder {
    pub fn new() -> Self {
        let folder = std::env::temp_dir().join(format!("snapclutch-test-{}", new_id()));
        std::fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }
}

#[cfg(test)]
impl Drop for TestFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_safe_and_differ() {
        let (a, b) = (new_id(), new_id());
        assert!(is_safe_id(&a) && a != b);
        assert!(!is_safe_id("../x") && !is_safe_id("") && !is_safe_id("a.b"));
    }
}
