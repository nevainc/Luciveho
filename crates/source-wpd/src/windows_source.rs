use luciveho_protocol::{Device, Kind, MAX_BINARY, Resource};
use luciveho_source::{Batch, Result, Source, SourceError};
use std::collections::{HashMap, HashSet, VecDeque};
use windows::{
    Win32::{
        Devices::PortableDevices::*,
        Foundation::{GENERIC_READ, PROPERTYKEY, S_FALSE, SYSTEMTIME},
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
                CoTaskMemFree, CoUninitialize, IStream, STGM_READ,
                StructuredStorage::{PropVariantClear, PropVariantToFileTime},
            },
            Time::FileTimeToSystemTime,
            Variant::PSTF_UTC,
        },
    },
    core::{HSTRING, PWSTR, w},
};

pub(crate) struct Apartment;
impl Apartment {
    pub(crate) fn open() -> windows::core::Result<Self> {
        // The helper creates and drops all WPD interfaces on its one COM thread.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

struct AllocatedString(PWSTR);
impl AllocatedString {
    fn get(&self) -> Option<String> {
        if self.0.is_null() {
            None
        } else {
            unsafe { self.0.to_string().ok() }
        }
    }
}
impl Drop for AllocatedString {
    fn drop(&mut self) {
        unsafe { CoTaskMemFree(Some(self.0.0.cast())) };
    }
}

fn error(operation: &'static str, error: windows::core::Error) -> SourceError {
    let code = error.code().0 as u32;
    let category = match code {
        0x80070005 | 0x800704ec => "access",
        0x80070020 | 0x800700aa => "busy",
        0x8007048f | 0x8007001f | 0x80070037 | 0x800706ba => "disconnected",
        0x8007001e | 0x80042007 => "readFault",
        0x8007065d => "sourceFormat",
        _ => "wpd",
    };
    SourceError::new(category, format!("{operation} · HRESULT 0x{code:08X}"))
}

pub fn create() -> Result<Box<dyn Source>> {
    let apartment = Apartment::open().map_err(|e| error("CoInitializeEx", e))?;
    let manager = unsafe { CoCreateInstance(&PortableDeviceManager, None, CLSCTX_INPROC_SERVER) }
        .map_err(|e| error("PortableDeviceManager", e))?;
    Ok(Box::new(Wpd {
        manager,
        devices: Vec::new(),
        opened: None,
        reader: None,
        _apartment: apartment,
    }))
}

struct Wpd {
    manager: IPortableDeviceManager,
    devices: Vec<Device>,
    opened: Option<Opened>,
    reader: Option<Reader>,
    _apartment: Apartment,
}

struct Opened {
    device: IPortableDevice,
    content: IPortableDeviceContent,
    props: IPortableDeviceProperties,
    keys: IPortableDeviceKeyCollection,
    transfer: IPortableDeviceResources,
    parents: VecDeque<String>,
    seen: HashSet<String>,
    objects: HashMap<String, Object>,
    enumerator: Option<IEnumPortableDeviceObjectIDs>,
    pending: VecDeque<String>,
    cursor: u32,
    partial: bool,
}

struct Object {
    id: String,
    length: Option<u64>,
}

impl Drop for Opened {
    fn drop(&mut self) {
        self.enumerator = None;
        let _ = unsafe { self.device.Close() };
    }
}

impl Opened {
    fn values(&self, id: &str) -> Result<IPortableDeviceValues> {
        unsafe { self.props.GetValues(&HSTRING::from(id), &self.keys) }
            .map_err(|e| error("GetValues", e))
    }

    fn next_id(&mut self) -> Result<Option<String>> {
        loop {
            if let Some(id) = self.pending.pop_front() {
                if self.seen.insert(id.clone()) {
                    return Ok(Some(id));
                }
                continue;
            }
            if let Some(enumerator) = self.enumerator.as_ref() {
                let mut slots = [PWSTR::null(); 64];
                let mut fetched = 0;
                let status = unsafe { enumerator.Next(&mut slots, &mut fetched) };
                let slots = slots.map(AllocatedString);
                if status.is_err() {
                    let failure = error(
                        "EnumObjects.Next",
                        windows::core::Error::from_hresult(status),
                    );
                    self.enumerator = None;
                    if failure.code == "disconnected" {
                        return Err(failure);
                    }
                    self.partial = true;
                    continue;
                }
                self.pending.extend(
                    slots
                        .into_iter()
                        .take(fetched as usize)
                        .filter_map(|s| s.get()),
                );
                if status == S_FALSE || fetched == 0 {
                    self.enumerator = None;
                }
                continue;
            }
            let Some(parent) = self.parents.pop_front() else {
                return Ok(None);
            };
            match unsafe { self.content.EnumObjects(0, &HSTRING::from(&parent), None) } {
                Ok(enumerator) => self.enumerator = Some(enumerator),
                Err(e) => {
                    let failure = error("EnumObjects", e);
                    if failure.code == "disconnected" {
                        return Err(failure);
                    }
                    if parent == "DEVICE" {
                        return Err(failure);
                    }
                    self.partial = true;
                }
            }
        }
    }

    fn stream(&self, id: &str, key: &PROPERTYKEY) -> Result<Reader> {
        let object = self
            .objects
            .get(id)
            .ok_or_else(|| SourceError::new("notFound", "Объект не обнаружен"))?;
        let mut preferred = 0;
        let mut stream = None;
        unsafe {
            self.transfer.GetStream(
                &HSTRING::from(&object.id),
                key,
                STGM_READ.0,
                &mut preferred,
                &mut stream,
            )
        }
        .map_err(|e| error("GetStream", e))?;
        let stream = stream.ok_or_else(|| SourceError::new("wpd", "Нет потока ресурса"))?;
        Ok(Reader {
            stream,
            end: false,
            block: (preferred as usize).clamp(16 * 1024, 256 * 1024),
            length: (*key == WPD_RESOURCE_DEFAULT)
                .then_some(object.length)
                .flatten(),
            transferred: 0,
        })
    }
}

struct Reader {
    stream: IStream,
    end: bool,
    block: usize,
    length: Option<u64>,
    transferred: u64,
}

impl Reader {
    fn next(&mut self, bytes: &mut [u8]) -> Result<usize> {
        let count = self.read(bytes)?;
        self.transferred += count as u64;
        if count == 0 && !self.end {
            // Apple WPD may use S_OK with zero bytes at EOF. Accept this only
            // after receiving the full length reported for the original.
            self.end = confirmed_length(self.length, self.transferred);
            if !self.end {
                return Err(SourceError::new(
                    "wpd",
                    "Поток остановился без признака конца",
                ));
            }
        }
        Ok(count)
    }

    fn read(&mut self, bytes: &mut [u8]) -> Result<usize> {
        if self.end {
            return Ok(0);
        }
        let limit = bytes.len().min(self.block);
        let mut count = 0;
        let status = unsafe {
            self.stream
                .Read(bytes.as_mut_ptr().cast(), limit as u32, Some(&mut count))
        };
        if status.is_err() {
            return Err(error(
                "IStream.Read",
                windows::core::Error::from_hresult(status),
            ));
        }
        self.end = status == S_FALSE;
        if count as usize > limit {
            return Err(SourceError::new(
                "wpd",
                "Поток вернул недопустимое число байтов",
            ));
        }
        Ok(count as usize)
    }
}

fn confirmed_length(expected: Option<u64>, transferred: u64) -> bool {
    transferred != 0 && expected == Some(transferred)
}

fn string(values: &IPortableDeviceValues, key: &PROPERTYKEY) -> Option<String> {
    let value = AllocatedString(unsafe { values.GetStringValue(key).ok()? });
    value.get().filter(|value| !value.is_empty())
}

fn date(values: &IPortableDeviceValues) -> (Option<String>, Option<String>) {
    for (key, label) in [
        (WPD_OBJECT_DATE_AUTHORED, "authored"),
        (WPD_OBJECT_DATE_CREATED, "created"),
        (WPD_OBJECT_DATE_MODIFIED, "modified"),
    ] {
        let Ok(mut value) = (unsafe { values.GetValue(&key) }) else {
            continue;
        };
        let converted = unsafe { PropVariantToFileTime(&value, PSTF_UTC) };
        let _ = unsafe { PropVariantClear(&mut value) };
        let Ok(converted) = converted else {
            continue;
        };
        let mut time = SYSTEMTIME::default();
        if unsafe { FileTimeToSystemTime(&converted, &mut time) }.is_ok() {
            return (
                Some(format!(
                    "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
                    time.wYear, time.wMonth, time.wDay, time.wHour, time.wMinute, time.wSecond
                )),
                Some(label.into()),
            );
        }
    }
    (None, None)
}

fn parse(id: String, values: &IPortableDeviceValues) -> (bool, Option<Resource>) {
    let kind = unsafe { values.GetGuidValue(&WPD_OBJECT_CONTENT_TYPE) }.ok();
    if kind.is_some_and(|kind| {
        matches!(
            kind,
            WPD_CONTENT_TYPE_FOLDER | WPD_CONTENT_TYPE_FUNCTIONAL_OBJECT
        )
    }) {
        return (true, None);
    }
    let name =
        string(values, &WPD_OBJECT_ORIGINAL_FILE_NAME).or_else(|| string(values, &WPD_OBJECT_NAME));
    let extension = name
        .as_deref()
        .and_then(|name| name.rsplit_once('.'))
        .map(|(_, ext)| ext.to_ascii_lowercase());
    let media = match (kind, extension.as_deref()) {
        (Some(WPD_CONTENT_TYPE_IMAGE), _)
        | (_, Some("jpg" | "jpeg" | "heic" | "heif" | "png" | "gif" | "dng" | "tif" | "webp")) => {
            Kind::Photo
        }
        (Some(WPD_CONTENT_TYPE_VIDEO), _)
        | (_, Some("mov" | "mp4" | "m4v" | "avi" | "mpeg" | "3gp")) => Kind::Video,
        (_, Some("aae" | "xmp")) => Kind::Sidecar,
        (None, None) => return (true, None),
        _ => return (false, None),
    };
    let default_name = match media {
        Kind::Photo => "Фото",
        Kind::Video => "Видео",
        Kind::Sidecar => "Файл правок",
    };
    let (captured, date_source) = date(values);
    (
        false,
        Some(Resource {
            id,
            name: name.unwrap_or_else(|| default_name.into()),
            kind: media,
            captured,
            date_source,
            persistent_id: string(values, &WPD_OBJECT_PERSISTENT_UNIQUE_ID),
            bytes: unsafe { values.GetUnsignedLargeIntegerValue(&WPD_OBJECT_SIZE) }
                .ok()
                .filter(|&value| value > 0),
            width: unsafe { values.GetUnsignedIntegerValue(&WPD_MEDIA_WIDTH) }
                .ok()
                .filter(|&value| value > 0),
            height: unsafe { values.GetUnsignedIntegerValue(&WPD_MEDIA_HEIGHT) }
                .ok()
                .filter(|&value| value > 0),
            duration: unsafe { values.GetUnsignedLargeIntegerValue(&WPD_MEDIA_DURATION) }
                .ok()
                .and_then(|ms| u32::try_from(ms / 1000).ok())
                .filter(|&value| value > 0),
            group: None,
        }),
    )
}

impl Source for Wpd {
    fn discover(&mut self) -> Result<Vec<Device>> {
        let mut count = 0;
        unsafe {
            self.manager
                .RefreshDeviceList()
                .map_err(|e| error("RefreshDeviceList", e))?;
            self.manager
                .GetDevices(std::ptr::null_mut(), &mut count)
                .map_err(|e| error("GetDevices", e))?;
        }
        if count == 0 {
            self.devices.clear();
            return Ok(vec![]);
        }
        if count > 4096 {
            return Err(SourceError::new("wpd", "Список устройств слишком велик"));
        }
        let mut output = vec![PWSTR::null(); count as usize];
        let result = unsafe { self.manager.GetDevices(output.as_mut_ptr(), &mut count) };
        let output = output.into_iter().map(AllocatedString).collect::<Vec<_>>();
        result.map_err(|e| error("GetDevices", e))?;
        let mut devices = vec![];
        for id in output
            .iter()
            .take(count as usize)
            .filter_map(AllocatedString::get)
        {
            let path = HSTRING::from(&id);
            let mut size = 0;
            let manufacturer = unsafe {
                self.manager
                    .GetDeviceManufacturer(&path, PWSTR::null(), &mut size)
                    .ok();
                if (1..=4096).contains(&size) {
                    let mut buf = vec![0; size as usize];
                    self.manager
                        .GetDeviceManufacturer(&path, PWSTR(buf.as_mut_ptr()), &mut size)
                        .ok()
                        .map(|()| from_wide(&buf))
                } else {
                    None
                }
            };
            let apple = manufacturer
                .as_deref()
                .is_some_and(|s| s.to_ascii_lowercase().contains("apple"))
                || id.to_ascii_lowercase().contains("vid_05ac");
            if !apple {
                continue;
            }
            let mut name = vec![0; 512];
            let mut size = name.len() as u32;
            let name = unsafe {
                self.manager
                    .GetDeviceFriendlyName(&path, PWSTR(name.as_mut_ptr()), &mut size)
            }
            .map(|()| from_wide(&name))
            .unwrap_or_else(|_| "Устройство Apple".into());
            devices.push(Device { id, name });
        }
        self.devices.clone_from(&devices);
        Ok(devices)
    }

    fn open_read_only(&mut self, id: &str) -> Result<Device> {
        self.close();
        if !self.devices.iter().any(|device| device.id == id) {
            self.discover()?;
        }
        let device = self
            .devices
            .iter()
            .find(|device| device.id == id)
            .cloned()
            .ok_or_else(|| SourceError::new("disconnected", "Устройство недоступно"))?;
        let opened: IPortableDevice =
            unsafe { CoCreateInstance(&PortableDeviceFTM, None, CLSCTX_INPROC_SERVER) }
                .map_err(|e| error("PortableDeviceFTM", e))?;
        let client: IPortableDeviceValues =
            unsafe { CoCreateInstance(&PortableDeviceValues, None, CLSCTX_INPROC_SERVER) }
                .map_err(|e| error("PortableDeviceValues", e))?;
        let (content, props, transfer, keys) = unsafe {
            client
                .SetStringValue(&WPD_CLIENT_NAME, w!("Luciveho"))
                .map_err(|e| error("ClientName", e))?;
            client
                .SetUnsignedIntegerValue(&WPD_CLIENT_DESIRED_ACCESS, GENERIC_READ.0)
                .map_err(|e| error("DesiredAccess", e))?;
            opened
                .Open(&HSTRING::from(id), &client)
                .map_err(|e| error("Open", e))?;
            let content = opened.Content().map_err(|e| error("Content", e))?;
            let props = content.Properties().map_err(|e| error("Properties", e))?;
            let transfer = content.Transfer().map_err(|e| error("Transfer", e))?;
            let keys: IPortableDeviceKeyCollection =
                CoCreateInstance(&PortableDeviceKeyCollection, None, CLSCTX_INPROC_SERVER)
                    .map_err(|e| error("PortableDeviceKeyCollection", e))?;
            for key in [
                WPD_OBJECT_CONTENT_TYPE,
                WPD_OBJECT_ORIGINAL_FILE_NAME,
                WPD_OBJECT_NAME,
                WPD_OBJECT_SIZE,
                WPD_OBJECT_PERSISTENT_UNIQUE_ID,
                WPD_OBJECT_DATE_AUTHORED,
                WPD_OBJECT_DATE_CREATED,
                WPD_OBJECT_DATE_MODIFIED,
                WPD_MEDIA_WIDTH,
                WPD_MEDIA_HEIGHT,
                WPD_MEDIA_DURATION,
            ] {
                keys.Add(&key).map_err(|e| error("KeyCollection.Add", e))?;
            }
            (content, props, transfer, keys)
        };
        self.opened = Some(Opened {
            device: opened,
            content,
            props,
            transfer,
            keys,
            parents: VecDeque::from(["DEVICE".into()]),
            seen: HashSet::from(["DEVICE".into()]),
            objects: HashMap::new(),
            enumerator: None,
            pending: VecDeque::new(),
            cursor: 0,
            partial: false,
        });
        Ok(device)
    }

    fn enumerate(&mut self, cursor: u32, limit: u16) -> Result<Batch> {
        let opened = self.opened.as_mut().ok_or_else(closed)?;
        if cursor != opened.cursor {
            return Err(SourceError::new("cursor", "Порядок обхода изменился"));
        }
        let mut resources = vec![];
        for _ in 0..limit {
            let Some(id) = opened.next_id()? else {
                return Ok(Batch {
                    resources,
                    next: None,
                    partial: opened.partial,
                });
            };
            match opened.values(&id) {
                Ok(values) => {
                    let key = format!("wpd-{}", opened.objects.len());
                    let (container, resource) = parse(key.clone(), &values);
                    if container {
                        opened.parents.push_back(id);
                    } else if let Some(resource) = resource {
                        opened.objects.insert(
                            key,
                            Object {
                                id,
                                length: resource.bytes,
                            },
                        );
                        resources.push(resource);
                    }
                }
                Err(failure) if failure.code == "disconnected" => return Err(failure),
                Err(_) => {
                    opened.partial = true;
                    opened.parents.push_back(id);
                }
            }
        }
        opened.cursor = opened
            .cursor
            .checked_add(1)
            .ok_or_else(|| SourceError::new("limit", "Слишком много страниц"))?;
        Ok(Batch {
            resources,
            next: Some(opened.cursor),
            partial: opened.partial,
        })
    }

    fn metadata(&mut self, ids: &[String]) -> Result<Vec<Resource>> {
        let opened = self.opened.as_ref().ok_or_else(closed)?;
        let mut records = vec![];
        for id in ids.iter().take(512) {
            if let Some(object) = opened.objects.get(id) {
                if let Ok(values) = opened.values(&object.id) {
                    records.extend(parse(id.clone(), &values).1);
                }
            }
        }
        Ok(records)
    }

    fn thumbnail(&mut self, id: &str, _large: bool) -> Result<Vec<u8>> {
        let mut stream = self
            .opened
            .as_ref()
            .ok_or_else(closed)?
            .stream(id, &WPD_RESOURCE_THUMBNAIL)?;
        let mut bytes = vec![];
        let mut buffer = vec![0; stream.block];
        loop {
            // Some WPD drivers return S_OK with zero bytes at the end of a thumbnail.
            // The caller validates the image before displaying it.
            let count = stream.read(&mut buffer)?;
            if count == 0 {
                return Ok(bytes);
            }
            if bytes.len() + count > MAX_BINARY {
                return Err(SourceError::new("limit", "Превью слишком велико"));
            }
            bytes.extend_from_slice(&buffer[..count]);
        }
    }

    fn begin_read(&mut self, id: &str) -> Result<()> {
        self.reader = Some(
            self.opened
                .as_ref()
                .ok_or_else(closed)?
                .stream(id, &WPD_RESOURCE_DEFAULT)?,
        );
        Ok(())
    }

    fn next_block(&mut self, buffer: &mut [u8]) -> Result<usize> {
        let count = self.reader.as_mut().ok_or_else(closed)?.next(buffer)?;
        if count == 0 {
            self.reader = None;
        }
        Ok(count)
    }

    fn cancel(&mut self) {
        self.reader = None;
    }
    fn close(&mut self) {
        self.cancel();
        self.opened = None;
    }
}

impl Drop for Wpd {
    fn drop(&mut self) {
        self.close();
    }
}

fn from_wide(buffer: &[u16]) -> String {
    String::from_utf16_lossy(&buffer[..buffer.iter().position(|&n| n == 0).unwrap_or(buffer.len())])
}

fn closed() -> SourceError {
    SourceError::new("disconnected", "Сессия WPD закрыта")
}

#[cfg(test)]
mod tests {
    use super::confirmed_length;

    #[test]
    fn only_a_complete_known_length_confirms_eof_without_s_false() {
        let length = 5 * 1024 * 1024 * 1024;
        assert!(confirmed_length(Some(length), length));
        assert!(!confirmed_length(Some(length), length - 1));
        assert!(!confirmed_length(Some(length), length + 1));
        assert!(!confirmed_length(None, length));
        assert!(!confirmed_length(Some(0), 0));
    }
}
