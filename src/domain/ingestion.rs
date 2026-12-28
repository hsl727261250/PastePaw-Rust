use crate::domain::clip::{ClipContent, ClipId, ContentHash};

/// Raw clipboard snapshot delivered to ingestion policy evaluation.
#[derive(Debug, Clone)]
pub struct CaptureCandidate {
    pub content: ClipContent,
    pub content_hash: ContentHash,
    pub image_bytes: Option<Vec<u8>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IgnoreReason {
    UnchangedHash,
    SelfPasteSuppressed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IngestionDecision {
    Ignore(IgnoreReason),
    BumpExisting(ClipId),
    InsertNew,
}

/// Minimal Phase 1 capture rules:
/// 1. Ignore if identical to the last observed content hash.
/// 2. Ignore if it matches a self-paste triggered by PastePaw.
/// 3. Bump existing clip if the hash already exists; otherwise insert a new clip.
pub fn evaluate_capture(
    candidate: &CaptureCandidate,
    last_hash: Option<&ContentHash>,
    ignore_hash: Option<&ContentHash>,
    existing_clip_id: Option<&ClipId>,
) -> IngestionDecision {
    if last_hash == Some(&candidate.content_hash) {
        return IngestionDecision::Ignore(IgnoreReason::UnchangedHash);
    }

    if ignore_hash == Some(&candidate.content_hash) {
        return IngestionDecision::Ignore(IgnoreReason::SelfPasteSuppressed);
    }

    match existing_clip_id {
        Some(id) => IngestionDecision::BumpExisting(id.clone()),
        None => IngestionDecision::InsertNew,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_candidate(hash: &str) -> CaptureCandidate {
        CaptureCandidate {
            content: ClipContent::Text("hello".to_string()),
            content_hash: ContentHash(hash.to_string()),
            image_bytes: None,
        }
    }

    #[test]
    fn ignores_unchanged_hash() {
        let candidate = text_candidate("abc");
        assert_eq!(
            evaluate_capture(&candidate, Some(&candidate.content_hash), None, None),
            IngestionDecision::Ignore(IgnoreReason::UnchangedHash)
        );
    }

    #[test]
    fn suppresses_self_paste() {
        let candidate = text_candidate("abc");
        assert_eq!(
            evaluate_capture(&candidate, None, Some(&candidate.content_hash), None),
            IngestionDecision::Ignore(IgnoreReason::SelfPasteSuppressed)
        );
    }

    #[test]
    fn bumps_existing_clip_when_hash_matches() {
        let candidate = text_candidate("abc");
        let id = ClipId("clip-1".to_string());
        assert_eq!(
            evaluate_capture(&candidate, None, None, Some(&id)),
            IngestionDecision::BumpExisting(id)
        );
    }

    #[test]
    fn inserts_new_clip_when_unseen() {
        let candidate = text_candidate("abc");
        assert_eq!(
            evaluate_capture(&candidate, None, None, None),
            IngestionDecision::InsertNew
        );
    }
}
