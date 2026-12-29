//! Non-blocking background search worker for Guide-Wide and Directory-Wide searches.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use norton_guide::NortonGuide;
use norton_guide::parser::plain_text;
use serde::{Deserialize, Serialize};

use crate::guide_engine::EntryKind;
use crate::search::matcher::{MatchError, TextMatcher};
use crate::storage::RegisteredGuide;

/// Target scope for a background search.
#[derive(Debug, Clone)]
pub enum SearchScope {
    /// Search all entries of a single guide.
    CurrentGuide { title: String, path: PathBuf },
    /// Search all entries across every guide in the Guide Directory.
    Directory(Vec<RegisteredGuide>),
}

/// Parameters for launching a background search job.
#[derive(Debug, Clone)]
pub struct SearchRequest {
    pub query: String,
    pub scope: SearchScope,
    pub case_sensitive: bool,
    pub use_regex: bool,
    pub include_short: bool,
    pub include_long: bool,
}

/// A single matching line discovered during a guide-wide or directory-wide search.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchHit {
    pub guide_path: PathBuf,
    pub guide_title: String,
    pub guide_filename: String,
    pub entry_offset: u64,
    pub entry_kind: EntryKind,
    pub line_index: usize,
    /// Raw Norton Guide line source (preserves `^aXX` colours for rich hit display!).
    pub line_raw: String,
    /// Plain text of the matching line.
    pub line_plain: String,
}

/// Streaming events emitted by the background search thread.
#[derive(Debug, Clone)]
pub enum SearchEvent {
    Progress {
        job_id: u64,
        guides_done: usize,
        guides_total: usize,
        entries_scanned: usize,
        current_guide: String,
    },
    HitBatch {
        job_id: u64,
        hits: Vec<SearchHit>,
    },
    GuideError {
        job_id: u64,
        guide_title: String,
        message: String,
    },
    Finished {
        job_id: u64,
        elapsed_ms: u64,
        entries_scanned: usize,
        total_hits: usize,
        cancelled: bool,
    },
}

/// Manages an active background search thread with instant cancellation and live UI repainting.
pub struct SearchManager {
    next_job_id: u64,
    active_job_id: Option<u64>,
    cancel_flag: Option<Arc<AtomicBool>>,
    rx: Option<Receiver<SearchEvent>>,
}

impl Default for SearchManager {
    fn default() -> Self {
        Self::new()
    }
}

impl SearchManager {
    pub fn new() -> Self {
        Self {
            next_job_id: 1,
            active_job_id: None,
            cancel_flag: None,
            rx: None,
        }
    }

    /// True while a background search thread is running.
    pub fn is_running(&self) -> bool {
        self.active_job_id.is_some()
    }

    /// Active job ID, if any.
    pub fn active_job_id(&self) -> Option<u64> {
        self.active_job_id
    }

    /// Cancel any running search immediately (non-blocking).
    pub fn stop(&mut self) {
        if let Some(flag) = self.cancel_flag.take() {
            flag.store(true, Ordering::Relaxed);
        }
        self.active_job_id = None;
    }

    /// Start a new background search, cancelling any previous in-flight search.
    /// Accepts an optional `repaint` callback (typically `move || ctx.request_repaint()`).
    pub fn start(
        &mut self,
        request: SearchRequest,
        repaint: impl Fn() + Send + Sync + 'static,
    ) -> Result<u64, MatchError> {
        let matcher =
            TextMatcher::compile(&request.query, request.case_sensitive, request.use_regex)?;

        self.stop();

        let job_id = self.next_job_id;
        self.next_job_id = self.next_job_id.saturating_add(1);

        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();

        self.active_job_id = Some(job_id);
        self.cancel_flag = Some(Arc::clone(&cancel));
        self.rx = Some(rx);

        let repaint = Arc::new(repaint);
        thread::spawn(move || {
            run_search_worker(job_id, request, matcher, cancel, tx, repaint);
        });

        Ok(job_id)
    }

    /// Drain all pending events from the background worker without blocking.
    pub fn poll(&mut self) -> Vec<SearchEvent> {
        let mut events = Vec::new();
        let mut finished = false;

        if let Some(rx) = &self.rx {
            while let Ok(ev) = rx.try_recv() {
                let matches_active = match &ev {
                    SearchEvent::Progress { job_id, .. }
                    | SearchEvent::HitBatch { job_id, .. }
                    | SearchEvent::GuideError { job_id, .. }
                    | SearchEvent::Finished { job_id, .. } => self.active_job_id == Some(*job_id),
                };
                if matches_active {
                    if matches!(ev, SearchEvent::Finished { .. }) {
                        finished = true;
                    }
                    events.push(ev);
                }
            }
        }

        if finished {
            self.active_job_id = None;
            self.cancel_flag = None;
            self.rx = None;
        }

        events
    }
}

fn run_search_worker(
    job_id: u64,
    request: SearchRequest,
    matcher: TextMatcher,
    cancel: Arc<AtomicBool>,
    tx: Sender<SearchEvent>,
    repaint: Arc<dyn Fn() + Send + Sync>,
) {
    const BATCH_LIMIT: usize = 32;
    const FLUSH_INTERVAL: Duration = Duration::from_millis(50);

    let start = Instant::now();
    let targets: Vec<(String, PathBuf)> = match request.scope {
        SearchScope::CurrentGuide { title, path } => vec![(title, path)],
        SearchScope::Directory(guides) => guides
            .into_iter()
            .map(|g| (g.display_title().to_string(), g.path))
            .collect(),
    };

    let guides_total = targets.len();
    let mut entries_scanned = 0usize;
    let mut total_hits = 0usize;
    let mut batch: Vec<SearchHit> = Vec::with_capacity(BATCH_LIMIT);
    let mut last_flush = Instant::now();

    for (idx, (title, path)) in targets.into_iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }

        let _ = tx.send(SearchEvent::Progress {
            job_id,
            guides_done: idx,
            guides_total,
            entries_scanned,
            current_guide: title.clone(),
        });
        repaint();

        let filename = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());

        let mut guide = match NortonGuide::open(&path) {
            Ok(g) => g,
            Err(err) => {
                let _ = tx.send(SearchEvent::GuideError {
                    job_id,
                    guide_title: title,
                    message: err.to_string(),
                });
                repaint();
                continue;
            }
        };

        let Ok(iter) = guide.entries() else {
            continue;
        };

        for entry_res in iter {
            if cancel.load(Ordering::Relaxed) {
                break;
            }

            let entry = match entry_res {
                Ok(e) => e,
                Err(_) => break,
            };

            entries_scanned += 1;

            let kind = EntryKind::from_entry(&entry);
            let want_entry = match kind {
                EntryKind::Short => request.include_short,
                EntryKind::Long => request.include_long,
            };

            if want_entry {
                for (line_index, line_raw) in entry.lines().iter().enumerate() {
                    let line_plain = plain_text(line_raw);
                    if matcher.is_match(&line_plain) {
                        total_hits += 1;
                        batch.push(SearchHit {
                            guide_path: path.clone(),
                            guide_title: title.clone(),
                            guide_filename: filename.clone(),
                            entry_offset: entry.offset(),
                            entry_kind: kind,
                            line_index,
                            line_raw: line_raw.clone(),
                            line_plain,
                        });

                        if batch.len() >= BATCH_LIMIT {
                            let flushed = std::mem::take(&mut batch);
                            let _ = tx.send(SearchEvent::HitBatch {
                                job_id,
                                hits: flushed,
                            });
                            last_flush = Instant::now();
                            repaint();
                        }
                    }
                }
            }

            if last_flush.elapsed() >= FLUSH_INTERVAL {
                if !batch.is_empty() {
                    let flushed = std::mem::take(&mut batch);
                    let _ = tx.send(SearchEvent::HitBatch {
                        job_id,
                        hits: flushed,
                    });
                }
                let _ = tx.send(SearchEvent::Progress {
                    job_id,
                    guides_done: idx,
                    guides_total,
                    entries_scanned,
                    current_guide: title.clone(),
                });
                last_flush = Instant::now();
                repaint();
            }
        }
    }

    if !batch.is_empty() {
        let _ = tx.send(SearchEvent::HitBatch {
            job_id,
            hits: batch,
        });
    }

    let _ = tx.send(SearchEvent::Finished {
        job_id,
        elapsed_ms: start.elapsed().as_millis() as u64,
        entries_scanned,
        total_hits,
        cancelled: cancel.load(Ordering::Relaxed),
    });
    repaint();
}
