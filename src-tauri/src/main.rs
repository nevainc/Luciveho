#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod engine;

use engine::{Engine, PreviewSize, SourceConfig};
use luciveho_protocol::{
    Filter, Folder, JobStatus, PlanInfo, Select, SelectionSummary, Status, Tile, View,
};
use luciveho_store::Store;
#[cfg(feature = "test-source")]
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Manager, State, ipc::Response};
use tauri_plugin_dialog::DialogExt;

type StateRef<'a> = State<'a, Arc<Engine>>;
type Result<T> = std::result::Result<T, String>;

fn fault(error: impl std::fmt::Display) -> String {
    error.to_string()
}

async fn background<T: Send + 'static>(
    work: impl FnOnce() -> luciveho_store::Result<T> + Send + 'static,
) -> Result<T> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(fault)?
        .map_err(fault)
}

#[tauri::command]
async fn status(state: StateRef<'_>) -> Result<Status> {
    let engine = state.inner().clone();
    background(move || engine.status()).await
}

#[tauri::command]
fn reconnect(state: StateRef<'_>, choice: Option<usize>) {
    state.inner().connect(choice);
}

#[tauri::command]
fn devices(state: StateRef<'_>) -> Vec<String> {
    state.devices()
}

#[tauri::command]
async fn query(state: StateRef<'_>, filter: Filter) -> Result<View> {
    let engine = state.inner().clone();
    background(move || Ok(engine.query(filter))).await
}

#[tauri::command]
fn page(
    state: StateRef<'_>,
    view: u32,
    revision: u32,
    start: u32,
    count: u32,
) -> Result<Vec<Tile>> {
    state.page(view, revision, start, count).map_err(fault)
}

#[tauri::command]
fn position(state: StateRef<'_>, id: String) -> Option<u32> {
    state.position(&id)
}

#[tauri::command]
async fn select(
    state: StateRef<'_>,
    action: Select,
    view: u32,
    revision: u32,
) -> Result<SelectionSummary> {
    let engine = state.inner().clone();
    background(move || engine.select(action, view, revision)).await
}

#[tauri::command]
fn set_viewport(state: StateRef<'_>, ids: Vec<String>, session_id: String, version: u32) {
    if let Ok(session) = session_id.parse() {
        state.viewport(ids, session, version);
    }
}

#[tauri::command]
async fn preview(
    state: StateRef<'_>,
    id: String,
    large: bool,
    sharp: Option<bool>,
) -> Result<Response> {
    let engine = state.inner().clone();
    let size = match (large, sharp) {
        (true, _) => PreviewSize::Viewer,
        (false, Some(true)) => PreviewSize::SharpTile,
        _ => PreviewSize::Thumbnail,
    };
    background(move || engine.preview(id, size).map(Response::new)).await
}

#[tauri::command]
async fn pick_destination(app: AppHandle, state: StateRef<'_>) -> Result<Option<Folder>> {
    let engine = state.inner().clone();
    background(move || {
        app.dialog()
            .file()
            .set_title("Папка для копирования")
            .blocking_pick_folder()
            .map(|path| engine.destination(path.into_path()?))
            .transpose()
    })
    .await
}

#[tauri::command]
fn forget_destination(state: StateRef<'_>) -> Result<()> {
    state.forget_destination().map_err(fault)
}

#[tauri::command]
async fn plan(
    state: StateRef<'_>,
    token: String,
    revision: u32,
    by_month: bool,
    allow_partial: bool,
) -> Result<PlanInfo> {
    let engine = state.inner().clone();
    background(move || engine.plan(token, revision, by_month, allow_partial)).await
}

#[tauri::command]
async fn start(state: StateRef<'_>, id: String) -> Result<()> {
    let engine = state.inner().clone();
    background(move || engine.start(id)).await
}

#[tauri::command]
async fn resume(state: StateRef<'_>, id: String) -> Result<()> {
    let engine = state.inner().clone();
    background(move || engine.resume(id)).await
}

#[tauri::command]
async fn discard(state: StateRef<'_>, id: String) -> Result<()> {
    let engine = state.inner().clone();
    background(move || engine.discard(&id)).await
}

#[tauri::command]
fn stop_job(state: StateRef<'_>, cancel: bool) -> Result<()> {
    state.stop_job(cancel).map_err(fault)
}

#[tauri::command]
async fn history(state: StateRef<'_>) -> Result<Vec<JobStatus>> {
    let engine = state.inner().clone();
    background(move || engine.store.lock().unwrap().history()).await
}

#[tauri::command]
fn clear_history(state: StateRef<'_>) -> Result<()> {
    state.store.lock().unwrap().clear_history().map_err(fault)
}

#[tauri::command]
async fn open_result(state: StateRef<'_>, id: String) -> Result<()> {
    let engine = state.inner().clone();
    background(move || {
        let job = engine.store.lock().unwrap().job(&id)?;
        let path = std::path::Path::new(&job.folder);
        if luciveho_core::disk::volume(path)?.id != job.volume {
            return Err("Подключите исходный том".into());
        }
        #[cfg(target_os = "macos")]
        std::process::Command::new("/usr/bin/open")
            .arg(path)
            .spawn()?;
        #[cfg(windows)]
        std::process::Command::new("explorer.exe")
            .arg(path)
            .spawn()?;
        Ok(())
    })
    .await
}

#[tauri::command]
async fn apple_devices_available(state: StateRef<'_>) -> Result<bool> {
    let engine = state.inner().clone();
    background(move || {
        #[cfg(windows)]
        {
            if !matches!(engine.status()?.state.as_str(), "waiting" | "access") {
                return Ok(false);
            }
            return Ok(!luciveho_platform_windows::apple_devices_installed().unwrap_or(false));
        }
        #[cfg(not(windows))]
        {
            let _ = engine;
            Ok(false)
        }
    })
    .await
}

#[tauri::command]
async fn install_apple_devices(state: StateRef<'_>) -> Result<()> {
    let engine = state.inner().clone();
    background(move || {
        #[cfg(windows)]
        {
            if !matches!(engine.status()?.state.as_str(), "waiting" | "access") {
                return Err("Устройство уже доступно или проверка ещё идёт".into());
            }
            luciveho_platform_windows::install_apple_devices()?;
            engine.connect(None);
            Ok(())
        }
        #[cfg(not(windows))]
        {
            let _ = engine;
            Err("Apple Devices доступно на Windows".into())
        }
    })
    .await
}

fn config() -> luciveho_store::Result<SourceConfig> {
    let current = std::env::current_exe()?;
    let name = if cfg!(windows) {
        "luciveho-device.exe"
    } else {
        "luciveho-device"
    };
    let executable = current
        .parent()
        .ok_or("Путь к помощнику недоступен")?
        .join(name);
    let config = SourceConfig {
        executable,
        env: vec![],
        fixture: false,
        checkpoint: None,
    };
    #[cfg(feature = "test-source")]
    let mut config = config;
    #[cfg(feature = "test-source")]
    if let Some(root) = std::env::var_os("LUCIVEHO_FIXTURES") {
        config.fixture = true;
        config.env.push((
            "LUCIVEHO_FIXTURES".into(),
            PathBuf::from(root).canonicalize()?.to_string_lossy().into(),
        ));
        for key in ["LUCIVEHO_MASS", "LUCIVEHO_FAULT"] {
            if let Ok(value) = std::env::var(key) {
                config.env.push((key.into(), value));
            }
        }
        config.checkpoint = std::env::var("LUCIVEHO_CHECKPOINT").ok();
    }
    Ok(config)
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let config = config().map_err(|error| std::io::Error::other(error.to_string()))?;
            let profile = app.path().app_local_data_dir()?;
            #[cfg(feature = "test-source")]
            let profile = std::env::var_os("LUCIVEHO_TEST_PROFILE").map_or_else(
                || profile.join(if config.fixture { "fake" } else { "real-dev" }),
                PathBuf::from,
            );
            std::fs::create_dir_all(&profile)?;
            let store = Store::open(&profile.join("luciveho.sqlite"))
                .map_err(|error| std::io::Error::other(error.to_string()))?;
            let engine = Engine::new(app.handle().clone(), config, store)
                .map_err(|error| std::io::Error::other(error.to_string()))?;
            app.manage(engine.clone());
            engine.connect(None);
            engine.watch();
            if let Some(window) = app.get_webview_window("main") {
                show_main_window(&window)?;
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            status,
            reconnect,
            devices,
            query,
            page,
            position,
            select,
            set_viewport,
            preview,
            pick_destination,
            forget_destination,
            plan,
            start,
            resume,
            stop_job,
            discard,
            history,
            clear_history,
            open_result,
            apple_devices_available,
            install_apple_devices
        ])
        .run(tauri::generate_context!())
        .expect("Luciveho window");
}

fn show_main_window(window: &tauri::WebviewWindow) -> tauri::Result<()> {
    if let Some(monitor) = window.current_monitor()?.or(window.primary_monitor()?) {
        let area = monitor.work_area();
        let inner = window.inner_size()?;
        let width = inner.width.min(area.size.width * 9 / 10);
        let height = inner.height.min(area.size.height * 9 / 10);
        if width != inner.width || height != inner.height {
            window.set_size(tauri::PhysicalSize::new(width, height))?;
        }
        let outer = window.outer_size()?;
        let x = area.position.x + area.size.width.saturating_sub(outer.width) as i32 / 2;
        let y = area.position.y + area.size.height.saturating_sub(outer.height) as i32 / 2;
        window.set_position(tauri::PhysicalPosition::new(x, y))?;
    }
    window.show()
}
