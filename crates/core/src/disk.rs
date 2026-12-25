use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
};

#[cfg(unix)]
#[derive(Debug)]
pub struct Volume {
    pub id: String,
    pub free: u64,
    pub max_file: u64,
}

pub fn destination(path: &Path) -> io::Result<PathBuf> {
    let path = path.canonicalize()?;
    if !path.is_dir() {
        return Err(io::Error::other("Назначение должно быть папкой"));
    }
    Ok(path)
}

pub fn regular(path: &Path) -> io::Result<File> {
    let metadata = path.symlink_metadata()?;
    if !metadata.is_file() || redirected(&metadata) {
        return Err(io::Error::other("Ссылка или неподдерживаемый тип файла"));
    }
    File::open(path)
}

fn redirected(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const REPARSE_POINT: u32 = 0x400;
        metadata.file_attributes() & REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    metadata.file_type().is_symlink()
}

pub fn subfolder(root: &Path, date: Option<&str>, by_month: bool) -> io::Result<PathBuf> {
    if !by_month {
        return Ok(root.to_owned());
    }
    let parts: Vec<&str> = match date.and_then(date_path) {
        Some((year, month)) => vec![year, month],
        None => vec!["Без даты"],
    };
    let mut path = root.to_owned();
    for part in parts {
        path.push(part);
        match fs::create_dir(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
        let info = path.symlink_metadata()?;
        if !info.is_dir() || redirected(&info) || !path.canonicalize()?.starts_with(root) {
            return Err(io::Error::other("Небезопасный путь назначения"));
        }
    }
    Ok(path)
}

fn date_path(date: &str) -> Option<(&str, &str)> {
    let year = date.get(..4)?;
    let month = date.get(5..7)?;
    (year.bytes().all(|b| b.is_ascii_digit())
        && date.as_bytes().get(4) == Some(&b'-')
        && month.parse::<u8>().is_ok_and(|n| (1..=12).contains(&n)))
    .then_some((year, month))
}

pub fn sanitize(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let mut value: String = base
        .chars()
        .map(|ch| {
            if ch.is_control() || "<>:\"/\\|?*".contains(ch) {
                '_'
            } else {
                ch
            }
        })
        .collect();
    value = value.trim_end_matches([' ', '.']).to_owned();
    if value.is_empty() {
        value = "Файл".into();
    }
    let stem = value
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    let numbered = ["COM", "LPT"].iter().any(|prefix| {
        stem.strip_prefix(prefix).is_some_and(|suffix| {
            matches!(
                suffix,
                "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    });
    if numbered
        || matches!(
            stem.as_str(),
            "CON" | "NUL" | "AUX" | "PRN" | "CONIN$" | "CONOUT$"
        )
    {
        value.insert(0, '_');
    }
    let (stem, extension) = split(&value);
    let extension: String = extension.chars().take(24).collect();
    let stem: String = stem.chars().take(80).collect();
    format!("{stem}{extension}")
}

fn split(name: &str) -> (&str, &str) {
    match name.rfind('.').filter(|&index| index > 0) {
        Some(index) => name.split_at(index),
        None => (name, ""),
    }
}

pub fn numbered(name: &str, suffix: u32) -> String {
    let name = sanitize(name);
    if suffix <= 1 {
        return name;
    }
    let (stem, extension) = split(&name);
    format!("{stem} ({suffix}){extension}")
}

pub fn path_in(root: &Path, candidate: &str) -> io::Result<PathBuf> {
    let path = PathBuf::from(candidate);
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("Путь без родителя"))?;
    if !path.starts_with(root) || parent.canonicalize()? != parent {
        return Err(io::Error::other("Путь вышел за пределы назначения"));
    }
    Ok(path)
}

#[cfg(unix)]
pub fn volume(path: &Path) -> io::Result<Volume> {
    use std::{
        ffi::CString,
        os::unix::{ffi::OsStrExt, fs::MetadataExt},
    };
    let metadata = path.metadata()?;
    let encoded = CString::new(path.as_os_str().as_bytes())?;
    let mut stat = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // statvfs initializes the whole structure on success.
    if unsafe { libc::statvfs(encoded.as_ptr(), stat.as_mut_ptr()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let stat = unsafe { stat.assume_init() };
    Ok(Volume {
        id: format!("{}:{}", metadata.dev(), metadata.ino()),
        free: (stat.f_bavail as u64).saturating_mul(stat.f_frsize as u64),
        max_file: u64::MAX,
    })
}

#[cfg(unix)]
pub fn file_identity(file: &File) -> io::Result<String> {
    use std::os::unix::fs::MetadataExt;
    let metadata = file.metadata()?;
    Ok(format!("{}:{}", metadata.dev(), metadata.ino()))
}

#[cfg(target_os = "macos")]
pub fn publish(temp: &Path, target: &Path) -> io::Result<()> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let temp = CString::new(temp.as_os_str().as_bytes())?;
    let target = CString::new(target.as_os_str().as_bytes())?;
    // RENAME_EXCL makes the existence check and publication atomic.
    if unsafe { libc::renamex_np(temp.as_ptr(), target.as_ptr(), libc::RENAME_EXCL) } == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn publish(temp: &Path, target: &Path) -> io::Result<()> {
    fs::hard_link(temp, target)?;
    fs::remove_file(temp)
}

#[cfg(windows)]
pub use luciveho_platform_windows::{file_identity, publish, volume};

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sanitizes_windows_names_and_limits_encoded_length() {
        assert_eq!(sanitize("../folder\\CON.jpg"), "_CON.jpg");
        assert_eq!(sanitize("LPT². "), "_LPT²");
        assert_eq!(sanitize("a:b?.jpeg"), "a_b_.jpeg");
        assert_eq!(numbered("One.jpg", 2), "One (2).jpg");
        assert!(sanitize(&"🌚".repeat(300)).encode_utf16().count() < 255);
    }

    #[test]
    fn concurrent_publication_does_not_replace() {
        let dir = tempfile::tempdir().unwrap();
        let staging = dir.path().join("temp");
        let target = dir.path().join("target");
        fs::write(&staging, b"source").unwrap();
        fs::write(&target, b"user file").unwrap();
        assert_eq!(
            publish(&staging, &target).unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(fs::read(&target).unwrap(), b"user file");
        assert_eq!(fs::read(&staging).unwrap(), b"source");
    }
}
