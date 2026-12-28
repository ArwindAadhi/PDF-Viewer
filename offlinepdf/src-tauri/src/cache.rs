//! Rendered-page caches: bounded memory, bounded disk.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

struct Entry {
    data: Arc<Vec<u8>>,
    used: u64,
}
#[derive(Default)]
struct Inner {
    map: HashMap<String, Entry>,
    bytes: usize,
    tick: u64,
    hits: u64,
    misses: u64,
    evicted: u64,
}
/// Least-recently-used byte cache.
pub struct MemCache {
    inner: Mutex<Inner>,
    limit: AtomicU64,
}
#[derive(serde::Serialize)]
pub struct CacheStats {
    pub bytes: usize,
    pub limit: u64,
    pub entries: usize,
    pub hits: u64,
    pub misses: u64,
    pub evicted: u64,
}
impl MemCache {
    pub fn new(limit: u64) -> Self {
        MemCache {
            inner: Mutex::default(),
            limit: AtomicU64::new(limit),
        }
    }
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn get(&self, key: &str) -> Option<Arc<Vec<u8>>> {
        let mut g = self.lock();
        g.tick += 1;
        let t = g.tick;
        let hit = g.map.get_mut(key).map(|e| {
            e.used = t;
            e.data.clone()
        });
        if hit.is_some() {
            g.hits += 1
        } else {
            g.misses += 1
        }
        hit
    }
    pub fn put(&self, key: String, data: Arc<Vec<u8>>) {
        let limit = self.limit.load(Ordering::Relaxed) as usize;
        if data.len() > limit / 2 {
            return;
        }
        let mut g = self.lock();
        g.tick += 1;
        let used = g.tick;
        g.bytes += data.len();
        if let Some(old) = g.map.insert(key, Entry { data, used }) {
            g.bytes -= old.data.len();
        }
        Self::trim(&mut g, limit);
    }
    fn trim(g: &mut Inner, limit: usize) {
        while g.bytes > limit {
            let Some(k) = g.map.iter().min_by_key(|e| e.1.used).map(|e| e.0.clone()) else {
                break;
            };
            g.bytes -= g.map.remove(&k).map_or(0, |e| e.data.len());
            g.evicted += 1;
        }
    }
    pub fn set_limit(&self, limit: u64) {
        self.limit.store(limit, Ordering::Relaxed);
        Self::trim(&mut self.lock(), limit as usize);
    }
    pub fn drop_prefix(&self, prefix: &str) {
        let mut g = self.lock();
        let gone: usize = g
            .map
            .iter()
            .filter(|e| e.0.starts_with(prefix))
            .map(|e| e.1.data.len())
            .sum();
        g.map.retain(|k, _| !k.starts_with(prefix));
        g.bytes -= gone;
    }
    pub fn stats(&self) -> CacheStats {
        let g = self.lock();
        CacheStats {
            bytes: g.bytes,
            limit: self.limit.load(Ordering::Relaxed),
            entries: g.map.len(),
            hits: g.hits,
            misses: g.misses,
            evicted: g.evicted,
        }
    }
}

/// Small files in one folder that only this app writes.
pub struct DiskCache {
    dir: PathBuf,
}
impl DiskCache {
    pub fn new(dir: PathBuf) -> Self {
        let _ = std::fs::create_dir_all(&dir);
        DiskCache { dir }
    }
    pub fn path(&self, key: &str) -> PathBuf {
        self.dir.join(format!(
            "{}.jpg",
            &blake3::hash(key.as_bytes()).to_hex()[..32]
        ))
    }
    pub fn get(&self, key: &str) -> Option<Vec<u8>> {
        std::fs::read(self.path(key)).ok()
    }
    pub fn put(&self, key: &str, data: &[u8]) {
        let p = self.path(key);
        let tmp = p.with_extension(
            format!("{:?}.tmp", std::thread::current().id()).replace(['(', ')'], ""),
        );
        if std::fs::write(&tmp, data).is_ok() && std::fs::rename(&tmp, &p).is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
    }
    fn files(&self) -> Vec<(PathBuf, u64, std::time::SystemTime)> {
        let ours = |p: &Path| p.extension().is_some_and(|e| e == "jpg" || e == "tmp");
        std::fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|f| ours(&f.path()))
            .filter_map(|f| {
                f.metadata().ok().map(|m| {
                    (
                        f.path(),
                        m.len(),
                        m.modified().unwrap_or(std::time::UNIX_EPOCH),
                    )
                })
            })
            .collect()
    }
    pub fn size(&self) -> u64 {
        self.files().iter().map(|f| f.1).sum()
    }
    /// Deletes the oldest files until the folder fits.
    pub fn trim(&self, limit: u64) {
        let mut f = self.files();
        f.sort_by_key(|x| x.2);
        let mut total: u64 = f.iter().map(|x| x.1).sum();
        for (p, n, _) in f {
            if total <= limit {
                break;
            }
            if std::fs::remove_file(p).is_ok() {
                total -= n;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn evicts_least_recently_used_within_the_limit() {
        let c = MemCache::new(100);
        for k in ["a", "b", "c"] {
            c.put(k.into(), Arc::new(vec![0; 30]));
        }
        c.get("a");
        c.put("d".into(), Arc::new(vec![0; 30]));
        assert!(c.get("a").is_some() && c.get("b").is_none() && c.get("d").is_some());
        c.put("huge".into(), Arc::new(vec![0; 80]));
        assert!(c.get("huge").is_none() && c.stats().bytes <= 100);
        c.set_limit(30);
        assert_eq!((c.stats().entries, c.stats().bytes), (1, 30));
        c.drop_prefix("d");
        c.drop_prefix("a");
        assert_eq!(c.stats().bytes, 0);
    }
    #[test]
    fn disk_cache_trims_only_its_own_files() {
        let d = std::env::temp_dir().join(format!("ofpdf-disk-{}", std::process::id()));
        let c = DiskCache::new(d.clone());
        c.put("x", &[1; 50]);
        c.put("y", &[1; 50]);
        std::fs::write(d.join("keep.pdf"), b"user").unwrap();
        assert_eq!((c.get("x").unwrap().len(), c.size()), (50, 100));
        c.trim(0);
        assert!(c.size() == 0 && d.join("keep.pdf").exists());
        let _ = std::fs::remove_dir_all(d);
    }
}
