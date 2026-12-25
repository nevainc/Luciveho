use crate::{Batch, Result, Source, SourceError};
use luciveho_protocol::{Device, Kind, MAX_BINARY, Resource};
use serde::Deserialize;
use std::{
    fs::{self, File},
    io::{Cursor, Read},
    path::{Path, PathBuf},
    time::Duration,
};

#[derive(Deserialize)]
struct Fixture {
    image: String,
    name: String,
    date: String,
    live: bool,
    duration: Option<u32>,
}

struct Entry {
    resource: Resource,
    image: PathBuf,
    original: Option<PathBuf>,
}

pub struct FakeSource {
    entries: Vec<Entry>,
    stream: Option<Box<dyn Read>>,
    opened: bool,
    mass: u32,
    fault: Option<String>,
    bytes_read: u64,
}

impl FakeSource {
    pub fn new(root: &Path, mass: u32, fault: Option<String>) -> Result<Self> {
        let json = fs::read(root.join("fixtures/prism.json"))?;
        let fixtures: Vec<Fixture> = serde_json::from_slice(&json)
            .map_err(|e| SourceError::new("fixture", e.to_string()))?;
        let mut entries = Vec::new();
        for (index, fixture) in fixtures.into_iter().enumerate() {
            let image = root.join("mockups/assets/media").join(&fixture.image);
            let mut original = image.with_file_name(fixture.image.replace("-t.", "."));
            if !original.is_file() {
                original = image.clone();
            }
            let group = fixture.live.then(|| format!("p{index}"));
            let is_video = fixture.duration.is_some();
            let id = format!("p{index}");
            let test_video = root.join("fixtures/poster-track.mov");
            let video_original = test_video.is_file().then_some(test_video.clone());
            let payload = if is_video {
                video_original.clone()
            } else {
                Some(original.clone())
            };
            let size = payload
                .as_ref()
                .map(|path| fs::metadata(path).map(|m| m.len()))
                .transpose()?
                .unwrap_or((id.len() + 1) as u64);
            entries.push(Entry {
                resource: Resource {
                    name: format!("{}.{}", fixture.name, if is_video { "MOV" } else { "JPG" }),
                    id: id.clone(),
                    persistent_id: Some(id),
                    group: group.clone(),
                    kind: if is_video { Kind::Video } else { Kind::Photo },
                    captured: Some(fixture.date.clone()),
                    date_source: Some("fixture".into()),
                    bytes: Some(size),
                    duration: fixture.duration,
                    width: None,
                    height: None,
                },
                image: image.clone(),
                original: payload,
            });
            if fixture.live {
                let id = format!("p{index}-motion");
                entries.push(Entry {
                    resource: Resource {
                        name: format!("{}.MOV", fixture.name),
                        id: id.clone(),
                        persistent_id: Some(id.clone()),
                        group,
                        kind: Kind::Video,
                        captured: Some(fixture.date),
                        date_source: Some("fixture".into()),
                        duration: None,
                        bytes: Some(
                            video_original
                                .as_ref()
                                .map(|path| fs::metadata(path).map(|m| m.len()))
                                .transpose()?
                                .unwrap_or((id.len() + 1) as u64),
                        ),
                        width: None,
                        height: None,
                    },
                    image,
                    original: video_original,
                });
            }
        }
        Ok(Self {
            entries,
            stream: None,
            opened: false,
            mass,
            fault,
            bytes_read: 0,
        })
    }

    fn device() -> Device {
        Device {
            id: "fake-prism".into(),
            name: "FakeSource · тестовый источник".into(),
        }
    }

    fn entry(&self, id: &str) -> Result<&Entry> {
        self.entries
            .iter()
            .find(|entry| entry.resource.id == id)
            .ok_or_else(|| SourceError::new("notFound", "Ресурс недоступен"))
    }

    fn require_open(&self) -> Result<()> {
        if self.opened {
            Ok(())
        } else {
            Err(SourceError::new("disconnected", "Источник закрыт"))
        }
    }

    fn synthetic(index: u32) -> Resource {
        let id = format!("synthetic-{index}");
        let date = (index % 37 != 0).then(|| {
            let year = if index < 50_000 { 2024 } else { 2026 };
            format!(
                "{year}-{:02}-{:02}T00:00:00",
                index / 28 % 12 + 1,
                index % 28 + 1
            )
        });
        Resource {
            name: format!("{id}.{}", if index % 13 == 0 { "MOV" } else { "JPG" }),
            id: id.clone(),
            persistent_id: Some(id),
            captured: date,
            date_source: Some("fixture".into()),
            bytes: None,
            width: None,
            height: None,
            duration: None,
            group: None,
            kind: if index % 13 == 0 {
                Kind::Video
            } else {
                Kind::Photo
            },
        }
    }
}

impl Source for FakeSource {
    fn discover(&mut self) -> Result<Vec<Device>> {
        Ok(vec![Self::device()])
    }

    fn open_read_only(&mut self, id: &str) -> Result<Device> {
        let device = Self::device();
        if id != device.id {
            return Err(SourceError::new("notFound", "Источник недоступен"));
        }
        self.opened = true;
        Ok(device)
    }

    fn enumerate(&mut self, cursor: u32, limit: u16) -> Result<Batch> {
        self.require_open()?;
        if self.fault.as_deref() == Some("hang") {
            std::thread::sleep(Duration::from_secs(60));
        }
        if self.fault.as_deref() == Some("crash") {
            std::process::exit(86);
        }
        let count = if self.mass > 0 {
            self.mass
        } else {
            self.entries.len() as u32
        };
        let end = cursor.saturating_add(u32::from(limit)).min(count);
        let mut resources: Vec<Resource> = (cursor..end)
            .map(|i| {
                if self.mass > 0 {
                    Self::synthetic(i)
                } else {
                    self.entries[i as usize].resource.clone()
                }
            })
            .collect();
        if let Some(first) = resources.first_mut() {
            if cursor == 0 {
                match self.fault.as_deref() {
                    Some("unknown") => first.bytes = None,
                    Some("length") => first.bytes = first.bytes.map(|bytes| bytes + 1),
                    _ => {}
                }
            }
        }
        Ok(Batch {
            resources,
            next: (end < count).then_some(end),
            partial: false,
        })
    }

    fn metadata(&mut self, ids: &[String]) -> Result<Vec<Resource>> {
        self.require_open()?;
        Ok(ids
            .iter()
            .filter_map(|id| {
                if let Some(index) = id
                    .strip_prefix("synthetic-")
                    .and_then(|i| i.parse::<u32>().ok())
                {
                    return (index < self.mass).then(|| Self::synthetic(index));
                }
                self.entry(id).ok().map(|entry| entry.resource.clone())
            })
            .collect())
    }

    fn thumbnail(&mut self, id: &str, large: bool) -> Result<Vec<u8>> {
        self.require_open()?;
        let entry = self.entry(id)?;
        let file = if large && entry.resource.kind == Kind::Photo {
            entry.original.as_ref().unwrap_or(&entry.image)
        } else {
            &entry.image
        };
        let mut bytes = Vec::new();
        File::open(file)?
            .take((MAX_BINARY + 1) as u64)
            .read_to_end(&mut bytes)?;
        if bytes.len() > MAX_BINARY {
            return Err(SourceError::new(
                "previewTooLarge",
                "Превью превышает лимит",
            ));
        }
        Ok(bytes)
    }

    fn begin_read(&mut self, id: &str) -> Result<()> {
        self.require_open()?;
        let entry = self.entry(id)?;
        self.stream = Some(match &entry.original {
            Some(original) => Box::new(File::open(original)?),
            None => Box::new(Cursor::new(format!("{id}\n").into_bytes())),
        });
        self.bytes_read = 0;
        Ok(())
    }

    fn next_block(&mut self, buffer: &mut [u8]) -> Result<usize> {
        let stream = self
            .stream
            .as_mut()
            .ok_or_else(|| SourceError::new("noStream", "Поток закрыт"))?;
        match self.fault.as_deref() {
            Some("slow") => std::thread::sleep(Duration::from_millis(150)),
            Some("crash-stream") if self.bytes_read > 0 => std::process::exit(87),
            Some("disconnect") if self.bytes_read > 0 => {
                self.close();
                return Err(SourceError::new("disconnected", "Тестовый обрыв"));
            }
            _ => {}
        }
        let cap = if self.fault.as_deref() == Some("short") {
            113
        } else {
            buffer.len()
        };
        let count = stream.read(&mut buffer[..cap])?;
        self.bytes_read += count as u64;
        if count == 0 {
            self.stream = None;
        }
        Ok(count)
    }

    fn cancel(&mut self) {
        self.stream = None;
    }

    fn close(&mut self) {
        self.cancel();
        self.opened = false;
    }
}
