//! The window and the tray icon around `print-core`. Only translation between
//! the two happens here; everything about printing is in the core, where tests
//! can reach it.

// No console window behind the program.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod tray;
mod vault;

use std::sync::Arc;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use print_core::{Approval, Engine, Fault, JobRow, Manager, PrinterSettings, Snapshot};
use tauri::{AppHandle, Emitter, Manager as _, State, WindowEvent};
use uuid::Uuid;

type Core<'a> = State<'a, Arc<Engine>>;

#[tauri::command]
fn snapshot(core: Core<'_>) -> Snapshot {
    core.snapshot()
}

#[tauri::command]
fn jobs(core: Core<'_>) -> Vec<JobRow> {
    core.jobs()
}

fn picture(png: Vec<u8>) -> String {
    format!("data:image/png;base64,{}", STANDARD.encode(png))
}

/// A picture for the page, or nothing for a slip that is too old.
#[tauri::command(async)]
fn preview(core: Core<'_>, id: Uuid) -> Option<String> {
    core.preview(id).map(picture)
}

#[tauri::command]
async fn connect(core: Core<'_>, address: String, code: String, name: String) -> Result<(), Fault> {
    core.connect(&address, &code, &name).await
}

#[tauri::command]
async fn managers(core: Core<'_>) -> Result<Vec<Manager>, Fault> {
    core.managers().await
}

#[tauri::command]
async fn add_printer(
    core: Core<'_>,
    printer: PrinterSettings,
    approval: Approval,
) -> Result<(), Fault> {
    core.add_printer(printer, approval).await
}

#[tauri::command]
async fn edit_printer(core: Core<'_>, printer: PrinterSettings) -> Result<(), Fault> {
    core.edit_printer(printer).await
}

#[tauri::command]
async fn remove_printer(core: Core<'_>, id: Uuid, approval: Approval) -> Result<(), Fault> {
    core.remove_printer(id, approval).await
}

#[tauri::command]
async fn disconnect(core: Core<'_>, approval: Approval) -> Result<(), Fault> {
    core.disconnect(approval).await
}

#[tauri::command]
async fn test_print(core: Core<'_>, id: Uuid) -> Result<String, Fault> {
    core.test_print(id).await.map(picture)
}

#[tauri::command]
async fn find_printers() -> Vec<String> {
    print_core::find_on_network().await
}

#[tauri::command]
async fn print_again(core: Core<'_>, id: Uuid) -> Result<(), Fault> {
    core.print_again(id).await
}

#[tauri::command]
fn set_tray_words(app: AppHandle, tooltip: String, open: String, quit: String) {
    if let Err(error) = tray::set_words(&app, &tooltip, &open, &quit) {
        tracing::warn!(%error, "the tray icon keeps its old words");
    }
}

fn start(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let folder = app.path().app_local_data_dir()?;
    std::fs::create_dir_all(&folder)?;
    let engine = Engine::open(&folder, vault::open(&folder))?;
    app.manage(Arc::clone(&engine));
    tray::put_up(app.handle(), &engine)?;
    tauri::async_runtime::spawn(Arc::clone(&engine).run());

    // The page asks for the details itself.
    let (handle, mut changes) = (app.handle().clone(), engine.changes());
    tauri::async_runtime::spawn(async move {
        while changes.changed().await.is_ok() {
            let _ = handle.emit("changed", ());
        }
    });
    let (handle, mut alerts) = (app.handle().clone(), engine.alerts());
    tauri::async_runtime::spawn(async move {
        while let Some(alert) = alerts.next().await {
            let _ = handle.emit("alert", alert);
        }
    });

    #[cfg(not(debug_assertions))]
    {
        use tauri_plugin_autostart::ManagerExt;
        if let Err(error) = app.autolaunch().enable() {
            tracing::warn!(%error, "it won't start with the computer");
        }
        // Started with the computer: it works from the tray, and nobody has to
        // close a window every morning.
        let is_connected = engine.snapshot().is_connected;
        if is_connected
            && std::env::args().any(|arg| arg == "--hidden")
            && let Some(window) = app.get_webview_window("main")
        {
            let _ = window.hide();
        }
    }
    Ok(())
}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();
    let done = tauri::Builder::default()
        // First, so that a second start only shows the window of the first.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| tray::show_window(app)))
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--hidden"]),
        ))
        .plugin(tauri_plugin_notification::init())
        .setup(start)
        .on_window_event(|window, event| {
            // Closing the window doesn't stop the printing.
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            snapshot,
            jobs,
            preview,
            connect,
            managers,
            add_printer,
            edit_printer,
            remove_printer,
            disconnect,
            test_print,
            find_printers,
            print_again,
            set_tray_words
        ])
        .run(tauri::generate_context!());
    if let Err(error) = done {
        tracing::error!(%error, "the program stopped");
        std::process::exit(1);
    }
}
