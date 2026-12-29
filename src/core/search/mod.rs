//! Single-partition pre-lowercased search index using `memmem` with bounded subsequence fallback.

use memchr::memmem;

use crate::core::clip::Clip;

#[derive(Debug, Clone)]
pub struct SearchEntry {
    content_lower: String,
    source_app_lower: String,
}

impl SearchEntry {
    fn from_clip(clip: &Clip) -> Self {
        Self {
            content_lower: clip.content.to_lowercase(),
            source_app_lower: clip.source_app.to_lowercase(),
        }
    }
}

/// Parallel lowercase index owned by one `ClipList` (never aggregated across partitions).
#[derive(Debug, Default)]
pub struct SearchIndex {
    entries: Vec<SearchEntry>,
}

impl SearchIndex {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    pub fn from_clips(clips: &[Clip]) -> Self {
        let entries = clips.iter().map(SearchEntry::from_clip).collect();
        Self { entries }
    }

    pub fn push(&mut self, clip: &Clip) {
        self.entries.push(SearchEntry::from_clip(clip));
    }

    pub fn remove(&mut self, idx: usize) {
        self.entries.remove(idx);
    }

    pub fn update_source_app(&mut self, idx: usize, source_app: &str) {
        self.entries[idx].source_app_lower = source_app.to_lowercase();
    }

    /// Searches strictly within the paired `clips` slice:
    /// - Outer whitespace is trimmed; empty queries skip matching and return default order.
    /// - Queries containing internal whitespace run contiguous literal phrase matching.
    /// - Single-word queries run `memmem` substring matching first, falling back to bounded
    ///   subsequence fuzzy matching only when exact matching finds 0 hits and len >= 2 chars.
    pub fn search<'a>(&self, clips: &'a [Clip], query: &str) -> Vec<&'a Clip> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            let mut refs: Vec<&Clip> = clips.iter().collect();
            refs.sort_unstable_by(|a, b| {
                b.pinned
                    .cmp(&a.pinned)
                    .then_with(|| b.created_at.cmp(&a.created_at))
            });
            return refs;
        }

        let q_lower = trimmed.to_lowercase();
        let finder = memmem::Finder::new(q_lower.as_bytes());
        let mut hits: Vec<(i32, &'a Clip)> = Vec::new();

        for (clip, entry) in clips.iter().zip(&self.entries) {
            let content_score = substr_score(&entry.content_lower, &finder, 100);
            let app_score = substr_score(&entry.source_app_lower, &finder, 80);
            if let Some(score) = match (content_score, app_score) {
                (Some(a), Some(b)) => Some(a.max(b)),
                (Some(a), None) => Some(a),
                (None, Some(b)) => Some(b),
                (None, None) => None,
            } {
                hits.push((score, clip));
            }
        }

        let is_single_word = !trimmed.chars().any(char::is_whitespace);
        if hits.is_empty() && is_single_word && q_lower.chars().count() >= 2 {
            for (clip, entry) in clips.iter().zip(&self.entries) {
                let cs = bounded_subsequence_score(&entry.content_lower, &q_lower);
                let sa = bounded_subsequence_score(&entry.source_app_lower, &q_lower);
                if let Some(score) = match (cs, sa) {
                    (Some(a), Some(b)) => Some(a.max(b + 5)),
                    (Some(a), None) => Some(a),
                    (None, Some(b)) => Some(b + 5),
                    (None, None) => None,
                } {
                    hits.push((score, clip));
                }
            }
        }

        hits.sort_unstable_by(|(sa, a), (sb, b)| {
            b.pinned
                .cmp(&a.pinned)
                .then_with(|| sb.cmp(sa))
                .then_with(|| b.created_at.cmp(&a.created_at))
        });

        hits.into_iter().map(|(_, clip)| clip).collect()
    }
}

#[inline]
fn is_word_boundary(prev: Option<char>) -> bool {
    match prev {
        None => true,
        Some(c) => {
            c.is_whitespace()
                || matches!(
                    c,
                    '_' | '-' | '/' | '\\' | '.' | ':' | '(' | ')' | '[' | ']' | ',' | ';' | '"' | '\''
                )
        }
    }
}

fn substr_score(haystack: &str, finder: &memmem::Finder<'_>, base: i32) -> Option<i32> {
    let pos = finder.find(haystack.as_bytes())?;
    let mut score = base;
    if pos == 0 {
        score += 20;
    } else if let Some(prev) = haystack[..pos].chars().next_back()
        && is_word_boundary(Some(prev))
    {
        score += 10;
    }
    Some(score)
}

/// Bounded-window subsequence matcher that avoids cross-log false positives on long clips.
fn bounded_subsequence_score(haystack_lower: &str, query_lower: &str) -> Option<i32> {
    let q_chars: Vec<char> = query_lower.chars().collect();
    let q_len = q_chars.len();
    if q_len == 0 || haystack_lower.is_empty() {
        return None;
    }

    let first = q_chars[0];
    let max_span = (q_len * 4).max(12);
    let min_score = (q_len as i32) * 10;

    let mut best: Option<i32> = None;

    if haystack_lower.is_ascii() && query_lower.is_ascii() {
        let hb = haystack_lower.as_bytes();
        let qb = query_lower.as_bytes();
        for start in 0..hb.len() {
            if hb[start] != qb[0] {
                continue;
            }
            let end = (start + max_span).min(hb.len());
            let mut qi = 1usize;
            let mut last = start;
            let mut score = 10i32;
            if start == 0 || is_word_boundary(Some(hb[start - 1] as char)) {
                score += 10;
            }
            let mut consecutive = 0i32;
            for (pos, &b) in hb.iter().enumerate().take(end).skip(start + 1) {
                if b == qb[qi] {
                    score += 10;
                    if is_word_boundary(Some(hb[pos - 1] as char)) {
                        score += 10;
                    }
                    let gap = (pos - last - 1) as i32;
                    if gap == 0 {
                        consecutive += 1;
                        score += 15 + consecutive.min(4) * 2;
                    } else {
                        consecutive = 0;
                        score -= gap.min(8);
                    }
                    last = pos;
                    qi += 1;
                    if qi == qb.len() {
                        if score >= min_score {
                            best = Some(best.map_or(score, |b| b.max(score)));
                        }
                        break;
                    }
                }
            }
        }
        return best;
    }

    let h_chars: Vec<char> = haystack_lower.chars().collect();
    for start in 0..h_chars.len() {
        if h_chars[start] != first {
            continue;
        }
        let end = (start + max_span).min(h_chars.len());
        let mut qi = 1usize;
        let mut last = start;
        let mut score = 10i32;
        let prev = if start == 0 {
            None
        } else {
            Some(h_chars[start - 1])
        };
        if is_word_boundary(prev) {
            score += 10;
        }
        let mut consecutive = 0i32;
        for (pos, &hc) in h_chars.iter().enumerate().take(end).skip(start + 1) {
            if hc == q_chars[qi] {
                score += 10;
                if is_word_boundary(Some(h_chars[pos - 1])) {
                    score += 10;
                }
                let gap = (pos - last - 1) as i32;
                if gap == 0 {
                    consecutive += 1;
                    score += 15 + consecutive.min(4) * 2;
                } else {
                    consecutive = 0;
                    score -= gap.min(8);
                }
                last = pos;
                qi += 1;
                if qi == q_len {
                    if score >= min_score {
                        best = Some(best.map_or(score, |b| b.max(score)));
                    }
                    break;
                }
            }
        }
    }
    best
}
