#[cfg(windows)]
mod windows_source;
#[cfg(windows)]
pub use windows_source::create;

#[cfg(not(windows))]
pub fn create() -> luciveho_source::Result<Box<dyn luciveho_source::Source>> {
    Err(luciveho_source::SourceError::new(
        "platform",
        "WPD доступен на Windows",
    ))
}
