use std::{io, os::windows::process::CommandExt, path::PathBuf, process::Command};
use windows::{
    Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    core::w,
};

fn powershell() -> io::Result<PathBuf> {
    let path = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::other("Windows PowerShell недоступен"))?;
    Ok(path.join("System32/WindowsPowerShell/v1.0/powershell.exe"))
}

pub fn apple_devices_installed() -> io::Result<bool> {
    let output = Command::new(powershell()?)
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "if (Get-AppxPackage -Name AppleInc.AppleDevices) { 'installed' }",
        ])
        .creation_flags(0x0800_0000)
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other("Список приложений Store недоступен"));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim() == "installed")
}

pub fn open_apple_devices_store() -> io::Result<()> {
    for url in [
        w!("ms-windows-store://pdp/?ProductId=9NP83LWLPZ9K&mode=mini"),
        w!("https://apps.microsoft.com/detail/9NP83LWLPZ9K"),
    ] {
        let launched = unsafe { ShellExecuteW(None, w!("open"), url, None, None, SW_SHOWNORMAL) };
        if launched.0 as isize > 32 {
            return Ok(());
        }
    }
    Err(io::Error::other(
        "Microsoft Store недоступен. Повторите подключение или запустите диагностику.",
    ))
}

pub fn install_apple_devices() -> io::Result<()> {
    if apple_devices_installed().unwrap_or(false) {
        return Ok(());
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let winget = PathBuf::from(local).join("Microsoft/WindowsApps/winget.exe");
        let result = Command::new(winget)
            .args(["install", "--id", "9NP83LWLPZ9K", "--source", "msstore"])
            .creation_flags(0x0000_0010)
            .status();
        if result.is_ok_and(|status| status.success()) {
            return Ok(());
        }
    }
    open_apple_devices_store()
}
