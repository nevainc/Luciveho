use crate::{device::DeviceHost, disk};
use luciveho_protocol::{BLOCK, Reply, Request, Resource};
use luciveho_store::{FileEntry, Job, Result, Store};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicU8, Ordering},
    },
};
use uuid::Uuid;

pub const RUN: u8 = 0;
pub const PAUSE: u8 = 1;
pub const CANCEL: u8 = 2;

pub trait Stream {
    fn begin(&mut self, id: &str) -> Result<()>;
    fn next(&mut self, out: &mut Vec<u8>) -> Result<bool>;
    fn cancel(&mut self);
}

impl Stream for DeviceHost {
    fn begin(&mut self, id: &str) -> Result<()> {
        match self.call(Request::BeginRead { id: id.into() })?.0 {
            Reply::Ok => Ok(()),
            _ => Err("Неверный ответ на открытие потока".into()),
        }
    }
    fn next(&mut self, out: &mut Vec<u8>) -> Result<bool> {
        let (reply, body) = self.call(Request::NextBlock)?;
        match reply {
            Reply::Block => {
                *out = body;
                Ok(true)
            }
            Reply::End => Ok(false),
            _ => Err("Поток не завершён".into()),
        }
    }
    fn cancel(&mut self) {
        let _ = self.call(Request::Cancel);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Checkpoint {
    Writing,
    Prepared,
    Published,
}

pub fn new_job(
    source: String,
    path: &Path,
    by_month: bool,
    groups: Vec<(String, Vec<Resource>)>,
) -> Result<(Job, Vec<FileEntry>)> {
    let path = disk::destination(path)?;
    let volume = disk::volume(&path)?;
    let mut seen = HashSet::new();
    let mut files = Vec::new();
    let mut total = 0u64;
    let mut persistent = HashSet::new();
    let mut ambiguous = HashSet::new();
    for (_, resources) in &groups {
        for resource in resources {
            if let Some(key) = &resource.persistent_id {
                if !persistent.insert(key.as_str()) {
                    ambiguous.insert(key.as_str());
                }
            }
        }
    }
    for (item, resources) in &groups {
        for resource in resources {
            if !seen.insert(resource.id.clone()) {
                continue;
            }
            let size = resource.bytes.unwrap_or_default();
            if size > volume.max_file {
                return Err("Размер файла превышает ограничение тома".into());
            }
            total = total
                .checked_add(size)
                .ok_or("Суммарный размер превышает лимит")?;
            files.push(FileEntry {
                item: item.clone(),
                index: files.len() as u32,
                key: resource
                    .persistent_id
                    .clone()
                    .filter(|key| !ambiguous.contains(key.as_str())),
                object_id: resource.id.clone(),
                name: resource.name.clone(),
                date: resource.captured.clone(),
                kind: resource.kind,
                expected: resource.bytes,
                state: "pending".into(),
                temp: None,
                destination: None,
                length: None,
                hash: None,
                error: None,
            });
        }
    }
    if files.is_empty() {
        return Err("Выберите кадры для копирования".into());
    }
    if total > volume.free {
        return Err("Недостаточно места для задания".into());
    }
    let probe = tempfile::Builder::new()
        .prefix(".luciveho-check-")
        .tempfile_in(&path)?;
    probe.close()?;
    Ok((
        Job {
            id: Uuid::new_v4().to_string(),
            source,
            volume: volume.id,
            folder: path.to_str().ok_or("Не удалось прочитать путь")?.to_owned(),
            by_month,
            state: "queued".into(),
        },
        files,
    ))
}

pub fn file_hash(path: &Path) -> Result<(u64, String)> {
    let mut file = disk::regular(path)?;
    let mut digest = Sha256::new();
    let mut length = 0u64;
    let mut bytes = vec![0; BLOCK];
    loop {
        let count = file.read(&mut bytes)?;
        if count == 0 {
            break;
        }
        length = length
            .checked_add(count as u64)
            .ok_or("Размер переполнен")?;
        digest.update(&bytes[..count]);
    }
    Ok((length, format!("{:x}", digest.finalize())))
}

pub fn count_stream(
    stream: &mut dyn Stream,
    output: &mut impl Write,
    limit: u64,
    control: &AtomicU8,
    mut observed: impl FnMut(&[u8]),
) -> Result<u64> {
    let mut bytes = Vec::new();
    let mut length = 0u64;
    loop {
        if control.load(Ordering::Acquire) != RUN {
            stream.cancel();
            return Err("Копирование остановлено".into());
        }
        if !stream.next(&mut bytes)? {
            break;
        }
        if bytes.is_empty() || bytes.len() > BLOCK {
            return Err("Неверный блок потока".into());
        }
        length = length
            .checked_add(bytes.len() as u64)
            .ok_or("Размер переполнен")?;
        if length > limit {
            stream.cancel();
            return Err("Длина потока превышает допустимую".into());
        }
        output.write_all(&bytes)?;
        observed(&bytes);
    }
    Ok(length)
}

fn write_stream(
    mut file: File,
    path: &Path,
    row: &FileEntry,
    stream: &mut dyn Stream,
    limit: u64,
    control: &AtomicU8,
) -> Result<(u64, String)> {
    stream.begin(&row.object_id)?;
    let mut digest = Sha256::new();
    let result = count_stream(
        stream,
        &mut file,
        limit.min(row.expected.unwrap_or(limit)),
        control,
        |bytes| digest.update(bytes),
    );
    let length = match result {
        Ok(length) => length,
        Err(error) => {
            stream.cancel();
            return Err(error);
        }
    };
    if row.expected.is_some_and(|expected| expected != length)
        || (length == 0 && row.kind != luciveho_protocol::Kind::Sidecar)
    {
        return Err("Полученная длина не совпала с ожидаемой".into());
    }
    file.sync_all()?;
    drop(file);
    let hash = format!("{:x}", digest.finalize());
    let (local_size, local_hash) = file_hash(path)?;
    if (length, &hash) != (local_size, &local_hash) {
        return Err("Локальная проверка не совпала с полученным потоком".into());
    }
    Ok((length, hash))
}

fn matches(path: &Path, row: &FileEntry) -> bool {
    file_hash(path)
        .is_ok_and(|(len, hash)| row.length == Some(len) && row.hash.as_ref() == Some(&hash))
}

fn own_temp(root: &Path, row: &FileEntry) -> Result<Option<PathBuf>> {
    let Some(name) = row.temp.as_deref() else {
        return Ok(None);
    };
    let path = disk::path_in(root, name)?;
    let valid = path
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(|name| name.strip_prefix(".luciveho-"))
        .and_then(|n| n.strip_suffix(".part"))
        .is_some_and(|id| Uuid::parse_str(id).is_ok());
    if !valid {
        return Err("Некорректное имя временного файла".into());
    }
    Ok(Some(path))
}

fn cleanup_temp(root: &Path, row: &FileEntry) -> Result<()> {
    if let Some(path) = own_temp(root, row)? {
        match path.symlink_metadata() {
            Ok(info) if info.is_file() && !info.file_type().is_symlink() => fs::remove_file(path)?,
            Ok(_) => return Err("Временный файл был подменён".into()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(())
}

pub fn recover(store: &Mutex<Store>, job: &Job) -> Result<()> {
    let root = Path::new(&job.folder);
    if disk::volume(root)?.id != job.volume {
        return Err("Подключите исходный том".into());
    }
    let rows = store.lock().unwrap().files(&job.id)?;
    for mut row in rows {
        if row.state != "prepared" {
            continue;
        }
        let Some(target) = row
            .destination
            .as_deref()
            .map(|p| disk::path_in(root, p))
            .transpose()?
        else {
            continue;
        };
        let temp_exists = own_temp(root, &row)?.is_some_and(|path| path.exists());
        if !temp_exists && matches(&target, &row) {
            row.state = "committed".into();
            row.temp = None;
            row.error = None;
            store.lock().unwrap().put_file(&job.id, &row)?;
        }
    }
    Ok(())
}

fn choose_names(folder: &Path, rows: &[FileEntry], start: u32) -> Result<Vec<PathBuf>> {
    let occupied: HashSet<_> = fs::read_dir(folder)?
        .map(|entry| entry.map(|e| e.file_name().to_string_lossy().to_lowercase()))
        .collect::<io::Result<_>>()?;
    for suffix in start..100_000 {
        let mut names = HashSet::new();
        let paths: Vec<_> = rows
            .iter()
            .map(|row| {
                let name = disk::numbered(&row.name, suffix);
                folder.join(name)
            })
            .collect();
        if paths.iter().all(|path| {
            let key = path.file_name().unwrap().to_string_lossy().to_lowercase();
            !occupied.contains(&key) && names.insert(key)
        }) {
            return Ok(paths);
        }
        if names.is_empty() {
            continue;
        }
    }
    Err("Не удалось подобрать свободные имена комплекта".into())
}

fn active(row: &FileEntry) -> bool {
    !matches!(row.state.as_str(), "committed" | "existing")
}

fn write_group(
    store: &Mutex<Store>,
    job: &Job,
    root: &Path,
    rows: &mut [FileEntry],
    stream: &mut dyn Stream,
    control: &AtomicU8,
    checkpoint: &mut impl FnMut(Checkpoint) -> Result<()>,
) -> Result<()> {
    let volume = disk::volume(root)?;
    if volume.id != job.volume {
        return Err("Подключите исходный том".into());
    }
    let folder = disk::subfolder(
        root,
        rows.first().and_then(|row| row.date.as_deref()),
        job.by_month,
    )?;
    let needed: u64 = rows
        .iter()
        .filter(|row| active(row) && row.state != "prepared")
        .map(|row| row.expected.unwrap_or_default())
        .fold(0, u64::saturating_add);
    if needed > volume.free {
        return Err(io::Error::from(io::ErrorKind::StorageFull).into());
    }
    if rows
        .iter()
        .filter(|row| active(row))
        .any(|row| row.expected.is_some_and(|len| len > volume.max_file))
    {
        return Err("Размер файла превышает ограничение тома".into());
    }

    for row in rows.iter_mut().filter(|row| active(row)) {
        if control.load(Ordering::Acquire) != RUN {
            return Err("Копирование остановлено".into());
        }
        if row.state == "prepared" && own_temp(root, row)?.is_some_and(|temp| matches(&temp, row)) {
            continue;
        }
        cleanup_temp(root, row)?;
        let temp = folder.join(format!(".luciveho-{}.part", Uuid::new_v4()));
        row.temp = Some(temp.to_str().ok_or("Недопустимый путь")?.into());
        row.destination = None;
        row.length = None;
        row.hash = None;
        row.error = None;
        row.state = "writing".into();
        store.lock().unwrap().put_file(&job.id, row)?;
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        checkpoint(Checkpoint::Writing)?;
        let (length, hash) = write_stream(file, &temp, row, stream, volume.max_file, control)?;
        row.length = Some(length);
        row.hash = Some(hash);
        row.state = "prepared".into();
        let previous = match row.key.as_deref().filter(|_| row.expected.is_some()) {
            Some(key) => store.lock().unwrap().previous(job, key)?,
            None => Vec::new(),
        };
        for candidate in previous.iter().filter(|old| old.expected.is_some()) {
            if let Some(path) = candidate
                .destination
                .as_deref()
                .and_then(|path| disk::path_in(root, path).ok())
            {
                if matches(&path, row) {
                    row.destination = Some(candidate.destination.clone().unwrap());
                    row.state = "existing".into();
                    store.lock().unwrap().put_file(&job.id, row)?;
                    cleanup_temp(root, row)?;
                    row.temp = None;
                    break;
                }
            }
        }
        store.lock().unwrap().put_file(&job.id, row)?;
    }

    let mut chosen = rows
        .iter()
        .filter(|row| active(row))
        .all(|row| row.destination.is_some());
    loop {
        let pending: Vec<_> = rows.iter().filter(|row| active(row)).cloned().collect();
        if pending.is_empty() {
            break;
        }
        if !chosen {
            let names = choose_names(&folder, &pending, 1)?;
            for (row, path) in rows.iter_mut().filter(|row| active(row)).zip(names) {
                row.destination = Some(path.to_str().ok_or("Недопустимый путь")?.into());
                store.lock().unwrap().put_file(&job.id, row)?;
            }
        }
        checkpoint(Checkpoint::Prepared)?;
        let mut collision = false;
        for row in rows.iter_mut().filter(|row| active(row)) {
            if control.load(Ordering::Acquire) != RUN {
                return Err("Копирование остановлено".into());
            }
            let temp = own_temp(root, row)?.ok_or("Временный файл отсутствует")?;
            let target = disk::path_in(
                root,
                row.destination.as_deref().ok_or("Путь не подготовлен")?,
            )?;
            match disk::publish(&temp, &target) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    collision = true;
                    break;
                }
                Err(error) => return Err(error.into()),
            }
            checkpoint(Checkpoint::Published)?;
            row.state = "committed".into();
            row.temp = None;
            store.lock().unwrap().put_file(&job.id, row)?;
        }
        if !collision {
            break;
        }
        chosen = false;
    }
    Ok(())
}

pub fn execute(
    store: &Mutex<Store>,
    job: &Job,
    stream: &mut dyn Stream,
    control: &AtomicU8,
    mut checkpoint: impl FnMut(Checkpoint) -> Result<()>,
    mut report: impl FnMut(),
) -> Result<()> {
    recover(store, job)?;
    let root = Path::new(&job.folder);
    let mut rows = store.lock().unwrap().files(&job.id)?;
    store.lock().unwrap().set_job(&job.id, "running")?;
    let mut state = "finished";
    for group in rows.chunk_by_mut(|left, right| left.item == right.item) {
        if control.load(Ordering::Acquire) != RUN {
            break;
        }
        if let Err(error) = write_group(store, job, root, group, stream, control, &mut checkpoint) {
            if control.load(Ordering::Acquire) != RUN {
                break;
            }
            let io = error.downcast_ref::<io::Error>();
            let source = error.downcast_ref::<luciveho_source::SourceError>();
            let interrupted = source
                .is_some_and(|error| matches!(error.code.as_str(), "disconnected" | "timeout"));
            let disk_unavailable = io.is_some_and(|error| {
                matches!(
                    error.kind(),
                    io::ErrorKind::StorageFull
                        | io::ErrorKind::PermissionDenied
                        | io::ErrorKind::NotFound
                        | io::ErrorKind::ReadOnlyFilesystem
                )
            });
            for row in group.iter_mut().filter(|row| active(row)) {
                if row.state != "prepared" {
                    row.state = "failed".into();
                }
                row.error = Some(error.to_string());
                store.lock().unwrap().put_file(&job.id, row)?;
            }
            if interrupted || disk_unavailable {
                state = if interrupted { "interrupted" } else { "paused" };
                break;
            }
        }
        report();
    }
    match control.load(Ordering::Acquire) {
        PAUSE => state = "paused",
        CANCEL => {
            state = "cancelled";
            for row in rows.iter_mut().filter(|row| active(row)) {
                cleanup_temp(root, row)?;
                row.temp = None;
                row.state = "cancelled".into();
                store.lock().unwrap().put_file(&job.id, row)?;
            }
        }
        _ => {}
    }
    store.lock().unwrap().set_job(&job.id, state)?;
    report();
    Ok(())
}
