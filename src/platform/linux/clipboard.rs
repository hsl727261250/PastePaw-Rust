use crate::domain::error::DomainResult;
use crate::domain::ports::ClipboardPort;

/// Linux (Wayland / X11) clipboard adapter skeleton (text + PNG image).
#[derive(Default)]
pub struct LinuxClipboard;

impl ClipboardPort for LinuxClipboard {
    fn read_text(&self) -> DomainResult<Option<String>> {
        Ok(None)
    }

    fn read_image_png(&self) -> DomainResult<Option<(Vec<u8>, u32, u32)>> {
        Ok(None)
    }

    fn write_text(&self, _text: &str) -> DomainResult<()> {
        Ok(())
    }

    fn write_image_png(&self, _png_bytes: &[u8]) -> DomainResult<()> {
        Ok(())
    }
}
