use super::*;
use echo_core::sync::{Client, Pending};
use serde_json::{json, Value};
use std::sync::Arc;
use windows::Win32::{
    Foundation::{LocalFree, HLOCAL},
    Security::Cryptography::*,
};

// Encrypt both the origin-bound grant and its snapshot for this Windows user.
fn protect(data: &[u8], seal: bool) -> Result<Vec<u8>, String> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: data.len() as u32,
        pbData: data.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        if seal {
            CryptProtectData(
                &input,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &input,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        }
        .map_err(|_| "Windows 本机保护失败")?;
        let bytes = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        let _ = LocalFree(HLOCAL(output.pbData.cast()));
        Ok(bytes)
    }
}
#[derive(Default, serde::Deserialize, serde::Serialize)]
struct Saved {
    root: String,
    token: String,
    cache: Value,
}
pub struct Panel {
    file: PathBuf,
    saved: Saved,
    pending: Option<(String, Pending)>,
}
pub type Shared = Arc<Mutex<Panel>>;
impl Panel {
    pub fn load(dir: PathBuf) -> Shared {
        let file = dir.join("panel.dpapi");
        let saved = fs::read(&file)
            .ok()
            .and_then(|b| protect(&b, false).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Arc::new(Mutex::new(Self {
            file,
            saved,
            pending: None,
        }))
    }
    // Upgrade pre-panelScore caches in memory without holding the capture lock over HTTP.
    pub fn hydrate(shared: Shared) -> bool {
        let (root, token, stamp) = {
            let p = shared.lock().unwrap();
            if !p
                .details()
                .and_then(Value::as_object)
                .is_some_and(|d| d.values().any(|v| v.get("variants").is_none()))
            {
                return false;
            }
            (
                p.saved.root.clone(),
                p.saved.token.clone(),
                p.saved.cache["snapshotMtime"].clone(),
            )
        };
        let Ok(client) = Client::new(&root) else {
            return false;
        };
        let Ok(cache) = client.fetch(&token) else {
            return false;
        };
        let mut p = shared.lock().unwrap();
        if p.saved.root == root && p.saved.token == token && p.saved.cache["snapshotMtime"] == stamp
        {
            p.saved.cache = cache;
            return true;
        }
        false
    }
    pub fn details(&self) -> Option<&Value> {
        let data = &self.saved.cache["details"];
        (!self.saved.token.is_empty() && data.is_object()).then_some(data)
    }
    pub fn swap_request(
        &self,
        item: &Item,
        name: &str,
        level: u8,
        patch: &Patch,
    ) -> Option<(String, String, u16, Value)> {
        let stamp = self.details()?[item.role.to_string()]["snapshotMtime"].as_u64()?;
        let detail = &self.details()?[item.role.to_string()];
        let mut body = json!({"name":name,"cost":item.cost,"level":level,"set":item.set,"rows":item.rows,"snapshotMtime":stamp});
        if let Some(branch) = patch.branches.get(&item.role) {
            if !detail["variants"].is_object() {
                return None;
            }
            body["branch"] = json!(branch);
        }
        Some((
            self.saved.root.clone(),
            self.saved.token.clone(),
            item.role,
            body,
        ))
    }
    fn save(&self) -> Result<(), String> {
        let temp = self.file.with_extension("tmp");
        let bytes = protect(
            &serde_json::to_vec(&self.saved).map_err(|_| "保存失败")?,
            true,
        )?;
        fs::create_dir_all(self.file.parent().unwrap())
            .and_then(|_| fs::write(&temp, bytes))
            .and_then(|_| fs::rename(temp, &self.file))
            .map_err(|_| "无法保存本机授权".into())
    }
    fn run(&mut self, action: &str, root: String) -> Result<Value, String> {
        match action {
            "start" if self.saved.token.is_empty() => {
                self.pending = Some((root.clone(), Client::new(&root)?.start()?));
            }
            "poll" => {
                let (root, p) = self.pending.as_ref().ok_or("配对已结束")?;
                if let Some(token) = Client::new(root)?.poll(p)? {
                    self.saved = Saved {
                        token,
                        root: root.clone(),
                        cache: Value::Null,
                    };
                    self.pending = None;
                    self.save()?;
                }
            }
            "refresh" if !self.saved.token.is_empty() => {
                self.saved.cache = Client::new(&self.saved.root)?.fetch(&self.saved.token)?;
                self.save()?;
            }
            "clear" => {
                for f in [self.file.clone(), self.file.with_extension("tmp")] {
                    if let Err(e) = fs::remove_file(f) {
                        if e.kind() != std::io::ErrorKind::NotFound {
                            return Err("清除失败".into());
                        }
                    }
                }
                self.pending = None;
                self.saved = Saved::default();
            }
            "status" => {}
            _ => return Err("请先配对".into()),
        }
        let s = &self.saved;
        let mut roles = s.cache["roles"].clone();
        for r in roles.as_array_mut().into_iter().flatten() {
            let v = &s.cache["details"][r["roleId"].to_string()];
            r["previews"] = json!({});
            for detail in std::iter::once(v).chain(
                v["variants"]
                    .as_object()
                    .into_iter()
                    .flat_map(|a| a.values()),
            ) {
                if let Some(k) = detail["effectiveBranch"].as_str() {
                    r["previews"][k] = json!({
                        "score": detail["panelScore"]["score"],
                        "goal": detail["panelScore"]["energyRecommended"],
                        "echoes": detail["echoScores"],
                    });
                }
            }
            r["snapshotBranch"] = v["snapshotBranch"].clone();
            r["energyRecommended"] = v["panelScore"]["energyRecommended"].clone();
            r["effectiveBranch"] = v["effectiveBranch"].clone();
        }
        Ok(
            json!({"root":s.root,"paired":!s.token.is_empty(),"code":self.pending.as_ref().map(|(_,p)|&p.code),"roles":roles,"mtime":s.cache["snapshotMtime"],"fallback":s.cache["fallback"]}),
        )
    }
}
#[tauri::command]
pub async fn panel(
    state: State<'_, Shared>,
    action: String,
    root: String,
) -> Result<Value, String> {
    let handle = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || handle.lock().unwrap().run(&action, root))
        .await
        .map_err(|_| "同步中断")?
}
#[tauri::command]
pub fn compare(
    state: State<StateData>,
    panel: State<Shared>,
    manual: Option<Item>,
    name: String,
) -> Result<Value, String> {
    let p = panel.try_lock().map_err(|_| "同步中")?;
    let d = state.lock().unwrap();
    let (mut x, n) = manual
        .map(|x| (x, name))
        .or_else(|| d.live.candidate.clone())
        .ok_or("等待识别")?;
    let detail = &p.saved.cache["details"][x.role.to_string()];
    if detail.is_null() {
        return Err("当前角色暂无同步快照".into());
    }
    let spec = d.rules.roles.get(&x.role).ok_or("角色不存在")?;
    let detail = spec.preview(x.role, &d.patch, detail);
    let detail = detail.as_ref();
    d.rules.contextualize(&mut x, &d.patch, detail);
    Ok(
        json!({"name":n,"role":format!("{} {}",spec.name,spec.branch_label(x.role,&d.patch,detail)),"options":d.rules.compare(detail,&x,&n,&d.patch)?}),
    )
}
#[tauri::command]
pub async fn trial(
    state: State<'_, StateData>,
    panel: State<'_, Shared>,
    manual: Item,
    name: String,
) -> Result<String, String> {
    let (root, token, id, body) = {
        let p = panel.try_lock().map_err(|_| "同步中")?;
        let d = state.lock().unwrap();
        p.swap_request(&manual, &name, 25, &d.patch)
            .ok_or("无快照")?
    };
    tauri::async_runtime::spawn_blocking(move || {
        let result = Client::new(&root)?.simulate(&token, id, body)?;
        let old = result["oldPanelScore"].as_f64().ok_or("无综合分")?;
        let new = result["newPanelScore"].as_f64().ok_or("无综合分")?;
        Ok(format!(
            "槽 {} · 综合 {old:.2} → {new:.2}  {:+.2}",
            result["replacedSlot"],
            new - old
        ))
    })
    .await
    .map_err(|_| "试算中断")?
}
