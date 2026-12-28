use serde::{Deserialize, Serialize};
use std::io::{self, Read, Write};
use ts_rs::{Config, TS};

pub const VERSION: u16 = 1;
pub const BLOCK: usize = 256 * 1024;
pub const MAX_BINARY: usize = 8 * 1024 * 1024;
const MAX_HEADER: usize = 512 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    #[default]
    Photo,
    Video,
    Sidecar,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Resource {
    pub id: String,
    pub persistent_id: Option<String>,
    pub name: String,
    pub kind: Kind,
    pub captured: Option<String>,
    pub date_source: Option<String>,
    pub bytes: Option<u64>,
    pub group: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub duration: Option<u32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Request {
    Discover,
    Open { id: String },
    Enumerate { cursor: u32, limit: u16 },
    Metadata { ids: Vec<String> },
    Thumbnail { id: String, large: bool },
    BeginRead { id: String },
    NextBlock,
    Cancel,
    Close,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Reply {
    Devices {
        devices: Vec<Device>,
    },
    Opened {
        device: Device,
    },
    Page {
        resources: Vec<Resource>,
        next: Option<u32>,
        partial: bool,
    },
    Metadata {
        resources: Vec<Resource>,
    },
    Image,
    Block,
    End,
    Ok,
    Error {
        code: String,
        detail: String,
    },
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Frame<T> {
    pub version: u16,
    pub session: u64,
    pub request: u64,
    pub message: T,
}

impl<T> Frame<T> {
    pub fn new(session: u64, request: u64, message: T) -> Self {
        Self {
            version: VERSION,
            session,
            request,
            message,
        }
    }
}

pub fn send<T: Serialize>(out: &mut impl Write, frame: &Frame<T>, binary: &[u8]) -> io::Result<()> {
    let json = serde_json::to_vec(frame)?;
    if json.len() > MAX_HEADER || binary.len() > MAX_BINARY {
        return Err(io::Error::other("frame limit"));
    }
    out.write_all(&(json.len() as u32).to_le_bytes())?;
    out.write_all(&(binary.len() as u32).to_le_bytes())?;
    out.write_all(&json)?;
    out.write_all(binary)?;
    out.flush()
}

pub fn receive<T: for<'a> Deserialize<'a>>(
    input: &mut impl Read,
) -> io::Result<(Frame<T>, Vec<u8>)> {
    let mut sizes = [0; 8];
    input.read_exact(&mut sizes)?;
    let header = u32::from_le_bytes(sizes[..4].try_into().unwrap()) as usize;
    let binary = u32::from_le_bytes(sizes[4..].try_into().unwrap()) as usize;
    if header == 0 || header > MAX_HEADER || binary > MAX_BINARY {
        return Err(io::Error::other("frame limit"));
    }
    let mut json = vec![0; header];
    input.read_exact(&mut json)?;
    let frame: Frame<T> = serde_json::from_slice(&json)?;
    if frame.version != VERSION {
        return Err(io::Error::other("protocol version"));
    }
    let mut bytes = vec![0; binary];
    input.read_exact(&mut bytes)?;
    Ok((frame, bytes))
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Asset {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub date: Option<String>,
    pub date_source: Option<String>,
    pub files: u32,
    pub bytes: String,
    pub unknown: u32,
    pub aspect: Option<f64>,
    pub duration: Option<u32>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Filter {
    pub kind: Option<Kind>,
    pub new_only: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum Select {
    One { id: String },
    Toggle { id: String },
    Range { id: String, add: bool },
    All,
    Day { date: Option<String> },
    Month { month: String },
    Box { ids: Vec<String>, toggle: bool },
    Restore,
    Clear,
    Visible,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SelectionSummary {
    pub revision: u32,
    pub tracks_new: bool,
    pub count: u32,
    pub hidden: u32,
    pub files: u32,
    pub bytes: String,
    pub unknown: u32,
    pub samples: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Day {
    pub date: Option<String>,
    pub start: u32,
    pub count: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub id: u32,
    pub revision: u32,
    pub count: u32,
    pub days: Vec<Day>,
    pub selection: SelectionSummary,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Tile {
    pub asset: Asset,
    pub selected: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub session_id: String,
    pub sequence: u32,
    pub device: Option<String>,
    pub state: String,
    pub found: u32,
    pub device_error: Option<String>,
    pub destination: Option<Folder>,
    pub job: Option<JobStatus>,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Folder {
    pub token: String,
    pub path: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PlanInfo {
    pub id: String,
    pub selection: SelectionSummary,
    pub incomplete: bool,
    pub path: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct JobStatus {
    pub id: String,
    pub state: String,
    pub path: String,
    pub files: u32,
    pub items: u32,
    pub complete_items: u32,
    pub partial_items: u32,
    pub copied: u32,
    pub existing: u32,
    pub unknown: u32,
    pub failed: u32,
    pub errors: Vec<String>,
    pub bytes: String,
}

pub fn typescript() -> String {
    let config = Config::default();
    let declarations = [
        Kind::decl(&config),
        Asset::decl(&config),
        Filter::decl(&config),
        Select::decl(&config),
        SelectionSummary::decl(&config),
        Day::decl(&config),
        View::decl(&config),
        Tile::decl(&config),
        Status::decl(&config),
        Folder::decl(&config),
        PlanInfo::decl(&config),
        JobStatus::decl(&config),
    ];
    let mut out = String::from("// Generated by cargo run -p luciveho-protocol --bin types.\n");
    for declaration in declarations {
        out.push_str("export ");
        out.push_str(&declaration);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn types_match_frontend() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../src/lib/protocol.ts");
        assert_eq!(std::fs::read_to_string(path).unwrap(), typescript());
    }

    #[test]
    fn binary_frame_and_truncated_body() {
        let mut wire = vec![];
        send(&mut wire, &Frame::new(4, 9, Reply::Block), &[1, 2, 3]).unwrap();
        let (header, bytes) = receive::<Reply>(&mut &wire[..]).unwrap();
        assert_eq!(
            (header.session, header.request, bytes),
            (4, 9, vec![1, 2, 3])
        );
        assert!(receive::<Reply>(&mut &wire[..wire.len() - 1]).is_err());
    }
}
