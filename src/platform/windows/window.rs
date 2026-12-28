use crate::domain::error::DomainResult;
use crate::domain::ports::WindowControl;

/// Windows minimal window visibility and previous-HWND focus restoration skeleton.
#[derive(Default)]
pub struct WindowsWindowControl;

impl WindowControl for WindowsWindowControl {
    fn show(&self) -> DomainResult<()> {
        Ok(())
    }

    fn hide(&self) -> DomainResult<()> {
        Ok(())
    }

    fn is_visible_and_focused(&self) -> bool {
        false
    }

    fn restore_previous_foreground(&self) {}
}
