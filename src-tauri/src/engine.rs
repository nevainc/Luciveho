use luciveho_core::{
    catalog::Catalog,
    device::DeviceHost,
    disk,
    import::{self, CANCEL, Checkpoint, PAUSE, RUN},
    preview,
};
use luciveho_protocol::{
    Device, Filter, Folder, Kind, PlanInfo, Reply, Request, Select, Status, Tile, View,
};
use luciveho_source::SourceError;
use luciveho_store::{FileEntry, Job, Result, Store};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter};
use uuid::Uuid;

const CACHE_BYTES: usize = 64 * 1024 * 1024;
const CACHE_ENTRIES: usize = 2048;

#[derive(Clone, Debug)]
pub struct SourceConfig {
    pub executable: PathBuf,
    pub env: Vec<(String, String)>,
    pub fixture: bool,
    pub checkpoint: Option<String>,
}

struct Plan {
    job: Job,
    files: Vec<FileEntry>,
    revision: u32,
    session: u64,
    token: String,
}

struct Model {
    catalog: Catalog,
    device: Option<Device>,
    devices: Vec<Device>,
    state: String,
    device_error: Option<String>,
    folder: Option<Folder>,
    plan: Option<Plan>,
    session: u64,
    job: Option<String>,
    viewport: HashSet<String>,
    viewport_version: u32,
}

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
pub enum PreviewSize {
    Thumbnail,
    Viewer,
    SharpTile,
}

type PreviewKey = (u64, String, PreviewSize);

#[derive(Default)]
struct Cache {
    data: HashMap<PreviewKey, Arc<[u8]>>,
    order: VecDeque<PreviewKey>,
    len: usize,
}

impl Cache {
    fn get(&mut self, key: &PreviewKey) -> Option<Arc<[u8]>> {
        let bytes = self.data.get(key)?.clone();
        self.order.retain(|candidate| candidate != key);
        self.order.push_back(key.clone());
        Some(bytes)
    }
    fn put(&mut self, key: PreviewKey, data: &[u8]) {
        if data.len() > CACHE_BYTES || self.data.contains_key(&key) {
            return;
        }
        while self.len + data.len() > CACHE_BYTES || self.data.len() >= CACHE_ENTRIES {
            let Some(old) = self.order.pop_front() else {
                break;
            };
            if let Some(bytes) = self.data.remove(&old) {
                self.len -= bytes.len();
            }
        }
        self.len += data.len();
        self.order.push_back(key.clone());
        self.data.insert(key, data.into());
    }
}

pub struct Engine {
    config: SourceConfig,
    host: Mutex<Option<DeviceHost>>,
    model: Mutex<Model>,
    previews: Mutex<Cache>,
    decode: Mutex<()>,
    pub store: Mutex<Store>,
    pub control: AtomicU8,
    pub running: AtomicBool,
    scanning: AtomicBool,
    sequence: AtomicU32,
    in_flight: AtomicU64,
    app: AppHandle,
}

fn folder(path: String) -> Folder {
    Folder {
        path,
        token: Uuid::new_v4().to_string(),
    }
}

fn pseudonym(device: &Device) -> String {
    format!("{:x}", Sha256::digest(device.id.as_bytes()))
}

impl Engine {
    pub fn new(app: AppHandle, config: SourceConfig, store: Store) -> Result<Arc<Self>> {
        let folder = store.setting("destination")?.map(folder);
        let recoverable = store.recoverable()?;
        let latest = recoverable.clone().or(store.latest()?);
        if let Some(job) = &recoverable {
            if job.state == "running" || job.state == "queued" {
                store.set_job(&job.id, "interrupted")?;
            }
        }
        let engine = Arc::new(Self {
            config,
            host: Mutex::new(None),
            previews: Mutex::default(),
            decode: Mutex::default(),
            store: Mutex::new(store),
            control: AtomicU8::new(RUN),
            running: AtomicBool::new(false),
            scanning: AtomicBool::new(false),
            sequence: AtomicU32::new(0),
            in_flight: AtomicU64::new(0),
            app,
            model: Mutex::new(Model {
                catalog: Catalog::default(),
                device: None,
                devices: vec![],
                state: "waiting".into(),
                device_error: None,
                plan: None,
                folder,
                session: 0,
                job: latest.map(|job| job.id),
                viewport: HashSet::new(),
                viewport_version: 0,
            }),
        });
        if let Some(job) = recoverable {
            let _ = import::recover(&engine.store, &job);
        }
        Ok(engine)
    }

    pub fn emit(&self, topic: &str) {
        let seq = self.sequence.fetch_add(1, Ordering::AcqRel) + 1;
        let model = self.model.lock().unwrap();
        let _ = self
            .app
            .emit(topic, (model.session.to_string(), seq, model.job.clone()));
    }

    pub fn status(&self) -> Result<Status> {
        let (session, device, state, found, device_error, folder, job) = {
            let model = self.model.lock().unwrap();
            (
                model.session,
                model.device.as_ref().map(|d| d.name.clone()),
                model.state.clone(),
                model.catalog.count(),
                model.device_error.clone(),
                model.folder.clone(),
                model.job.clone(),
            )
        };
        let mut job = job
            .map(|id| self.store.lock().unwrap().status(&id))
            .transpose()?;
        if let Some(job) = job.as_mut().filter(|job| job.state == "running") {
            let copied = job.bytes.parse::<u64>().unwrap_or_default();
            job.bytes = copied
                .saturating_add(self.in_flight.load(Ordering::Acquire))
                .to_string();
        }
        Ok(Status {
            session_id: session.to_string(),
            sequence: self.sequence.load(Ordering::Acquire),
            device,
            state,
            found,
            device_error,
            destination: folder,
            job,
        })
    }

    pub fn devices(&self) -> Vec<String> {
        self.model
            .lock()
            .unwrap()
            .devices
            .iter()
            .map(|d| d.name.clone())
            .collect()
    }

    pub fn connect(self: &Arc<Self>, choice: Option<usize>) {
        self.connect_inner(choice, true);
    }

    fn connect_inner(self: &Arc<Self>, choice: Option<usize>, interactive: bool) {
        if self.running.load(Ordering::Acquire) || self.scanning.swap(true, Ordering::AcqRel) {
            return;
        }
        let wanted = {
            let model = self.model.lock().unwrap();
            choice
                .and_then(|index| model.devices.get(index))
                .or(model.device.as_ref())
                .map(|device| device.id.clone())
        };
        let engine = self.clone();
        std::thread::spawn(move || {
            let changed = match engine.scan(wanted.as_deref(), interactive) {
                Ok(changed) => changed,
                Err(error) => {
                    let mut model = engine.model.lock().unwrap();
                    let source = error.downcast_ref::<SourceError>();
                    let state = if model.device.is_some() && model.catalog.revision() > 0 {
                        "partial"
                    } else {
                        match source.map(|failure| failure.code.as_str()) {
                            Some("platform") if !engine.config.fixture => "waiting",
                            Some("access") => "access",
                            Some("busy") => "busy",
                            Some("disconnected") => "waiting",
                            _ => "error",
                        }
                    };
                    let detail = source.map(|failure| failure.detail.clone());
                    let changed = model.state != state || model.device_error != detail;
                    model.state = state.into();
                    model.device_error = detail;
                    changed
                }
            };
            engine.scanning.store(false, Ordering::Release);
            if changed {
                engine.emit("device-state");
            }
        });
    }

    fn scan(&self, wanted: Option<&str>, interactive: bool) -> Result<bool> {
        let previous = self.host.lock().unwrap().take();
        if let Some(mut previous) = previous {
            let _ = previous.call(Request::Close);
        }
        if interactive {
            let mut model = self.model.lock().unwrap();
            model.state = "discovering".into();
            model.device_error = None;
            drop(model);
            self.emit("device-state");
        }
        let mut host = DeviceHost::spawn(
            &self.config.executable,
            &self.config.env,
            Duration::from_secs(8),
        )?;
        let (Reply::Devices { devices }, _) = host.call(Request::Discover)? else {
            return Err("Не удалось обнаружить устройства".into());
        };
        let device = if devices.len() == 1 {
            devices.first().cloned()
        } else {
            wanted.and_then(|id| devices.iter().find(|device| device.id == id).cloned())
        };
        let changed = {
            let mut model = self.model.lock().unwrap();
            let old_state = model.state.clone();
            model.devices = devices;
            if device.is_none() {
                model.state = if model.devices.is_empty() {
                    "waiting"
                } else {
                    "choose"
                }
                .into();
                model.device = None;
                model.catalog = Catalog::default();
                model.device_error = None;
                model.viewport.clear();
                model.plan = None;
            } else if interactive || model.state == "waiting" {
                model.state = "opening".into();
            }
            model.state != old_state
        };
        if changed {
            self.emit("device-state");
        }
        let Some(device) = device else {
            return Ok(false);
        };
        let (Reply::Opened { device }, _) = host.call(Request::Open { id: device.id })? else {
            return Err("Не удалось открыть источник".into());
        };
        let quiet_empty_check = {
            let mut model = self.model.lock().unwrap();
            // WPD may open a recently reattached phone before it exposes any media.
            // While a retry still has no rows, keep the same empty state on screen.
            let quiet = !interactive
                && matches!(model.state.as_str(), "ready" | "partial")
                && model.catalog.count() == 0
                && model.device.as_ref().is_some_and(|old| old.id == device.id);
            model.session = host.session();
            model.catalog = Catalog::default();
            model.viewport.clear();
            model.viewport_version = 0;
            model.plan = None;
            model.device = Some(device);
            if !quiet {
                model.state = "scanning".into();
            }
            model.device_error = None;
            quiet
        };
        *self.previews.lock().unwrap() = Cache::default();
        *self.host.lock().unwrap() = Some(host);
        if !quiet_empty_check {
            self.emit("device-state");
        }
        let mut cursor = 0;
        let mut partial = false;
        let mut emitted = false;
        let mut last_update = Instant::now();
        loop {
            let (
                Reply::Page {
                    resources,
                    next,
                    partial: failed,
                },
                _,
            ) = self
                .host
                .lock()
                .unwrap()
                .as_mut()
                .ok_or("Источник отключён")?
                .call(Request::Enumerate { cursor, limit: 48 })?
            else {
                return Err("Не удалось прочитать страницу".into());
            };
            partial |= failed;
            let new_resources = !resources.is_empty();
            {
                let mut model = self.model.lock().unwrap();
                model.catalog.insert(resources);
                if quiet_empty_check && new_resources && !emitted {
                    model.state = "scanning".into();
                }
            }
            if (new_resources && !emitted)
                || ((!quiet_empty_check || emitted)
                    && (last_update.elapsed() >= Duration::from_secs(1) || next.is_none()))
            {
                self.emit("scan-batch");
                emitted |= new_resources;
                last_update = Instant::now();
            }
            let Some(next) = next.filter(|&next| next > cursor) else {
                break;
            };
            cursor = next;
            std::thread::yield_now();
        }
        self.refresh_copied()?;
        let mut model = self.model.lock().unwrap();
        let state = if partial { "partial" } else { "ready" };
        let changed = model.state != state;
        model.state = state.into();
        Ok(changed)
    }

    pub fn watch(self: &Arc<Self>) {
        let weak = Arc::downgrade(self);
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(Duration::from_secs(3));
                let Some(engine) = weak.upgrade() else {
                    break;
                };
                if engine.config.fixture
                    || engine.running.load(Ordering::Acquire)
                    || engine.scanning.load(Ordering::Acquire)
                {
                    continue;
                }
                let (state, device, found) = {
                    let model = engine.model.lock().unwrap();
                    (
                        model.state.clone(),
                        model.device.clone(),
                        model.catalog.count(),
                    )
                };
                if matches!(
                    state.as_str(),
                    "waiting" | "access" | "busy" | "choose" | "error"
                ) || (matches!(state.as_str(), "ready" | "partial") && found == 0)
                {
                    engine.connect_inner(None, false);
                } else if let Some(device) = device {
                    let Ok(mut guard) = engine.host.try_lock() else {
                        continue;
                    };
                    let devices =
                        guard
                            .as_mut()
                            .and_then(|host| match host.call(Request::Discover) {
                                Ok((Reply::Devices { devices }, _)) => Some(devices),
                                _ => None,
                            });
                    if devices
                        .as_ref()
                        .is_some_and(|devices| devices.iter().any(|d| d.id == device.id))
                    {
                        engine.model.lock().unwrap().devices = devices.unwrap_or_default();
                    } else {
                        guard.take();
                        drop(guard);
                        engine.disconnect();
                        engine.connect_inner(None, false);
                    }
                }
            }
        });
    }

    fn disconnect(&self) {
        {
            let mut model = self.model.lock().unwrap();
            model.catalog = Catalog::default();
            model.device = None;
            model.state = "waiting".into();
            model.device_error = None;
            model.viewport.clear();
            model.plan = None;
        }
        *self.previews.lock().unwrap() = Cache::default();
        self.emit("device-state");
    }

    pub fn query(&self, filter: Filter) -> View {
        self.model.lock().unwrap().catalog.query(filter)
    }

    pub fn page(&self, view: u32, revision: u32, start: u32, count: u32) -> Result<Vec<Tile>> {
        Ok(self
            .model
            .lock()
            .unwrap()
            .catalog
            .page(view, revision, start, count)?)
    }

    pub fn position(&self, id: &str) -> Option<u32> {
        self.model.lock().unwrap().catalog.position(id)
    }

    pub fn select(
        &self,
        action: Select,
        view: u32,
        revision: u32,
    ) -> Result<luciveho_protocol::SelectionSummary> {
        Ok(self
            .model
            .lock()
            .unwrap()
            .catalog
            .select(action, view, revision)?)
    }

    pub fn viewport(&self, ids: Vec<String>, session: u64, version: u32) {
        let mut model = self.model.lock().unwrap();
        if model.session == session && version > model.viewport_version {
            model.viewport_version = version;
            model.viewport = ids.into_iter().take(350).collect();
        }
    }

    pub fn preview(&self, id: String, size: PreviewSize) -> Result<Vec<u8>> {
        let retry = || SourceError::new("previewRetry", "Повторите запрос миниатюры");
        let (resource, session) = {
            let model = self.model.lock().unwrap();
            if model.device.is_none() {
                return Ok(Vec::new());
            }
            (model.catalog.preview_resource(&id), model.session)
        };
        let key = (session, id.clone(), size);
        if let Some(bytes) = self.previews.lock().unwrap().get(&key) {
            return Ok(bytes.to_vec());
        }
        let Some(resource) = resource else {
            return Ok(Vec::new());
        };
        if !self.model.lock().unwrap().viewport.contains(&id) {
            return Err(retry().into());
        }
        if self.running.load(Ordering::Acquire) {
            return Err(retry().into());
        }
        let large = size == PreviewSize::Viewer;
        let original = large && resource.kind == Kind::Photo;
        let sharp = size == PreviewSize::SharpTile;
        if sharp && resource.kind != Kind::Photo {
            return Ok(Vec::new());
        }
        let _decode = self.decode.try_lock().map_err(|_| retry())?;
        let bytes = {
            let mut guard = self.host.lock().unwrap();
            let Some(host) = guard.as_mut().filter(|h| h.session() == session) else {
                return Err(retry().into());
            };
            if self.running.load(Ordering::Acquire)
                || (sharp && self.scanning.load(Ordering::Acquire))
            {
                return Err(retry().into());
            }
            if original || sharp {
                let result = if original {
                    preview::read_original(host, &resource)
                } else {
                    preview::read_tile(host, &resource)
                };
                result.map_err(|error| {
                    if error
                        .downcast_ref::<SourceError>()
                        .is_some_and(preview_can_retry)
                    {
                        return retry().into();
                    }
                    error
                })?
            } else {
                match host.call(Request::Thumbnail {
                    id: resource.id,
                    large,
                }) {
                    Ok((Reply::Image, bytes)) => bytes,
                    Err(error) if preview_can_retry(&error) => return Err(retry().into()),
                    _ => Vec::new(),
                }
            }
        };
        let data = if original {
            preview::decode(&bytes, preview::ORIGINAL_VIEW_EDGE).map_err(|_| {
                SourceError::new(
                    "originalCodec",
                    "Windows не смогла открыть формат оригинала. Файл можно скопировать.",
                )
            })?
        } else if bytes.is_empty() {
            bytes
        } else {
            let edge = match size {
                PreviewSize::Thumbnail => 720,
                PreviewSize::Viewer => 2400,
                PreviewSize::SharpTile => preview::SHARP_TILE_EDGE,
            };
            preview::decode(&bytes, edge).unwrap_or_default()
        };
        if self.model.lock().unwrap().session != session {
            return Ok(Vec::new());
        }
        self.previews.lock().unwrap().put(key, &data);
        Ok(data)
    }

    pub fn destination(&self, path: PathBuf) -> Result<Folder> {
        let path = disk::destination(&path)?;
        let folder = folder(path.to_str().ok_or("Неподдерживаемый путь")?.to_owned());
        self.store
            .lock()
            .unwrap()
            .set_setting("destination", &folder.path)?;
        {
            let mut model = self.model.lock().unwrap();
            model.folder = Some(folder.clone());
            model.plan = None;
        }
        self.refresh_copied()?;
        Ok(folder)
    }

    pub fn forget_destination(&self) -> Result<()> {
        self.store.lock().unwrap().forget_setting("destination")?;
        let mut model = self.model.lock().unwrap();
        model.folder = None;
        model.plan = None;
        model.catalog.set_copied(HashSet::new());
        Ok(())
    }

    fn refresh_copied(&self) -> Result<()> {
        if !self.config.fixture {
            return Ok(());
        }
        let (path, source, groups) = {
            let model = self.model.lock().unwrap();
            let Some(path) = model.folder.as_ref().map(|path| path.path.clone()) else {
                return Ok(());
            };
            let Some(source) = model.device.as_ref().map(pseudonym) else {
                return Ok(());
            };
            let groups: Vec<_> = model
                .catalog
                .resources()
                .map(|(id, rows)| {
                    (
                        id.to_owned(),
                        rows.iter()
                            .map(|r| (r.persistent_id.clone(), r.bytes))
                            .collect::<Vec<_>>(),
                    )
                })
                .collect();
            (path, source, groups)
        };
        let history = self.store.lock().unwrap().repeat_index(&source, &path)?;
        let mut copied = HashSet::new();
        let root = Path::new(&path);
        for (id, rows) in groups {
            if rows.iter().all(|(key, size)| {
                let Some(key) = key.as_ref() else {
                    return false;
                };
                size.is_some()
                    && history.get(key).is_some_and(|entries| {
                        entries.iter().any(|entry| {
                            entry.expected == *size
                                && entry
                                    .destination
                                    .as_deref()
                                    .and_then(|path| disk::path_in(root, path).ok())
                                    .is_some_and(|path| {
                                        import::file_hash(&path).is_ok_and(|(len, hash)| {
                                            entry.length == Some(len)
                                                && entry.hash.as_ref() == Some(&hash)
                                        })
                                    })
                        })
                    })
            }) {
                copied.insert(id);
            }
        }
        self.model.lock().unwrap().catalog.set_copied(copied);
        Ok(())
    }

    pub fn plan(
        &self,
        token: String,
        revision: u32,
        by_month: bool,
        allow_partial: bool,
    ) -> Result<PlanInfo> {
        let (source, path, groups, selection, incomplete, session) = {
            let model = self.model.lock().unwrap();
            let selection = model.catalog.summary();
            if selection.revision != revision {
                return Err("Выбор изменился, проверьте состав".into());
            }
            let source = pseudonym(model.device.as_ref().ok_or("Источник отключён")?);
            let path = model
                .folder
                .as_ref()
                .filter(|folder| folder.token == token)
                .ok_or("Выберите папку назначения")?
                .path
                .clone();
            let incomplete = model.state != "ready";
            if incomplete && !allow_partial && (model.state != "scanning" || selection.tracks_new) {
                return Err(
                    if model.catalog.tracks_new_batches() && model.state == "scanning" {
                        "Дождитесь конца обхода или выберите «Только найденные сейчас»"
                    } else {
                        "Обход не завершён. Подтвердите копирование найденного"
                    }
                    .into(),
                );
            }
            (
                source,
                path,
                model.catalog.selected_resources(),
                selection,
                incomplete,
                model.session,
            )
        };
        let (job, files) = import::new_job(source, Path::new(&path), by_month, groups)?;
        let plan = PlanInfo {
            id: job.id.clone(),
            selection,
            incomplete,
            path,
        };
        self.model.lock().unwrap().plan = Some(Plan {
            job,
            files,
            revision,
            session,
            token,
        });
        Ok(plan)
    }

    pub fn start(self: &Arc<Self>, id: String) -> Result<()> {
        let plan = {
            let mut model = self.model.lock().unwrap();
            let plan = model
                .plan
                .take()
                .filter(|plan| plan.job.id == id)
                .ok_or("План недоступен")?;
            if model.session != plan.session
                || model.catalog.summary().revision != plan.revision
                || model
                    .folder
                    .as_ref()
                    .is_none_or(|folder| folder.token != plan.token)
                || model
                    .device
                    .as_ref()
                    .is_none_or(|device| pseudonym(device) != plan.job.source)
            {
                return Err("Исходные данные плана изменились".into());
            }
            plan
        };
        if self.running.swap(true, Ordering::AcqRel) {
            return Err("Копирование уже идёт".into());
        }
        if let Err(error) = self.store.lock().unwrap().add_job(&plan.job, &plan.files) {
            self.running.store(false, Ordering::Release);
            return Err(error);
        }
        self.launch(plan.job);
        Ok(())
    }

    pub fn resume(self: &Arc<Self>, id: String) -> Result<()> {
        if self.running.load(Ordering::Acquire) {
            return Err("Копирование уже идёт".into());
        }
        let job = self.store.lock().unwrap().job(&id)?;
        if matches!(
            job.state.as_str(),
            "paused" | "running" | "queued" | "interrupted"
        ) {
            import::recover(&self.store, &job)?;
            import::recheck_completed(&self.store, &job)?;
        }
        let rows = self.store.lock().unwrap().files(&id)?;
        if rows
            .iter()
            .all(|row| matches!(row.state.as_str(), "committed" | "existing"))
        {
            self.store.lock().unwrap().set_job(&id, "finished")?;
            self.model.lock().unwrap().job = Some(id);
            self.emit("finished");
            return Ok(());
        }
        let replacements = {
            let model = self.model.lock().unwrap();
            let current = model.device.as_ref().ok_or("Подключите исходный телефон")?;
            if pseudonym(current) != job.source {
                return Err("Подключите исходный телефон".into());
            }
            if model.state != "ready" {
                return Err("Дождитесь обхода исходного телефона".into());
            }
            let mut index: HashMap<&str, Option<&luciveho_protocol::Resource>> = HashMap::new();
            for (_, resources) in model.catalog.resources() {
                for resource in resources {
                    if let Some(key) = &resource.persistent_id {
                        index
                            .entry(key)
                            .and_modify(|candidate| *candidate = None)
                            .or_insert(Some(resource));
                    }
                }
            }
            let mut replacements = vec![];
            for mut row in rows
                .into_iter()
                .filter(|row| !matches!(row.state.as_str(), "committed" | "existing" | "prepared"))
            {
                let resource = row
                    .key
                    .as_deref()
                    .and_then(|key| index.get(key))
                    .copied()
                    .flatten()
                    .filter(|resource| {
                        resource.name == row.name
                            && resource.captured == row.date
                            && resource.bytes == row.expected
                    })
                    .ok_or("Часть ресурсов изменилась или недоступна. Выберите их заново")?;
                row.object_id = resource.id.clone();
                replacements.push(row);
            }
            replacements
        };
        if self.running.swap(true, Ordering::AcqRel) {
            return Err("Копирование уже идёт".into());
        }
        for row in replacements {
            if let Err(error) = self.store.lock().unwrap().put_file(&id, &row) {
                self.running.store(false, Ordering::Release);
                return Err(error);
            }
        }
        self.launch(job);
        Ok(())
    }

    fn launch(self: &Arc<Self>, job: Job) {
        self.control.store(RUN, Ordering::Release);
        self.model.lock().unwrap().job = Some(job.id.clone());
        self.emit("progress");
        let engine = self.clone();
        std::thread::spawn(move || {
            let mut last_update = Instant::now();
            let result = {
                let mut guard = engine.host.lock().unwrap();
                if let Some(host) = guard.as_mut() {
                    import::execute(
                        &engine.store,
                        &job,
                        host,
                        &engine.control,
                        |current| {
                            if engine.config.fixture {
                                let fault = engine.config.checkpoint.as_deref();
                                if matches!(
                                    (fault, current),
                                    (Some("writing"), Checkpoint::Writing)
                                        | (Some("prepared"), Checkpoint::Prepared)
                                        | (Some("published"), Checkpoint::Published)
                                ) {
                                    std::process::exit(89);
                                }
                            }
                            Ok(())
                        },
                        |bytes| {
                            engine.in_flight.store(bytes, Ordering::Release);
                            if last_update.elapsed() >= Duration::from_millis(400) {
                                last_update = Instant::now();
                                engine.emit("progress");
                            }
                        },
                    )
                } else {
                    Err("Источник отключён".into())
                }
            };
            engine.in_flight.store(0, Ordering::Release);
            if result.is_err() {
                let _ = engine.store.lock().unwrap().set_job(&job.id, "interrupted");
            }
            if engine
                .host
                .lock()
                .unwrap()
                .as_ref()
                .is_some_and(|host| !host.healthy())
            {
                engine.disconnect();
            }
            engine.running.store(false, Ordering::Release);
            let _ = engine.refresh_copied();
            engine.emit("finished");
        });
    }

    pub fn discard(&self, id: &str) -> Result<()> {
        if self.running.load(Ordering::Acquire) {
            return Err("Сначала остановите копирование".into());
        }
        let job = self.store.lock().unwrap().job(id)?;
        import::discard(&self.store, &job)?;
        self.emit("finished");
        Ok(())
    }

    pub fn stop_job(&self, cancel: bool) -> Result<()> {
        if !self.running.load(Ordering::Acquire) {
            return Err("Копирование уже остановлено".into());
        }
        self.control
            .store(if cancel { CANCEL } else { PAUSE }, Ordering::Release);
        Ok(())
    }
}

fn preview_can_retry(error: &SourceError) -> bool {
    matches!(
        error.code.as_str(),
        "busy" | "access" | "timeout" | "disconnected"
    )
}
