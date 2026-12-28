use crate::Ctx;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard};

type Work = Box<dyn FnOnce(&mut Ctx) + Send>;
pub(crate) struct Job {
    pub prio: u8,
    pub run: Work,
}

#[derive(Default)]
struct Inner {
    jobs: BTreeMap<(u8, u64), Work>,
    seq: u64,
}

/// Priority queue; equal priorities run in submission order.
pub(crate) struct Queue {
    inner: Mutex<Inner>,
    ready: Condvar,
    top: AtomicU8,
}
impl Default for Queue {
    fn default() -> Self {
        Queue {
            inner: Mutex::default(),
            ready: Condvar::new(),
            top: AtomicU8::new(u8::MAX),
        }
    }
}
impl Queue {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn push(&self, prio: u8, run: Work) {
        let mut g = self.lock();
        g.seq += 1;
        let seq = g.seq;
        g.jobs.insert((prio, seq), run);
        self.sync(&g);
        self.ready.notify_one();
    }
    /// Best waiting priority, readable without locking (polled from render callbacks).
    pub fn top(&self) -> u8 {
        self.top.load(Ordering::Relaxed)
    }
    fn sync(&self, g: &Inner) {
        self.top.store(
            g.jobs.keys().next().map_or(u8::MAX, |k| k.0),
            Ordering::Relaxed,
        );
    }
    fn take(&self, g: &mut Inner) -> Option<Job> {
        let ((prio, _), run) = g.jobs.pop_first()?;
        self.sync(g);
        Some(Job { prio, run })
    }
    pub fn pop_wait(&self) -> Job {
        let mut g = self.lock();
        loop {
            if let Some(j) = self.take(&mut g) {
                return j;
            }
            g = self.ready.wait(g).unwrap_or_else(|e| e.into_inner());
        }
    }
    pub fn pop_above(&self, prio: u8) -> Option<Job> {
        let mut g = self.lock();
        if g.jobs.keys().next().is_some_and(|k| k.0 < prio) {
            self.take(&mut g)
        } else {
            None
        }
    }
}
