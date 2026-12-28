use crate::domain::error::DomainResult;
use crate::domain::ports::WindowControl;

/// Linux minimal window visibility and previous-focus restoration skeleton.
#[derive(Default)]
pub struct LinuxWindowControl;

impl WindowControl for LinuxWindowControl {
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
