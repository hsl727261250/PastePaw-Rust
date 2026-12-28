use crate::domain::clip::{Clip, ClipId, ClipQuery, ClipSummary, ContentHash};
use crate::domain::error::DomainResult;
use crate::domain::ports::ClipRepository;

/// SQLite-backed implementation of `ClipRepository`.
#[derive(Default)]
pub struct SqliteClipRepository;

impl ClipRepository for SqliteClipRepository {
    fn list(&self, _query: &ClipQuery) -> DomainResult<Vec<ClipSummary>> {
        Ok(Vec::new())
    }

    fn get(&self, _id: &ClipId) -> DomainResult<Option<Clip>> {
        Ok(None)
    }

    fn find_by_hash(&self, _hash: &ContentHash) -> DomainResult<Option<Clip>> {
        Ok(None)
    }

    fn save(&self, _clip: &Clip) -> DomainResult<()> {
        Ok(())
    }

    fn bump_created_at(&self, _id: &ClipId) -> DomainResult<()> {
        Ok(())
    }

    fn delete(&self, _id: &ClipId) -> DomainResult<Option<String>> {
        Ok(None)
    }

    fn clear_all(&self) -> DomainResult<Vec<String>> {
        Ok(Vec::new())
    }

    fn count(&self) -> DomainResult<usize> {
        Ok(0)
    }
}
