use crate::domain::error::DomainResult;
use crate::domain::ports::InputInjector;
use crate::domain::settings::PasteMethod;

/// Linux synthetic paste-keystroke injector skeleton (XTest / Wayland virtual keyboard).
#[derive(Default)]
pub struct LinuxInputInjector;

impl InputInjector for LinuxInputInjector {
    fn send_paste(&self, _method: PasteMethod) -> DomainResult<()> {
        Ok(())
    }
}
