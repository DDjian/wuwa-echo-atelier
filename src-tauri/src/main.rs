#![windows_subsystem = "windows"]
mod capture;
mod hotkey;
mod hud;
use echo_core::desktop;
mod live;
mod panel;
use echo_core::{
    layout::{scene, Scene, Settings},
    probability, rolls, update, Index, Item, Patch, Rules, View,
};
use std::{fs, path::PathBuf, sync::Mutex};
use tauri::{Emitter, Manager, State};
use windows::Win32::UI::HiDpi::*;
struct Data {
    live: live::Live,
    rules: Rules,
    patch: Patch,
    stored: Patch,
    view: Option<View>,
    generation: u64,
    settings: Settings,
    dir: PathBuf,
}
type StateData = Mutex<Data>;
mod logging;
use logging::log;
#[tauri::command]
fn catalog(channel: State<hotkey::Channel>, state: State<StateData>) -> serde_json::Value {
    let d = state.lock().unwrap();
    let tiers = probability::TYPES
        .map(|k| (k, rolls(k)))
        .into_iter()
        .collect::<std::collections::BTreeMap<_, _>>();
    serde_json::json!({"roles":d.rules.roles,"sets":d.rules.sets,"revision":d.rules.revision,"builtin":Rules::baseline().revision,"patch":d.patch,"legacy":desktop::legacy(&d.stored),"hotkey":channel.status.lock().unwrap().clone(),"warning":channel.warning,"tiers":tiers,"defaults":Patch::default()})
}
#[tauri::command]
fn preview_patch(state: State<StateData>, patch: Patch) -> Result<(Patch, Index), String> {
    let d = state.lock().unwrap();
    let index = d.rules.merge(&patch)?;
    Ok((patch, index))
}
#[tauri::command]
fn render(
    state: State<StateData>,
    mut item: Item,
    panel: State<panel::Shared>,
    mut patch: Patch,
    enhance: bool,
    visible: bool,
    save: bool,
    auto: bool,
    locked_role_id: Option<u16>,
    synced: Vec<u16>,
) -> Result<(View, Option<Scene>, Index, Vec<(u16, String, String)>), String> {
    let mut d = state.lock().unwrap();
    if locked_role_id.is_some_and(|id| !d.rules.roles.contains_key(&id))
        || patch.branches.iter().any(|(id, key)| {
            !d.rules
                .roles
                .get(id)
                .is_some_and(|r| r.branches.iter().any(|b| b.id == *key))
        })
    {
        return Err("角色或分支不存在".into());
    }
    patch = desktop::effective(&patch);
    let idx = d.rules.merge(&patch)?;
    if save {
        patch.based_on = d.rules.revision;
        let file = d.dir.join("user_patch.json");
        if file.exists() {
            fs::copy(&file, d.dir.join("previous.json")).map_err(|e| e.to_string())?;
        }
        let stored = desktop::preferences(d.stored.clone(), &patch);
        update::save(&file, &stored)?;
        d.stored = stored;
    }
    patch.synced = synced
        .into_iter()
        .filter(|id| d.rules.roles.contains_key(id))
        .collect();
    let cache = panel.try_lock().ok();
    if let Some(details) = cache.as_ref().and_then(|p| p.details()) {
        for id in &patch.synced {
            if let Some(key) = details[id.to_string()]["snapshotBranch"].as_str() {
                patch.synced_branches.insert(*id, key.to_owned());
            }
        }
    }
    d.patch = patch.clone();
    let detail = cache
        .as_ref()
        .and_then(|p| p.details())
        .map_or(&serde_json::Value::Null, |v| &v[item.role.to_string()]);
    d.rules.contextualize(&mut item, &patch, detail);
    let mut v = d.rules.evaluate(&item, &patch);
    if let Some(spec) = d.rules.roles.get(&item.role) {
        let label = spec.branch_label(item.role, &patch, detail);
        if !label.is_empty() {
            if let View::Finished { card } | View::Growing { card, .. } = &mut v {
                card.role = format!("{} · {label}", card.role);
            }
        }
    }
    let hits = d.rules.recommend(&patch, &idx, &item);
    let s = Settings {
        sample: 0,
        zoom: patch.zoom.unwrap_or(100),
        offsets: patch.offsets,
        enhance,
        visible: visible && !matches!(v, View::Uncertain { .. }),
    };
    let art = scene(&v, &s, 2000, 1125);
    d.settings = s;
    d.live.enabled = auto && visible;
    d.live.locked = locked_role_id;
    d.live.status.clear();
    d.live.started = None;
    d.live.candidate = None;
    d.live.overview = None;
    d.live.swap = None;
    if auto {
        d.view = None;
        d.settings.visible = false;
    } else {
        d.view = Some(v.clone());
    }
    d.generation += 1;
    static READY: std::sync::Once = std::sync::Once::new();
    READY.call_once(|| log("React render connected"));
    Ok((v, art, idx, hits))
}
#[tauri::command]
fn rollback(state: State<StateData>, previous: bool) -> Result<String, String> {
    let mut d = state.lock().unwrap();
    d.rules = update::rollback(&d.dir, &d.stored, previous)?;
    Ok(format!("已回滚至 r{}", d.rules.revision))
}
#[tauri::command]
fn dismiss(window: tauri::WebviewWindow) {
    let _ = window.minimize();
}
#[tauri::command]
async fn refresh(state: State<'_, StateData>, sources: update::Sources) -> Result<String, String> {
    let (dir, current) = {
        let d = state.lock().unwrap();
        (d.dir.clone(), d.rules.revision)
    };
    let fresh = tauri::async_runtime::spawn_blocking(move || update::pull(&dir, &sources, current))
        .await
        .map_err(|e| e.to_string())??;
    let mut d = state.lock().unwrap();
    if d.rules.revision != current {
        return Err("数据版本已变更，请重新检查".into());
    }
    if let Some(r) = fresh {
        d.rules = update::activate(&d.dir, r, &d.stored)?;
        Ok(format!("Ed25519 验签通过，已更新至 r{}", d.rules.revision))
    } else {
        Ok("Ed25519 验签通过，已是最新版本".into())
    }
}
#[tauri::command]
fn live_status(state: State<StateData>) -> (String, Option<u16>) {
    let d = state.lock().unwrap();
    (d.live.status.clone(), d.live.scoring_role)
}
// Windows 11 can round and outline a frameless window. Older builds ignore these hints.
fn style_frame(win: &tauri::WebviewWindow) {
    use windows::Win32::{Foundation::HWND, Graphics::Dwm::*};
    let Ok(handle) = win.hwnd() else { return };
    for (attr, value) in [
        (DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND.0 as u32),
        (DWMWA_BORDER_COLOR, 0x00453425), // COLORREF for #253445
    ] {
        unsafe {
            let _ = DwmSetWindowAttribute(
                HWND(handle.0),
                attr,
                std::ptr::from_ref(&value).cast(),
                std::mem::size_of_val(&value) as u32,
            );
        }
    }
}
fn main() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let forecast = std::env::args().any(|a| a == "--forecast-smoke");
    if forecast || std::env::args().any(|a| a == "--smoke") {
        if let Err(e) = unsafe { hud::smoke(forecast) } {
            log(&e.to_string());
            std::process::exit(1)
        }
        return;
    }
    // Windows closes the exclusive handle on exit, including a crash.
    use std::os::windows::fs::OpenOptionsExt;
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    if std::env::args().any(|a| a == "--check-updates") {
        let dir = exe.parent().unwrap();
        let (_, patch) = update::load(dir);
        if !update::check_sources(dir, &patch.updates, |s| log(s)) {
            std::process::exit(1);
        }
        return;
    }
    let Ok(_instance) = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .share_mode(0)
        .open(exe.with_file_name("preview.lock"))
    else {
        log("Echo Atelier already running or directory unavailable");
        return;
    };
    tauri::Builder::default()
        .setup(|app| {
            if let Some(win) = app.get_webview_window("main") {
                style_frame(&win);
                if unsafe {
                    hud::game(windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow())
                } {
                    let _ = win.minimize();
                }
            }
            let dir = std::env::current_exe()?.parent().unwrap().to_owned();
            let (rules, stored) = update::load(&dir);
            let patch = desktop::effective(&stored);
            let (channel, controller) = hotkey::init(dir.join("desktop_settings.json"));
            app.manage(channel);
            log(&format!(
                "Loaded {} roles / {} sets / {} profiles r{}",
                rules.roles.len(),
                rules.sets.len(),
                rules.profiles.len(),
                rules.revision
            ));
            let connection = panel::Panel::load(app.path().app_local_data_dir()?);
            app.manage(connection.clone());
            let app_handle = app.handle().clone();
            std::thread::spawn(move || {
                if panel::Panel::hydrate(connection) {
                    let _ = app_handle.emit("panel-hydrated", ());
                }
            });
            app.manage(Mutex::new(Data {
                live: Default::default(),
                rules,
                patch,
                stored,
                view: None,
                generation: 0,
                dir,
                settings: Settings {
                    sample: 0,
                    enhance: false,
                    zoom: 100,
                    offsets: [[0, 0]; 2],
                    visible: false, // Wait for persisted settings before the first paint.
                },
            }));
            let handle = app.handle().clone();
            std::thread::spawn(move || unsafe {
                if let Err(e) = hud::run(handle, controller) {
                    log(&e.to_string())
                }
            });
            let handle = app.handle().clone();
            std::thread::spawn(move || unsafe { live::run(handle) });
            log("Echo Atelier started");
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            hotkey::set_picker_hotkey,
            panel::panel,
            panel::compare,
            panel::trial,
            live_status,
            catalog,
            preview_patch,
            render,
            refresh,
            rollback,
            dismiss
        ])
        .run(tauri::generate_context!())
        .expect("Echo Atelier");
}
