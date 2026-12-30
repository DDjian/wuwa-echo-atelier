use super::*;
use capture::Capture;
use std::{
    thread::sleep,
    time::{Duration, Instant},
};
use vision::{Action, CardRead, Context, Engine, Gate, Signal, DETAIL, TRAIN};
use windows::Win32::{
    Foundation::HWND, System::WinRT::*, UI::WindowsAndMessaging::GetForegroundWindow,
};
#[derive(Default)]
pub struct Live {
    pub enabled: bool,
    pub swap: Option<echo_core::swap::QuickSwap>,
    pub overview: Option<echo_core::overview::Overview>,
    pub candidate: Option<(Item, String)>,
    pub scoring_role: Option<u16>,
    pub locked: Option<u16>,
    pub status: String,
    pub footer: String,
    pub window_epoch: u64,
    pub card_epoch: u64,
    pub started: Option<Instant>,
}
impl Data {
    fn clear(&mut self, msg: &str) {
        if self.live.enabled {
            self.live.status = msg.into();
            self.live.started = None;
            self.live.card_epoch += 1;
            self.generation += 1;
            self.view = None;
            self.live.overview = None;
            self.live.swap = None;
            self.live.candidate = None;
            self.settings.visible = false
        }
    }
    fn ticket(&self) -> (u64, u64, u64) {
        (
            self.live.window_epoch,
            self.live.card_epoch,
            self.generation,
        )
    }
}
unsafe fn session(
    state: &StateData,
    snapshots: &panel::Shared,
    hwnd: HWND,
    ocr: &mut Engine,
    measure: &mut usize,
    context: &mut Context,
) -> anyhow::Result<()> {
    let cap = Capture::open(hwnd)?;
    let s = cap.scale;

    let (tx, rx) =
        std::sync::mpsc::sync_channel::<(_, (String, String, u16, serde_json::Value))>(2);
    let (done, results) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut memo = std::collections::HashMap::<_, serde_json::Value>::new();
        while let Ok((ticket, (root, token, id, body))) = rx.recv() {
            let key = (root.clone(), token.clone(), id, body.to_string());
            let score = if let Some(value) = memo.get(&key) {
                value.clone()
            } else {
                let Ok(client) = echo_core::sync::Client::new(&root) else {
                    continue;
                };
                let Ok(v) = client.simulate(&token, id, body.clone()) else {
                    continue;
                };
                if v["snapshotMtime"] != body["snapshotMtime"] {
                    continue;
                }
                let value = v;
                if memo.len() >= 64 {
                    memo.clear();
                }
                memo.insert(key, value.clone());
                value
            };
            if done.send((ticket, score)).is_err() {
                break;
            }
        }
    });
    let mut gate = Gate::default();
    let mut shown: Option<CardRead> = None;
    let mut calibrating = false;
    let mut stable = Instant::now();
    let mut last_frame = stable;
    let mut accepted = false;
    let mut retry = stable;
    let mut absent = false;
    let mut panel = None;
    let mut overview_words = Vec::new();
    let mut panel_check = Instant::now();
    let mut panel_role = None;
    let mut last_panel = Instant::now();
    {
        let mut d = state.lock().unwrap();
        d.live.window_epoch += 1;
        d.clear("等待声骸详情");
        log(&format!(
            "WGC window={} client={:?}",
            d.live.window_epoch, cap.client
        ));
    }
    loop {
        sleep(Duration::from_millis(if absent { 140 } else { 40 }));
        if GetForegroundWindow() != hwnd || !hud::game(hwnd) || !state.lock().unwrap().live.enabled
        {
            return Ok(());
        }
        while let Ok((ticket, score)) = results.try_recv() {
            let mut d = state.lock().unwrap();
            if d.ticket() == ticket {
                if score["mode"] == "none" {
                    d.live.swap = None;
                } else if let Some(q) = d.live.swap.as_ref().and_then(|q| q.resolved(&score)) {
                    d.live.swap = Some(q);
                } else {
                    continue;
                }
                d.generation += 1;
            }
        }
        let check_panel = absent && Instant::now() >= panel_check;
        let Some(images) = cap.grab(hwnd)? else {
            if last_frame.elapsed() > Duration::from_millis(350) {
                anyhow::bail!("WGC stalled")
            }
            continue;
        };
        last_frame = Instant::now();
        let mut left_words = None;
        let mut detected = Signal::detect(&images, s);
        if detected.as_ref().is_some_and(|v| v.training) && absent {
            // Confirm an actual +level and echo name before leaving overview mode.
            let words = if check_panel {
                ocr.overview(&images[1], s)?
            } else {
                ocr.read(&images[1], TRAIN.scale(s))?
            };
            let d = state.lock().unwrap();
            if vision::panel_role(&words, &d.rules).is_some()
                || words.iter().any(|w| {
                    w.text.contains("属性详情")
                        || w.text.contains("战斗风格")
                        || w.text.contains("Lv90/90")
                })
                || vision::parse(&words, true, s, &d.rules).is_none()
            {
                detected = None;
            }
            left_words = Some(words);
        }
        let action = gate.observe(detected.as_ref(), last_frame);
        let Some(signal) = detected else {
            if action == Action::Hide {
                shown = None;
                accepted = false;
                state.lock().unwrap().clear("等待声骸详情");
                log("live hide");
            }
            if !absent && action != Action::Hide && shown.is_some() {
                continue;
            }
            absent = true;
            if check_panel {
                panel_check = Instant::now() + Duration::from_millis(360);
                let im = &images[1];
                // Sample the static name and value columns, not the moving character art.
                let signature = |im: &vision::RgbImage| {
                    (24..345)
                        .step_by(3)
                        .flat_map(|y| {
                            (22..172).chain(222..380).step_by(3).map(move |x| {
                                let p = im.get_pixel((x as f32 * s) as u32, (y as f32 * s) as u32);
                                p[0] > 190 && p[1] > 190 && p[2] > 160
                            })
                        })
                        .collect::<Vec<_>>()
                };
                let changed = |a: &Vec<bool>, b: &Vec<bool>| {
                    a.iter().zip(b).filter(|(x, y)| x != y).take(12).count() >= 12
                };
                let ink = signature(im);
                if panel.as_ref().is_none_or(|old| changed(old, &ink)) {
                    if ink.iter().filter(|v| **v).count() > 70 {
                        let words = match left_words {
                            Some(words) => words,
                            None => ocr.overview(im, s)?,
                        };
                        let Some(fresh) = cap.grab(hwnd)? else {
                            continue;
                        };
                        last_frame = Instant::now();
                        if changed(&ink, &signature(&fresh[1])) {
                            panel = None;
                            continue;
                        }
                        overview_words = words;
                    } else {
                        overview_words.clear();
                    }
                    panel = Some(ink);
                }
                if GetForegroundWindow() != hwnd {
                    return Ok(());
                }
                let Ok(guard) = snapshots.try_lock() else {
                    continue;
                };
                let cache = Some(guard);
                let details = cache.as_ref().and_then(|p| p.details());
                let mut d = state.lock().unwrap();
                if !d.live.enabled {
                    return Ok(());
                }
                let role = vision::panel_role(&overview_words, &d.rules);
                if role.is_some() {
                    d.live.scoring_role = role;
                    panel_role = role;
                    last_panel = Instant::now();
                }
                let next = role.and_then(|id| {
                    let detail = &details?[id.to_string()];
                    if detail["roleId"] != id {
                        return None;
                    }
                    d.rules.overview(detail, &d.patch)
                });
                if d.live.overview != next {
                    d.clear("等待声骸详情");
                    if let Some(o) = next {
                        d.live.status = format!("{} · 面板快照", o.role);
                        d.live.overview = Some(o);
                        d.settings.visible = true;
                    }
                }
            }
            continue;
        };
        if absent && action == Action::Wait {
            continue;
        }
        if absent {
            let mut d = state.lock().unwrap();
            if d.live.overview.is_some() {
                d.clear("核对词条中");
            }
        }
        absent = false;
        panel = None;
        if action == Action::Wait {
            continue;
        }
        if action == Action::Read {
            if shown
                .as_ref()
                .is_some_and(|old| old.training != signal.training)
            {
                shown = None;
                state.lock().unwrap().clear("核对词条中");
            }
            accepted = false;
            stable = Instant::now();
            retry = stable;
        }
        if accepted {
            let d = state.lock().unwrap();
            if d.view.is_none() {
                accepted = false;
                retry = Instant::now();
                stable = retry;
                continue;
            }
            // Optional bounded calibration: real WGC -> OCR -> HUD, without hiding or input.
            if *measure == 0 || d.live.started.is_some() {
                continue;
            }
            *measure -= 1;
            calibrating = true;
            stable = Instant::now();
            retry = stable;
            accepted = false;
            log(&format!("calibration sample={}", 20 - *measure));
            continue;
        }
        if Instant::now() < retry {
            continue;
        }
        let ticket = state.lock().unwrap().ticket();
        let training = signal.training;
        let roi = if training { TRAIN } else { DETAIL };
        let words = match left_words {
            Some(words) if training => words,
            _ => ocr.read(&images[training as usize], roi.scale(s))?,
        };
        // Drain the pool after inference. Never publish against a stale or missing frame.
        let Some(fresh) = cap.grab(hwnd)? else {
            continue;
        };
        last_frame = Instant::now();
        if GetForegroundWindow() != hwnd
            || !hud::game(hwnd)
            || Signal::detect(&fresh, s).is_none_or(|v| signal.changed(&v))
        {
            continue;
        }
        let cache = snapshots.try_lock().ok();
        let mut d = state.lock().unwrap();
        if d.ticket() != ticket || !d.live.enabled {
            continue;
        }
        retry = Instant::now()
            + Duration::from_millis(if stable.elapsed() < Duration::from_millis(500) {
                60
            } else {
                900
            });
        if training && vision::material_preview(&words, s) {
            // The right-hand values are hypothetical. Await a new stable signature.
            if shown.is_some() && d.view.is_some() {
                accepted = true;
            }
            continue;
        }
        let parsed = vision::parse(&words, training, s, &d.rules);
        if parsed.is_none()
            && d.view.is_some()
            && d.settings.visible
            && !d.settings.enhance
            && shown
                .as_ref()
                .is_some_and(|old| vision::obscured_detail(old, &words, training, s, &d.rules))
        {
            gate.confirm_occlusion();
            retry = Instant::now() + Duration::from_millis(240);
            continue;
        }
        if gate.discard_stale_detail(parsed.is_some()) {
            shown = None;
            d.clear("词条未读全，正在重读");
        }
        let Some(card) = parsed else {
            if shown.is_none() {
                d.live.status = "词条未读全，正在重读".into();
            }
            if stable.elapsed() < Duration::from_secs(3) {
                log(&format!(
                    "uncertain training={training} {:?}",
                    words
                        .iter()
                        .filter(|a| a.confidence > 0.65)
                        .map(|a| &a.text)
                        .collect::<Vec<_>>()
                ))
            }
            continue;
        };
        let panel_hint =
            panel_role.filter(|_| !training && last_panel.elapsed() <= Duration::from_secs(3));
        if !calibrating
            && d.view.is_some()
            && shown.as_ref().is_some_and(|old| old.unchanged(&card))
        {
            accepted = true;
            continue;
        }
        let Some((mut item, source)) =
            context.resolve_with_panel(card.clone(), &d.rules, &d.patch, d.live.locked, panel_hint)
        else {
            let hint = if training {
                format!("已识别 {} +{} · 请选择角色", card.name, card.level)
            } else {
                echo_core::layout::PENDING.into()
            };
            if d.live.status == hint && d.settings.visible && d.settings.enhance == training {
                continue;
            }
            shown = None;
            d.clear(&hint);
            d.live.footer = hint;
            d.settings.enhance = training;
            d.settings.visible = true;
            d.view = Some(View::Uncertain {
                reason: echo_core::layout::PENDING,
            });
            // Retry a transient mismatch without repeatedly hiding or repainting the hint.
            continue;
        };
        d.live.scoring_role = Some(item.role);
        let detail = cache
            .as_ref()
            .and_then(|p| p.details())
            .map_or(&serde_json::Value::Null, |v| &v[item.role.to_string()]);
        d.rules.contextualize(&mut item, &d.patch, detail);
        item.feather =
            context.equipped_owner(&card) == Some(item.role) && d.rules.feather_set(detail);
        let branch = d.rules.roles[&item.role].branch_label(item.role, &d.patch, detail);
        let view = d.rules.evaluate_at_level(&item, &d.patch, card.level);
        let (c, forecast) = match &view {
            View::Finished { card } => (card, false),
            View::Growing { card, forecast, .. } => {
                log(&format!(
                    "预报 达标概率={} 白胚倍率={} 上限={} 下条有效={} {} {}",
                    forecast.chance,
                    forecast.ratio.as_deref().unwrap_or("—"),
                    forecast.ceiling,
                    forecast.effective,
                    forecast.crit,
                    forecast.conclusion()
                ));
                (card, true)
            }
            _ => continue,
        };
        let set_name = d
            .rules
            .sets
            .get(&item.set)
            .map_or("未定套装", |set| set.name.as_str());
        let status = format!(
            "{} · {} +{} · {} · {} · COST {} · {} {}",
            if training { "强化" } else { "装配" },
            card.name,
            card.level,
            set_name,
            c.role,
            item.cost,
            c.score,
            c.grade
        );
        let mode = d.rules.roles[&item.role].branch(item.role, &d.patch, detail);
        let footer = source.footer(set_name, &c.role, mode.map(|b| b.name.as_str()));
        let inherited = source == vision::Source::Inherited;
        log(&format!("{ticket:?} footer={footer} {status} inherited={inherited} forecast={forecast} rows={:?} ocr_ready_ms={}",c.rows,stable.elapsed().as_millis()));
        if shown.is_some() && !calibrating {
            d.live.card_epoch += 1;
        }
        d.live.swap = cache
            .as_ref()
            .and_then(|p| p.details())
            .and_then(|details| {
                d.rules.quick_swap(
                    &details[item.role.to_string()],
                    &item,
                    &card.name,
                    context.equipped_owner(&card),
                )
            });
        let role = &d.rules.roles[&item.role];
        let preview = role.preview(item.role, &d.patch, detail);
        let margin = echo_core::energy_current(&preview)
            .zip(role.goal_bp(item.role, &d.patch, &preview))
            .map(|(n, g)| (n * 100.).round() as i64 - i64::from(g));
        if let Some(q) = d.live.swap.as_mut() {
            q.margin_bp = margin;
            q.branch = branch;
        }
        if training {
            d.live.swap = None;
        }
        if d.live.swap.is_some() {
            if let Some(req) = cache
                .as_ref()
                .and_then(|p| p.swap_request(&item, &card.name, card.level, &d.patch))
            {
                let (w, c, g) = d.ticket();
                let _ = tx.try_send(((w, c, g + 1), req));
            }
        }
        d.live.candidate = Some((item, card.name.clone()));
        shown = Some(card);
        calibrating = false;
        d.live.footer = footer;
        d.live.status = status;
        d.live.started = Some(stable);
        d.settings.enhance = training;
        d.settings.visible = true;
        d.view = Some(view);
        d.generation += 1;
        accepted = true;
    }
}
pub unsafe fn run(app: tauri::AppHandle) {
    let state = app.state::<StateData>();
    let root = state.lock().unwrap().dir.join("models");
    if RoInitialize(RO_INIT_MULTITHREADED).is_err() {
        log("WinRT unavailable");
        return;
    }
    let mut ocr = match Engine::load(&root) {
        Ok(v) => v,
        Err(err) => {
            log(&format!("OCR: {err}"));
            state
                .lock()
                .unwrap()
                .clear("本地模型加载失败，请检查 models");
            return;
        }
    };
    let mut measure = if std::env::args().any(|a| a == "--measure-live") {
        20
    } else {
        0
    };
    let mut context = Context::default();
    loop {
        sleep(Duration::from_millis(120));
        let hwnd = GetForegroundWindow();
        if !hud::game(hwnd) || !state.lock().unwrap().live.enabled {
            continue;
        }
        context.begin_window(hwnd.0 as usize);
        let result = session(
            &state,
            &app.state::<panel::Shared>(),
            hwnd,
            &mut ocr,
            &mut measure,
            &mut context,
        );
        if result.is_err() {
            context = Context::default();
        }
        let mut d = state.lock().unwrap();
        let status = d.live.status.clone();
        d.clear(&status);
        drop(d);
        if let Err(err) = result {
            log(&format!("capture stopped: {err}"));
            state.lock().unwrap().clear("采集不可用，正在重试");
            sleep(Duration::from_secs(2))
        }
    }
}
