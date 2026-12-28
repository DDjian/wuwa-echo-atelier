use echo_core::{
    desktop::{Binding, PickerHotkey, Registry, Status},
    update,
};
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::{
        mpsc::{sync_channel, Receiver, SyncSender},
        Mutex,
    },
    time::{Duration, Instant},
};
use tauri::{Emitter, Manager};
use tokio::sync::oneshot;
use windows::Win32::UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::GetForegroundWindow};
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct File {
    version: u8,
    picker_hotkey: Binding,
}
#[derive(Serialize)]
pub struct Failure {
    code: &'static str,
    message: &'static str,
    current: Status,
}
fn failure(code: &'static str, current: Status) -> Failure {
    let message = match code {
        "occupied" => "快捷键已被占用",
        "inactive" => "请在声骸工坊前台重试",
        "io" => "无法保存桌面偏好",
        "busy" => "状态已变化，请重试",
        "unavailable" => "快捷键服务不可用",
        "invalid" => "无效组合键",
        _ => "系统或编辑保留键",
    };
    Failure {
        code,
        message,
        current,
    }
}
type Reply = oneshot::Sender<Result<Status, Failure>>;
struct Request {
    binding: Binding,
    revision: u64,
    reply: Reply,
}
pub struct Channel {
    pub status: Mutex<Status>,
    pub warning: bool,
    tx: SyncSender<Request>,
}
pub struct Controller {
    pub picker: PickerHotkey,
    path: PathBuf,
    rx: Receiver<Request>,
    retry: Instant,
}
pub fn init(path: PathBuf) -> (Channel, Controller) {
    let (binding, warning) = match std::fs::read(&path) {
        Ok(bytes) => match serde_json::from_slice::<File>(&bytes) {
            Ok(f) if f.version == 1 && f.picker_hotkey.keys().is_ok() => (f.picker_hotkey, false),
            _ => (Binding::default(), true),
        },
        Err(e) => (Binding::default(), e.kind() != std::io::ErrorKind::NotFound),
    };
    let picker = PickerHotkey::new(binding);
    let (tx, rx) = sync_channel(1);
    (
        Channel {
            status: Mutex::new(picker.status.clone()),
            warning,
            tx,
        },
        Controller {
            picker,
            path,
            rx,
            retry: Instant::now(),
        },
    )
}
#[tauri::command]
pub async fn set_picker_hotkey(
    channel: tauri::State<'_, Channel>,
    binding: Binding,
    expected_revision: u64,
) -> Result<Status, Failure> {
    let (reply, rx) = oneshot::channel();
    let err = |code| failure(code, channel.status.lock().unwrap().clone());
    channel
        .tx
        .try_send(Request {
            binding,
            revision: expected_revision,
            reply,
        })
        .map_err(|e| {
            err(match e {
                std::sync::mpsc::TrySendError::Full(_) => "busy",
                _ => "unavailable",
            })
        })?;
    rx.await.map_err(|_| err("unavailable"))?
}
struct Windows<'a> {
    path: &'a std::path::Path,
    main: &'a tauri::WebviewWindow,
    reply: Option<&'a Reply>,
}
impl Registry for Windows<'_> {
    fn register(&mut self, id: i32, b: &Binding) -> Result<(), &'static str> {
        let (mods, vk) = b.keys()?;
        unsafe { RegisterHotKey(None, id, HOT_KEY_MODIFIERS(mods) | MOD_NOREPEAT, vk) }.map_err(
            |e| {
                if e.code().0 as u32 == 0x80070581 {
                    "occupied"
                } else {
                    "unavailable"
                }
            },
        )
    }
    fn release(&mut self, id: i32) -> bool {
        unsafe { UnregisterHotKey(None, id) }.is_ok()
    }
    fn commit(&mut self, key: &Binding) -> Result<(), &'static str> {
        if self.reply.is_none_or(|r| r.is_closed())
            || !self
                .main
                .hwnd()
                .is_ok_and(|h| h.0 == unsafe { GetForegroundWindow() }.0)
        {
            return Err("inactive");
        }
        update::save(
            self.path,
            &File {
                version: 1,
                picker_hotkey: key.clone(),
            },
        )
        .map_err(|_| "io")
    }
}
impl Controller {
    pub fn tick(
        &mut self,
        app: &tauri::AppHandle,
        main: &tauri::WebviewWindow,
        own: bool,
        game: bool,
    ) {
        let old = self.picker.status.revision;
        let now = Instant::now();
        let retry = now >= self.retry;
        let request = self.rx.try_recv().ok();
        let mut sys = Windows {
            path: &self.path,
            main,
            reply: request.as_ref().map(|r| &r.reply),
        };
        self.picker.foreground(&mut sys, own || game, retry);
        if retry || old != self.picker.status.revision {
            self.retry = now + Duration::from_secs(3)
        }
        if let Some(r) = &request {
            let result = if !own || r.reply.is_closed() {
                Err("inactive")
            } else {
                self.picker.change(&mut sys, r.binding.clone(), r.revision)
            };
            let status = self.picker.status.clone();
            let _ = request.unwrap().reply.send(
                result
                    .map(|_| status.clone())
                    .map_err(|code| failure(code, status)),
            );
        }
        if old != self.picker.status.revision {
            let status = &self.picker.status;
            *app.state::<Channel>().status.lock().unwrap() = status.clone();
            let _ = app.emit("hotkey_status", status);
        }
    }
}
