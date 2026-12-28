use crate::domain::error::DomainResult;
use crate::domain::ports::InputInjector;
use crate::domain::settings::PasteMethod;

/// Windows synthetic paste-keystroke injector skeleton (`wait_for_modifier_keys_release` + `SendInput`).
#[derive(Default)]
pub struct WindowsInputInjector;

impl InputInjector for WindowsInputInjector {
    fn send_paste(&self, _method: PasteMethod) -> DomainResult<()> {
        Ok(())
    }
}
