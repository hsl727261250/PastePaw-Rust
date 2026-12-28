use std::sync::{Arc, Mutex};

use crate::domain::clip::ContentHash;
use crate::domain::error::DomainResult;
use crate::domain::ingestion::{CaptureCandidate, IngestionDecision, evaluate_capture};
use crate::domain::ports::{ClipRepository, ImageStore};

#[derive(Default)]
struct IngestionState {
    last_hash: Option<ContentHash>,
    ignore_hash: Option<ContentHash>,
}

/// Coordinates debounced clipboard capture, self-paste suppression, and persistence.
pub struct IngestionCoordinator {
    repo: Arc<dyn ClipRepository>,
    images: Arc<dyn ImageStore>,
    state: Mutex<IngestionState>,
}

impl IngestionCoordinator {
    pub fn new(repo: Arc<dyn ClipRepository>, images: Arc<dyn ImageStore>) -> Self {
        Self {
            repo,
            images,
            state: Mutex::new(IngestionState::default()),
        }
    }

    /// Marks the next matching clipboard change as a self-paste triggered by PastePaw.
    pub fn mark_self_paste(&self, content_hash: ContentHash) {
        let mut guard = self.state.lock().expect("ingestion lock poisoned");
        guard.ignore_hash = Some(content_hash.clone());
        guard.last_hash = Some(content_hash);
    }

    pub fn handle_candidate(&self, candidate: CaptureCandidate) -> DomainResult<IngestionDecision> {
        let existing_id = self
            .repo
            .find_by_hash(&candidate.content_hash)?
            .map(|clip| clip.id);

        let (last_hash, ignore_hash) = {
            let mut guard = self.state.lock().expect("ingestion lock poisoned");
            let prev = (guard.last_hash.clone(), guard.ignore_hash.take());
            guard.last_hash = Some(candidate.content_hash.clone());
            prev
        };

        let decision = evaluate_capture(
            &candidate,
            last_hash.as_ref(),
            ignore_hash.as_ref(),
            existing_id.as_ref(),
        );

        // TODO: persist InsertNew (save image PNG via `self.images` if present) or BumpExisting.
        let _ = &self.images;
        Ok(decision)
    }
}
