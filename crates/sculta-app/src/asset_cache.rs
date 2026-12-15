use crossbeam_channel::{Receiver, Sender};
use egui::TextureHandle;
use serde::Serialize;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, Default, Serialize)]
pub struct CacheStats {
    pub entries: usize,
    pub bytes_used: usize,
    pub budget_bytes: usize,
    pub pending_jobs: usize,
    pub hits: u64,
    pub misses: u64,
    pub evictions: u64,
}

enum DecodeKind {
    Thumb,
    Reference,
}

struct DecodeJob {
    key: String,
    path: String,
    kind: DecodeKind,
    max_dim: u32,
}

struct DecodeResult {
    key: String,
    width: u32,
    height: u32,
    rgba: Option<Vec<u8>>,
}

struct CachedTex {
    tex: Option<TextureHandle>,
    bytes: usize,
    last_used: u64,
}

/// Asynchronous worker-backed LRU image cache with strict memory budget.
/// Zero disk I/O or image decoding ever occurs on the UI thread.
pub struct AsyncImageCache {
    job_tx: Sender<DecodeJob>,
    res_rx: Receiver<DecodeResult>,
    entries: HashMap<String, CachedTex>,
    in_flight: HashSet<String>,
    bytes_used: usize,
    budget_bytes: usize,
    clock: u64,
    hits: u64,
    misses: u64,
    evictions: u64,
}

impl AsyncImageCache {
    pub fn new(budget_bytes: usize, wake_ctx: egui::Context) -> Self {
        let (job_tx, job_rx) = crossbeam_channel::unbounded::<DecodeJob>();
        let (res_tx, res_rx) = crossbeam_channel::unbounded::<DecodeResult>();

        for wi in 0..2 {
            let rx = job_rx.clone();
            let tx = res_tx.clone();
            let ctx = wake_ctx.clone();
            let _ = std::thread::Builder::new()
                .name(format!("sculta-img-worker-{wi}"))
                .spawn(move || {
                    while let Ok(job) = rx.recv() {
                        let decoded = image::open(&job.path).ok().map(|img| {
                            let resized = match job.kind {
                                DecodeKind::Thumb => img.thumbnail(job.max_dim, job.max_dim),
                                DecodeKind::Reference => {
                                    if img.width() > job.max_dim || img.height() > job.max_dim {
                                        img.resize(job.max_dim, job.max_dim, image::imageops::FilterType::Triangle)
                                    } else {
                                        img
                                    }
                                }
                            };
                            let rgba = resized.to_rgba8();
                            (rgba.width(), rgba.height(), rgba.into_raw())
                        });
                        let (w, h, rgba) = match decoded {
                            Some((w, h, d)) => (w, h, Some(d)),
                            None => (1, 1, None),
                        };
                        let _ = tx.send(DecodeResult {
                            key: job.key,
                            width: w,
                            height: h,
                            rgba,
                        });
                        ctx.request_repaint();
                    }
                });
        }

        Self {
            job_tx,
            res_rx,
            entries: HashMap::new(),
            in_flight: HashSet::new(),
            bytes_used: 0,
            budget_bytes: budget_bytes.max(8 * 1024 * 1024),
            clock: 0,
            hits: 0,
            misses: 0,
            evictions: 0,
        }
    }

    /// Poll up to `max_uploads` completed images per frame so texture uploads stay hitch-free.
    pub fn poll_uploads(&mut self, ctx: &egui::Context, max_uploads: usize) {
        let mut uploaded = 0usize;
        while uploaded < max_uploads {
            let Ok(res) = self.res_rx.try_recv() else {
                break;
            };
            self.in_flight.remove(&res.key);
            self.clock += 1;

            let (tex, bytes) = if let Some(rgba) = res.rgba {
                let bytes = rgba.len();
                let ci = egui::ColorImage::from_rgba_unmultiplied(
                    [res.width as usize, res.height as usize],
                    &rgba,
                );
                let th = ctx.load_texture(res.key.clone(), ci, egui::TextureOptions::LINEAR);
                (Some(th), bytes)
            } else {
                (None, 0)
            };

            if let Some(prev) = self.entries.insert(
                res.key,
                CachedTex {
                    tex,
                    bytes,
                    last_used: self.clock,
                },
            ) {
                self.bytes_used = self.bytes_used.saturating_sub(prev.bytes);
            }
            self.bytes_used += bytes;
            self.evict_if_needed();
            uploaded += 1;
        }
    }

    fn evict_if_needed(&mut self) {
        while self.bytes_used > self.budget_bytes && !self.entries.is_empty() {
            let oldest = self
                .entries
                .iter()
                .min_by_key(|(_, v)| v.last_used)
                .map(|(k, _)| k.clone());
            if let Some(k) = oldest {
                if let Some(removed) = self.entries.remove(&k) {
                    self.bytes_used = self.bytes_used.saturating_sub(removed.bytes);
                    self.evictions += 1;
                }
            } else {
                break;
            }
        }
    }

    pub fn get_thumb(&mut self, path: &str) -> Option<&TextureHandle> {
        self.get_or_enqueue(path, DecodeKind::Thumb, 192)
    }

    pub fn get_ref(&mut self, path: &str) -> Option<&TextureHandle> {
        self.get_or_enqueue(path, DecodeKind::Reference, 2048)
    }

    fn get_or_enqueue(&mut self, path: &str, kind: DecodeKind, max_dim: u32) -> Option<&TextureHandle> {
        let prefix = match kind {
            DecodeKind::Thumb => "thumb:",
            DecodeKind::Reference => "ref:",
        };
        let key = format!("{prefix}{path}");
        if self.entries.contains_key(&key) {
            self.clock += 1;
            self.hits += 1;
            if let Some(e) = self.entries.get_mut(&key) {
                e.last_used = self.clock;
            }
            return self.entries.get(&key).and_then(|e| e.tex.as_ref());
        }
        self.misses += 1;
        if self.in_flight.insert(key.clone()) {
            let _ = self.job_tx.send(DecodeJob {
                key,
                path: path.to_string(),
                kind,
                max_dim,
            });
        }
        None
    }

    pub fn stats(&self) -> CacheStats {
        CacheStats {
            entries: self.entries.len(),
            bytes_used: self.bytes_used,
            budget_bytes: self.budget_bytes,
            pending_jobs: self.in_flight.len(),
            hits: self.hits,
            misses: self.misses,
            evictions: self.evictions,
        }
    }
}
