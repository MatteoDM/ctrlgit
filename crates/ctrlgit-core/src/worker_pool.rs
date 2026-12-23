//! The same read of many things, a few at a time: one thread a submodule was 600 threads at once.

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

/// How many threads [`map`] starts at most: each waits for the disk or for a git process more
/// than it computes.
const THREADS: usize = 8;

/// `read` of each of `items`, in their order, on at most [`THREADS`] threads (on the caller's
/// alone for one item). A panic of `read` is the caller's.
pub(crate) fn map<T: Sync, R: Send>(items: &[T], read: impl Fn(&T) -> R + Sync) -> Vec<R> {
    map_on(THREADS, items, read)
}

/// [`map`] on at most `threads` threads.
pub(crate) fn map_on<T: Sync, R: Send>(
    threads: usize,
    items: &[T],
    read: impl Fn(&T) -> R + Sync,
) -> Vec<R> {
    if items.len() <= 1 || threads <= 1 {
        return items.iter().map(read).collect();
    }
    let next = AtomicUsize::new(0);
    let done: Mutex<Vec<(usize, R)>> = Mutex::new(Vec::with_capacity(items.len()));
    std::thread::scope(|scope| {
        for _ in 0..threads.min(items.len()) {
            scope.spawn(|| {
                while let Some((at, item)) = {
                    let at = next.fetch_add(1, Ordering::Relaxed);
                    items.get(at).map(|item| (at, item))
                } {
                    let answer = read(item);
                    done.lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .push((at, answer));
                }
            });
        }
    });
    let mut done = done.into_inner().unwrap_or_else(|e| e.into_inner());
    done.sort_by_key(|(at, _)| *at);
    done.into_iter().map(|(_, answer)| answer).collect()
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    #[test]
    fn repo_refresh__the_submodules_are_read_in_order_on_a_few_threads() {
        let running = std::sync::atomic::AtomicUsize::new(0);
        let most = std::sync::atomic::AtomicUsize::new(0);
        let items: Vec<usize> = (0..200).collect();
        let order = std::sync::atomic::Ordering::SeqCst;
        let read = super::map(&items, |item| {
            let now = running.fetch_add(1, order) + 1;
            most.fetch_max(now, order);
            std::thread::yield_now();
            running.fetch_sub(1, order);
            item * 2
        });
        assert_eq!(read, items.iter().map(|i| i * 2).collect::<Vec<_>>());
        assert!(most.load(order) <= super::THREADS);
    }
}
