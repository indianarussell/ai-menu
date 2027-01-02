//! The icon beside the clock, in the colour of the Status screen.

use std::{f32::consts::SQRT_2, sync::Arc};

use print_core::{Engine, Light};
use tauri::{
    AppHandle, Manager,
    image::Image,
    menu::{Menu, MenuItem},
    tray::{MouseButton, TrayIconBuilder, TrayIconEvent},
};

const ID: &str = "main";
const SIZE: u32 = 32;

/// A filled circle with a slip in it. Drawn here, because three files that
/// differ only in colour would drift apart.
fn icon(light: Light) -> Image<'static> {
    let [r, g, b] = match light {
        Light::Green => [0x2f, 0x8a, 0x5a],
        Light::Amber => [0xe0, 0x95, 0x22],
        Light::Red => [0xc9, 0x2a, 0x2a],
    };
    let middle = SIZE as f32 / 2.0;
    let pixels = (0..SIZE * SIZE).flat_map(|at| {
        let (x, y) = (at % SIZE, at / SIZE);
        let far = (x as f32 + 0.5 - middle).hypot(y as f32 + 0.5 - middle);
        let ink = ((middle - far) * SQRT_2).clamp(0.0, 1.0);
        let is_slip = (11..21).contains(&x) && (8..24).contains(&y);
        let is_line = is_slip && (13..19).contains(&x) && matches!(y, 12 | 15 | 18);
        let colour = if is_slip && !is_line { [255; 3] } else { [r, g, b] };
        [colour[0], colour[1], colour[2], (ink * 255.0) as u8]
    });
    Image::new_owned(pixels.collect(), SIZE, SIZE)
}

pub fn show_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn menu(app: &AppHandle, open: &str, quit: &str) -> tauri::Result<Menu<tauri::Wry>> {
    Menu::with_items(
        app,
        &[
            &MenuItem::with_id(app, "open", open, true, None::<&str>)?,
            &MenuItem::with_id(app, "quit", quit, true, None::<&str>)?,
        ],
    )
}

pub fn put_up(app: &AppHandle, engine: &Arc<Engine>) -> tauri::Result<()> {
    TrayIconBuilder::with_id(ID)
        .icon(icon(engine.snapshot().light))
        .tooltip("Kopi Print")
        .menu(&menu(app, "Open", "Quit")?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_window(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, .. } = event {
                show_window(tray.app_handle());
            }
        })
        .build(app)?;
    let (app, engine) = (app.clone(), Arc::clone(engine));
    tauri::async_runtime::spawn(async move {
        let mut changes = engine.changes();
        let mut shown = None;
        loop {
            let light = engine.snapshot().light;
            if shown != Some(light)
                && let Some(tray) = app.tray_by_id(ID)
            {
                let _ = tray.set_icon(Some(icon(light)));
                shown = Some(light);
            }
            if changes.changed().await.is_err() {
                return;
            }
        }
    });
    Ok(())
}

/// Words come from the window, which knows the language.
pub fn set_words(app: &AppHandle, tooltip: &str, open: &str, quit: &str) -> tauri::Result<()> {
    if let Some(tray) = app.tray_by_id(ID) {
        tray.set_tooltip(Some(tooltip))?;
        tray.set_menu(Some(menu(app, open, quit)?))?;
    }
    Ok(())
}
