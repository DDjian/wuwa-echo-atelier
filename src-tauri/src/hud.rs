use crate::StateData;
use echo_core::layout::Scene;
use std::{ptr::null_mut, time::Duration};
use tauri::{Emitter, Manager};
use windows::{
    core::{w, Result},
    Win32::{
        Foundation::*,
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Gdi::*,
        },
        UI::WindowsAndMessaging::*,
    },
};
struct Surface(HDC, HBITMAP, HGDIOBJ);
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.0, self.2);
            let _ = DeleteObject(self.1);
            let _ = DeleteDC(self.0);
        }
    }
}
unsafe fn paint(hwnd: HWND, a: &Scene, origin: POINT) -> Result<()> {
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: a.w,
            biHeight: -a.h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = null_mut();
    let bmp = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut pixels, None, 0)?;
    let dc = CreateCompatibleDC(None);
    let _surface = Surface(dc, bmp, SelectObject(dc, bmp));
    let d2: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
    let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
    let t = d2.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.,
        dpiY: 96.,
        ..Default::default()
    })?;
    t.BindDC(
        dc,
        &RECT {
            left: 0,
            top: 0,
            right: a.w,
            bottom: a.h,
        },
    )?;
    t.BeginDraw();
    t.Clear(Some(&D2D1_COLOR_F::default()));
    t.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
    for s in &a.items {
        let rgb = |n: u32| ((s.color >> n) & 255) as f32 / 255.;
        let brush = t.CreateSolidColorBrush(
            &D2D1_COLOR_F {
                r: rgb(16),
                g: rgb(8),
                b: rgb(0),
                a: s.alpha,
            },
            None,
        )?;
        let rect = D2D_RECT_F {
            left: s.x,
            top: s.y,
            right: s.x + s.w,
            bottom: s.y + s.h,
        };
        if s.text.is_empty() {
            t.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect,
                    radiusX: s.radius,
                    radiusY: s.radius,
                },
                &brush,
            )
        } else {
            let fmt = dw.CreateTextFormat(
                w!("Microsoft YaHei UI"),
                None,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                s.size,
                w!("zh-CN"),
            )?;
            fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            if s.center {
                fmt.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?
            } else if s.right {
                fmt.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING)?
            }
            let text = s.text.encode_utf16().collect::<Vec<_>>();
            if hwnd.0.is_null() {
                let layout = dw.CreateTextLayout(&text, &fmt, s.w, s.h)?;
                let mut metrics = DWRITE_TEXT_METRICS::default();
                layout.GetMetrics(&mut metrics)?;
                if metrics.width > s.w + 0.5 || metrics.lineCount != 1 {
                    crate::log(&format!(
                        "overflow {} measured={} room={} lines={}",
                        s.text, metrics.width, s.w, metrics.lineCount
                    ));
                    panic!("text outside layout");
                }
            }
            t.DrawText(
                &text,
                &fmt,
                &rect,
                &brush,
                if matches!(s.color, 0xbad1e3 | 0xffc34d | 0xabbccd) {
                    D2D1_DRAW_TEXT_OPTIONS_CLIP
                } else {
                    D2D1_DRAW_TEXT_OPTIONS_NONE
                },
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }
    t.EndDraw(None, None)?;
    for hint in a.items.iter().filter(|v| v.color == 0xabbccd) {
        let bytes = std::slice::from_raw_parts(pixels.cast::<u8>(), (a.w * a.h * 4) as usize);
        let mut left = a.w;
        let mut right = 0;
        for y in hint.y.ceil() as i32..(hint.y + hint.h).floor().min(a.h as f32) as i32 {
            for x in hint.x.floor() as i32..a.w {
                let i = ((a.w * y + x) * 4) as usize;
                if bytes[i] > 135 && bytes[i + 3] > 180 {
                    left = left.min(x);
                    right = right.max(x);
                }
            }
        }
        crate::log(&format!(
            "current_hint={} pixels_x={left}..{right} column={}..{} width={}",
            hint.text,
            hint.x,
            hint.x + hint.w,
            a.w
        ));
        if hwnd.0.is_null() {
            assert!(left >= hint.x.floor() as i32 && right > left && right < a.w - 2);
        }
    }
    if let Some(line) = a
        .items
        .iter()
        .rev()
        .find(|v| matches!(v.color, 0xbad1e3 | 0xffc34d))
    {
        let bytes = std::slice::from_raw_parts(pixels.cast::<u8>(), (a.w * a.h * 4) as usize);
        if hwnd.0.is_null() {
            let hint = a.items.last().unwrap();
            assert_eq!(hint.color, 0xaac4d9);
            assert!(hint.y > line.y + line.h && hint.y + hint.h <= a.h as f32);
            crate::log(&format!("shortcut {}", hint.text));
        }
        let channel = if line.color == 0xffc34d { 2 } else { 0 };
        let count = bytes
            .chunks_exact(4)
            .skip(line.y.max(0.) as usize * a.w as usize)
            .filter(|p| p[channel] > 160 && p[3] > 180)
            .count();
        let mut left = a.w;
        let mut right = 0;
        let mut bottom = 0;
        for (i, p) in bytes
            .chunks_exact(4)
            .enumerate()
            .skip(line.y.max(0.) as usize * a.w as usize)
        {
            if p[channel] > 140 && p[3] > 180 {
                let x = i as i32 % a.w;
                left = left.min(x);
                right = right.max(x);
                bottom = i as i32 / a.w;
            }
        }
        let bottom_pad = a.h - 1 - bottom;
        crate::log(&format!(
            "footer_bounds x={left}..{right} bottom_pad={bottom_pad} width={}",
            a.w
        ));
        if hwnd.0.is_null() && a.w == 319 {
            assert!(left >= 19 && right <= a.w - 20 && bottom_pad >= 14 && bottom > 0);
        }
        let rows: Vec<_> = a
            .items
            .iter()
            .filter(|v| {
                (v.right && v.x < a.w as f32 * 0.1 && v.text != "★ MAX") || v.text == "未激活"
            })
            .map(|v| (v.y + v.h / 2. + a.y as f32).round() as i32)
            .collect();
        crate::log(&format!(
            "footer_pixels={count} text={} row_centers={rows:?}",
            line.text
        ));
    }
    if hwnd.0.is_null() {
        let bytes = std::slice::from_raw_parts(pixels.cast::<u8>(), (a.w * a.h * 4) as usize);
        let bright = bytes
            .chunks_exact(4)
            .filter(|p| p[0] > 160 && p[3] > 180)
            .count();
        crate::log(&format!("native raster {}x{} bright={bright}", a.w, a.h));
        assert!(bright > 100);
        return Ok(());
    }
    let pos = POINT {
        x: origin.x + a.x,
        y: origin.y + a.y,
    };
    let sz = SIZE { cx: a.w, cy: a.h };
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    UpdateLayeredWindow(
        hwnd,
        None,
        Some(&pos),
        Some(&sz),
        dc,
        Some(&POINT::default()),
        COLORREF(0),
        Some(&blend),
        ULW_ALPHA,
    )?;
    SetWindowPos(
        hwnd,
        HWND_TOPMOST,
        pos.x,
        pos.y,
        a.w,
        a.h,
        SWP_NOACTIVATE | SWP_SHOWWINDOW,
    )
}
pub(crate) unsafe fn game(fg: HWND) -> bool {
    let mut class = [0; 64];
    let len = GetClassNameW(fg, &mut class);
    if String::from_utf16_lossy(&class[..len as usize]) != "UnrealWindow" {
        return false;
    }
    let mut name = [0; 128];
    let n = GetWindowTextW(fg, &mut name);
    let t = String::from_utf16_lossy(&name[..n as usize]);
    matches!(t.trim(), "鸣潮" | "Wuthering Waves") && !IsIconic(fg).as_bool()
}
unsafe fn create_hud() -> Result<HWND> {
    CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
        w!("STATIC"),
        w!("Echo Atelier HUD"),
        WS_POPUP,
        0,
        0,
        1,
        1,
        None,
        None,
        None,
        None,
    )
}
unsafe fn ensure_hud<K>(h: &mut HWND, last: &mut Option<K>, invalid_error: bool) -> Result<()> {
    let valid = IsWindow(*h).as_bool();
    if valid && !invalid_error {
        return Ok(());
    }
    *last = None;
    if valid {
        DestroyWindow(*h)?;
    }
    *h = create_hud()?;
    crate::log("HUD window recreated");
    Ok(())
}
pub unsafe fn run(app: tauri::AppHandle, mut keys: crate::hotkey::Controller) -> Result<()> {
    let mut h = create_hud()?;
    let mut last = None;

    loop {
        let Some(main) = app.get_webview_window("main") else {
            break;
        };
        let fg = GetForegroundWindow();
        let in_game = game(fg);
        let own = main.hwnd().is_ok_and(|m| m.0 == fg.0);
        keys.tick(&app, &main, own, in_game);
        let hotkey = &keys.picker.status;
        let registered = hotkey.state == "active";
        let mut msg = MSG::default();
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            if msg.message == WM_HOTKEY {
                if !(own || in_game)
                    || GetForegroundWindow() != fg
                    || !keys
                        .picker
                        .accepts(msg.wParam.0 as i32, msg.lParam.0 as u32)
                {
                    continue;
                }
                let _ = ShowWindow(h, SW_HIDE);
                last = None;
                let _ = main.unminimize();
                let _ = main.show();
                let _ = main.set_focus();
                let _ = app.emit("picker", in_game);
            } else {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        // Even an unchanged scene needs painting again if the OS discarded our HWND.
        if let Err(err) = ensure_hud(&mut h, &mut last, false) {
            crate::log(&err.to_string());
            std::thread::sleep(Duration::from_millis(250));
            continue;
        }
        let data = app.state::<StateData>();
        let (s, rev, view, footer, overview, swap) = {
            let d = data.lock().unwrap();
            (
                d.settings.clone(),
                d.generation,
                d.view.clone(),
                d.live.enabled.then(|| d.live.footer.clone()),
                d.live.overview.clone(),
                d.live.swap.clone(),
            )
        };
        let mut rect = RECT::default();
        let mut origin = POINT::default();
        if in_game
            && fg == GetForegroundWindow()
            && s.visible
            && GetClientRect(fg, &mut rect).is_ok()
            && ClientToScreen(fg, &mut origin).as_bool()
            && rect.bottom > 0
            && rect.right > 0
        {
            let key = (
                s.clone(),
                rev,
                hotkey.revision,
                rect.right,
                rect.bottom,
                origin.x,
                origin.y,
            );
            if last.as_ref() != Some(&key) {
                let scene = overview
                    .as_ref()
                    .map(|o| echo_core::layout::overview_scene(o, rect.right, rect.bottom))
                    .or_else(|| {
                        view.as_ref().and_then(|v| match &footer {
                            Some(text) => echo_core::layout::live_with_swap(
                                v,
                                &s,
                                rect.right,
                                rect.bottom,
                                text,
                                swap.as_ref(),
                                &hotkey.binding.label(),
                            ),
                            None => echo_core::layout::scene(v, &s, rect.right, rect.bottom),
                        })
                    });
                if let Some(a) = scene {
                    let mut current = data.lock().unwrap();
                    if current.generation != rev || GetForegroundWindow() != fg {
                        continue;
                    }
                    match paint(h, &a, origin) {
                        Ok(()) => {
                            crate::log(&format!(
                                "paint client={}x{} hud=({},{}) {}x{} focus_unchanged={} hotkey={}",
                                rect.right,
                                rect.bottom,
                                a.x,
                                a.y,
                                a.w,
                                a.h,
                                GetForegroundWindow() == fg,
                                registered
                            ));
                            if let Some(t) = current.live.started.take() {
                                crate::log(&format!(
                                    "stable_to_hud_ms={}",
                                    t.elapsed().as_millis()
                                ));
                            }
                            last = Some(key)
                        }
                        Err(err) => {
                            crate::log(&err.to_string());
                            drop(current);
                            last = None;
                            let invalid = err.code().0 as u32 == 0x80070578;
                            if invalid || !IsWindow(h).as_bool() {
                                if let Err(e) = ensure_hud(&mut h, &mut last, invalid) {
                                    crate::log(&e.to_string());
                                }
                                continue;
                            }
                            let _ = ShowWindow(h, SW_HIDE);
                            std::thread::sleep(Duration::from_secs(1))
                        }
                    }
                }
            }
        } else if last.take().is_some() {
            let _ = ShowWindow(h, SW_HIDE);
        }
        std::thread::sleep(Duration::from_millis(32));
    }
    let _ = DestroyWindow(h);
    Ok(())
}

pub unsafe fn smoke(forecast: bool) -> Result<()> {
    use echo_core::{
        layout::{live_scene, Settings},
        Rules, View,
    };
    if !forecast {
        recovery_smoke()?;
    }
    let views = Rules::baseline().samples();
    for (w, h) in [(2560, 1440), (3840, 2160)] {
        if !forecast {
            use echo_core::overview::{Overview, Slot};
            for met in [true, false] {
                let o = Overview {
                    panel: Some(("综合 115.1".into(), "SS".into())),
                    energy: Some((
                        if met {
                            "共效 134.4% / 推荐 120%  ✓"
                        } else {
                            "共效 111.6% / 推荐 125%  差 13.4%"
                        }
                        .into(),
                        met,
                    )),
                    role: "安娜 · 6链 · 恒谐·手选".into(),
                    total: Some((21567, "SSS")),
                    sets: "血棘权欲之路 4/5 · 同名冲突".into(),
                    warning: true,
                    slots: [4, 3, 3, 1, 1]
                        .into_iter()
                        .map(|cost| {
                            Some(Slot {
                                name: "异相·无冠者测试".into(),
                                cost,
                                score: 4367,
                                grade: "SSS",
                                issue: String::new(),
                                double: true,
                            })
                        })
                        .collect(),
                    weakest: Some(1),
                    advice: vec![
                        "梦魇·刺玫 (3C) · 主词条不适配".into(),
                        "双暴 0/5 · 梦魇·刺玫等5件缺项".into(),
                        "共效还差 12.30%".into(),
                    ],
                    stamp: "12-28 18:38".into(),
                };
                let a = echo_core::layout::overview_scene(&o, w, h);
                let mut compact = o.clone();
                compact.role = "莫宁 · 1链".into();
                compact.panel = None;
                compact.advice = vec!["岩蛛S4型 (1C) · 得分最低".into()];
                compact.energy = met.then(|| ("共效 260.0% / 推荐 260%  ✓".into(), true));
                let small = echo_core::layout::overview_scene(&compact, w, h);
                assert!(small.h * 100 < a.h * 80);
                for scene in [&small, &a] {
                    let footer = scene.items.last().unwrap();
                    let padding = (scene.h as f32 - footer.y - footer.h) * 1440. / h as f32;
                    assert!((14.0..=16.1).contains(&padding));
                    assert!(scene
                        .items
                        .iter()
                        .all(|v| v.y >= 0. && v.y + v.h <= scene.h as f32));
                }
                paint(HWND::default(), &small, POINT::default())?;
                crate::log(&format!(
                    "compact overview {w}x{h} energy={met} height={} full={}",
                    small.h, a.h
                ));
                assert!(
                    a.items.iter().any(|v| v.text.starts_with("综合 "))
                        && a.items.iter().any(|v| v.text.starts_with("声骸 "))
                );
                assert_eq!(a.items.iter().filter(|v| v.center).count(), 2);
                let (left, right, top) = (79, 90, 11);
                assert!(
                    a.x * 100 >= w * left
                        && (a.x + a.w) * 100 <= w * right
                        && a.y * 100 >= h * top
                        && (a.y + a.h) * 100 <= h * 62
                );
                paint(HWND::default(), &a, POINT::default())?;
                crate::log(&format!(
                    "overview smoke met={met} {w}x{h} pos=({}, {}) {}x{}",
                    a.x, a.y, a.w, a.h
                ));
            }
        }
        for enhance in [false, true] {
            let settings = Settings {
                sample: 0,
                enhance,
                visible: true,
                offsets: [[0, 0]; 2],
                zoom: 100,
            };
            let draw = |v: &View| -> Result<()> {
                let a = echo_core::layout::live_with_swap(
                    v,
                    &settings,
                    w,
                    h,
                    if enhance {
                        "继承 · 长路启航 · 爱弥斯"
                    } else {
                        "长路启航 · 爱弥斯(聚爆)"
                    },
                    None,
                    if enhance { "Ctrl+Shift+Q" } else { "Alt+E" },
                )
                .unwrap();
                if let View::Growing { forecast, .. } = v {
                    let grid = |text: &str| a.items.iter().find(|t| t.text == text).unwrap();
                    let first = a
                        .items
                        .iter()
                        .find(|t| matches!(t.text.as_str(), "白胚基准" | "达标"))
                        .unwrap();
                    for name in ["上限", "下条有效", &forecast.crit] {
                        assert_eq!(grid(name).size, first.size);
                    }
                    assert_eq!(first.x, grid("下条有效").x);
                    assert_eq!(grid("上限").x, grid(&forecast.crit).x);
                    crate::log(&format!("grid width={} size={:.2}", a.w, first.size));
                    let conclusion = forecast.conclusion();
                    let color = a.items.iter().find(|t| t.text == conclusion).unwrap().color;
                    let expected = match forecast.advice {
                        "继续" | "可开胚" | "已达标 · 保留" => 0x50de83,
                        "偏低 · 慎继续" => 0xffda88,
                        _ => 0xff837a,
                    };
                    assert_eq!(color, expected);
                    if forecast.advice.starts_with("主词条不对") {
                        assert!(a
                            .items
                            .iter()
                            .any(|t| t.text == "6.0%" && t.color == 0xff837a));
                        assert!(a
                            .items
                            .iter()
                            .any(|t| t.text == "0.00" && t.color == 0xff837a));
                    }
                    crate::log(&format!("advice={conclusion} color={color:06x}"));
                }
                crate::log(&format!(
                    "smoke enhance={enhance} pos=({}, {}) {}x{} {}",
                    a.x,
                    a.y,
                    a.w,
                    a.h,
                    a.items
                        .iter()
                        .filter(|t| !t.text.is_empty())
                        .map(|t| t.text.as_str())
                        .collect::<Vec<_>>()
                        .join(" | ")
                ));
                paint(HWND::default(), &a, POINT::default())
            };
            if !forecast {
                draw(&views[0])?;
                for (i, delta) in [(0, -1), (4, 245)] {
                    let swap = echo_core::swap::QuickSwap {
                        branch: "声骸·手选".into(),
                        margin_bp: Some(-1200),
                        energy_delta_bp: 1000,
                        cost: 4,
                        thresholds: [0, 2000, 3000, 3500, 4000, 4500],
                        same_name: i == 0,
                        slot: 1,
                        panel: (i == 4).then_some((10670, 10330)),
                        name: "异相·梦魇·凯尔匹超长测试名称".into(),
                        old: 3371,
                        delta,
                        changes: "暴击 -1.2%  暴伤 +4.8%  共效 +10.0%".into(),
                    };
                    let a = echo_core::layout::live_with_swap(
                        &views[i],
                        &settings,
                        w,
                        h,
                        "长路启航 · 爱弥斯·聚爆(已锁)",
                        Some(&swap),
                        "Ctrl+Shift+Q",
                    )
                    .unwrap();
                    assert!(a.items.iter().any(|v| v.text.contains("无提升")));
                    assert!(a.items.iter().any(|v| v.text == "声骸"));
                    assert_eq!(a.items.iter().any(|v| v.text == "综合"), i == 4);
                    paint(HWND::default(), &a, POINT::default())?;
                    crate::log(&format!(
                        "swap smoke {w}x{h} enhance={enhance} sample={i} delta={delta}"
                    ));
                }
                let item = echo_core::Item {
                    role: 1409,
                    cost: 1,
                    set: 17,
                    phantom: false,
                    feather: false,
                    rows: vec![
                        ("生命".into(), 228),
                        ("小生命".into(), 22800),
                        ("暴击伤害".into(), 162),
                        ("暴击".into(), 99),
                        ("攻击".into(), 86),
                        ("共鸣效率".into(), 68),
                        ("小生命".into(), 4300),
                    ],
                };
                let v = Rules::baseline().evaluate(&item, &Default::default());
                let a = live_scene(&v, &settings, w, h, "愿戴荣光 · 卡提希娅(已锁)").unwrap();
                assert!(a.items.iter().any(|t| t.text == "32.43"));
                paint(HWND::default(), &a, POINT::default())?;
                continue;
            }
            let item = echo_core::Item {
                role: 1210,
                cost: 1,
                set: 27,
                phantom: true,
                feather: false,
                rows: vec![
                    ("攻击".into(), 151),
                    ("小生命".into(), 19150),
                    ("攻击".into(), 86),
                    ("暴击伤害".into(), 138),
                    ("生命".into(), 86),
                    ("暴击".into(), 69),
                ],
            };
            let rules = Rules::baseline();
            let falcon = echo_core::Item {
                cost: 3,
                rows: vec![
                    ("攻击".into(), 156),
                    ("小攻击".into(), 520),
                    ("重击伤害".into(), 64),
                    ("防御".into(), 100),
                ],
                ..item.clone()
            };
            draw(&rules.evaluate(&falcon, &Default::default()))?;
            let wrong = echo_core::Item {
                rows: vec![("气动伤害".into(), 60), ("小攻击".into(), 200)],
                ..falcon
            };
            for level in [0, 1] {
                draw(&rules.evaluate_at_level(&wrong, &Default::default(), level))?;
            }
            let mut fresh = wrong.clone();
            fresh.rows[0].0 = "攻击".into();
            let mut baseline = rules.evaluate(&fresh, &Default::default());
            if let View::Growing { forecast, .. } = &mut baseline {
                forecast.chance = "0.8%".into();
            }
            draw(&baseline)?;
            let mut v = rules.evaluate(&item, &Default::default());
            draw(&v)?;
            for (chance, ratio, advice) in [
                ("0.4%", "0.3×", "建议停手 · 不如换胚"),
                ("12.3%", "15.4×", "继续"),
                ("99.9%", ">99×", "继续"),
                ("0.8%", "1.0×", "继续"),
                ("4.2%", "5.3×", "继续"),
                ("0.6%", "0.7×", "偏低 · 慎继续"),
                ("<0.1%", "<0.1×", "建议停手 · 不如换胚"),
            ] {
                if let View::Growing { forecast, .. } = &mut v {
                    forecast.chance = chance.into();
                    forecast.ratio = Some(ratio.into());
                    forecast.advice = advice;
                    forecast.effective = "58.3%".into();
                    forecast.crit = "下条出暴 16.7%".into();
                }
                draw(&v)?;
            }
            for (crit, advice) in [
                ("余槽不足双暴", "建议停手 · 上限不足"),
                ("下条出暴 18.2%", "建议停手 · 前二全歪"),
                ("下条暴击 10.0%", "偏低 · 慎继续"),
                ("下条暴伤 11.1%", "建议停手 · 不如换胚"),
                ("已双暴 ✓", "已达标 · 保留"),
                ("下条出暴 15.4%", "可开胚"),
                ("下条暴击 11.1%", "继续"),
            ] {
                if let View::Growing { card, forecast, .. } = &mut v {
                    card.rows[0].value = "30.0%".into();
                    card.rows[0].score = "12.34".into();
                    card.rows[0].current = Some("10.50".into());
                    forecast.ratio = None;
                    forecast.crit = crit.into();
                    forecast.advice = advice;
                    forecast.effective = "46.2%".into();
                    forecast.chance = ">99.9%".into();
                } else {
                    panic!("missing forecast");
                }
                draw(&v)?;
            }
        }
    }
    crate::log("native smoke passed");
    Ok(())
}

unsafe fn recovery_smoke() -> Result<()> {
    let mut h = create_hud()?;
    let mut last = Some(1);
    DestroyWindow(h)?;
    ensure_hud(&mut h, &mut last, false)?;
    assert!(last.is_none() && IsWindow(h).as_bool());
    last = Some(2);
    ensure_hud(&mut h, &mut last, true)?;
    assert!(last.is_none() && IsWindow(h).as_bool());
    DestroyWindow(h)?;
    crate::log("HUD recovery smoke passed: destroyed + invalid handle error");
    Ok(())
}
#[test]
fn destroyed_window_invalidates_cached_scene() {
    unsafe {
        recovery_smoke().unwrap();
    }
}
