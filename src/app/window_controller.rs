use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::domain::error::DomainResult;
use crate::domain::ports::WindowControl;

/// Minimal show/hide/toggle controller for auto-paste and global hotkey activation.
pub struct WindowController {
    window: Arc<dyn WindowControl>,
    is_transitioning: AtomicBool,
}

struct TransitionGuard<'a>(&'a AtomicBool);

impl Drop for TransitionGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

impl WindowController {
    pub fn new(window: Arc<dyn WindowControl>) -> Self {
        Self {
            window,
            is_transitioning: AtomicBool::new(false),
        }
    }

    pub fn toggle(&self) -> DomainResult<()> {
        if self.window.is_visible_and_focused() {
            self.hide()
        } else {
            self.show()
        }
    }

    pub fn show(&self) -> DomainResult<()> {
        let Some(_guard) = self.try_enter() else {
            return Ok(());
        };
        self.window.show()
    }

    pub fn hide(&self) -> DomainResult<()> {
        let Some(_guard) = self.try_enter() else {
            return Ok(());
        };
        self.window.hide()
    }

    pub fn restore_previous_foreground(&self) {
        self.window.restore_previous_foreground();
    }

    fn try_enter(&self) -> Option<TransitionGuard<'_>> {
        self.is_transitioning
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .ok()
            .map(|_| TransitionGuard(&self.is_transitioning))
    }
}
