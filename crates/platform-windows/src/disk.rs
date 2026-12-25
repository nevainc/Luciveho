use std::fs::File;
pub struct Volume {
    pub id: String,
    pub free: u64,
    pub max_file: u64,
}
use std::{
    io,
    os::windows::{ffi::OsStrExt, io::AsRawHandle},
    path::Path,
};
use windows::{
    Win32::Storage::FileSystem::{
        GetDiskFreeSpaceExW, GetVolumeInformationW, GetVolumePathNameW, MOVEFILE_WRITE_THROUGH,
        MoveFileExW,
    },
    core::PCWSTR,
};

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

fn error(e: windows::core::Error) -> io::Error {
    let code = e.code().0 as u32;
    if code & 0xFFFF_0000 == 0x8007_0000 {
        io::Error::from_raw_os_error((code & 0xFFFF) as i32)
    } else {
        io::Error::other(e.to_string())
    }
}

pub fn volume(path: &Path) -> io::Result<Volume> {
    let path = wide(path);
    let mut root = vec![0u16; 32768];
    let mut serial = 0;
    let mut filesystem = [0u16; 64];
    let mut free = 0;
    // The UTF-16 buffers are null-terminated or sized for the corresponding Win32 output.
    unsafe {
        GetVolumePathNameW(PCWSTR(path.as_ptr()), &mut root).map_err(error)?;
        GetVolumeInformationW(
            PCWSTR(root.as_ptr()),
            None,
            Some(&mut serial),
            None,
            None,
            Some(&mut filesystem),
        )
        .map_err(error)?;
        GetDiskFreeSpaceExW(PCWSTR(path.as_ptr()), Some(&mut free), None, None).map_err(error)?;
    }
    let end = filesystem
        .iter()
        .position(|&n| n == 0)
        .unwrap_or(filesystem.len());
    let name = String::from_utf16_lossy(&filesystem[..end]);
    let max_file = if name.eq_ignore_ascii_case("FAT32") {
        u64::from(u32::MAX)
    } else {
        u64::MAX
    };
    Ok(Volume {
        id: format!("{serial:08x}:{name}"),
        free,
        max_file,
    })
}

pub fn publish(temp: &Path, target: &Path) -> io::Result<()> {
    let temp = wide(temp);
    let target = wide(target);
    // Without REPLACE_EXISTING or COPY_ALLOWED, the move stays on the current volume without overwriting.
    unsafe {
        MoveFileExW(
            PCWSTR(temp.as_ptr()),
            PCWSTR(target.as_ptr()),
            MOVEFILE_WRITE_THROUGH,
        )
    }
    .map_err(error)
}

pub fn file_identity(file: &File) -> io::Result<String> {
    use windows::Win32::{
        Foundation::HANDLE,
        Storage::FileSystem::{BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle},
    };
    let mut information = BY_HANDLE_FILE_INFORMATION::default();
    unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut information) }
        .map_err(error)?;
    Ok(format!(
        "{:08x}:{:08x}{:08x}",
        information.dwVolumeSerialNumber, information.nFileIndexHigh, information.nFileIndexLow
    ))
}
