use luciveho_protocol::{Device, Resource};

pub type Result<T> = std::result::Result<T, SourceError>;

#[derive(Debug)]
pub struct SourceError {
    pub code: String,
    pub detail: String,
}

impl SourceError {
    pub fn new(code: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            detail: detail.into(),
        }
    }
}

impl std::fmt::Display for SourceError {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(out, "{}: {}", self.code, self.detail)
    }
}
impl std::error::Error for SourceError {}

impl From<std::io::Error> for SourceError {
    fn from(error: std::io::Error) -> Self {
        Self::new("io", error.kind().to_string())
    }
}

pub struct Batch {
    pub resources: Vec<Resource>,
    pub next: Option<u32>,
    pub partial: bool,
}

pub trait Source {
    fn discover(&mut self) -> Result<Vec<Device>>;
    fn open_read_only(&mut self, id: &str) -> Result<Device>;
    fn enumerate(&mut self, cursor: u32, limit: u16) -> Result<Batch>;
    fn metadata(&mut self, ids: &[String]) -> Result<Vec<Resource>>;
    fn thumbnail(&mut self, id: &str, large: bool) -> Result<Vec<u8>>;
    fn begin_read(&mut self, id: &str) -> Result<()>;
    fn next_block(&mut self, buffer: &mut [u8]) -> Result<usize>;
    fn cancel(&mut self);
    fn close(&mut self);
}

#[cfg(feature = "fake-source")]
pub mod fake;
