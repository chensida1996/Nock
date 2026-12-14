use std::sync::atomic::{AtomicPtr, Ordering};

use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, RemoveClipboardFormatListener,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{CreateMutexW, GetCurrentProcess, TerminateProcess};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use app::App;

const WM_TRAY: u32 = WM_APP + 3;
const WM_MOUSELEAVE: u32 = 0x02A3;

static APP: AtomicPtr<App> = AtomicPtr::new(std::ptr::null_mut());

/// The app lives for the whole process and is only touched from the UI thread.
fn app() -> Option<&'static mut App> {
    unsafe { APP.load(Ordering::Relaxed).as_mut() }
}

fn lo(lp: LPARAM) -> i32 {
    (lp.0 & 0xffff) as i16 as i32
}
fn hi(lp: LPARAM) -> i32 {
    ((lp.0 >> 16) & 0xffff) as i16 as i32
}

fn main() -> Result<()> {
    // Release builds abort on panic, which would make the notch silently vanish.
    // Leave a note in %APPDATA%\\Notch\\crash.log so the cause can be found.
    std::panic::set_hook(Box::new(|info| {
        let _ = std::fs::write(store::data_dir().join("crash.log"), format!("{info}\n"));
    }));
    // Programs we launch inherit our working directory. Move it somewhere
    // harmless so Snipping Tool & co. never keep the project folder locked.
    let _ = std::env::set_current_dir(store::data_dir());
    unsafe {
        // one instance only
        let _single = CreateMutexW(None, true, w!("Local\\NockSingleInstance"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }

        // 1 ms timer resolution: the default 15.6 ms makes every timer fire late and uneven
        windows::Win32::Media::timeBeginPeriod(1);
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        // OLE (not just COM): needed to accept dropped files and to drag them back out
        windows::Win32::System::Ole::OleInitialize(None)?;

        let hinst: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = w!("NockWindow");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: hinst,
            lpszClassName: class,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassW(&wc);

        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
            class,
            w!(""), // no title: window pickers (OBS, screen recorders) skip untitled windows
            WS_POPUP,
            0,
            0,
            10,
            10,
            None,
            None,
            Some(hinst),
            None,
        )?;

        let boxed = Box::new(App::new(hwnd, sys::scale_of(sys::pick_monitor(store::load_config().monitor)))?);
        APP.store(Box::into_raw(boxed), Ordering::SeqCst);
        shelf::register(hwnd);

        // top bar window (same class; messages are routed by handle in wndproc)
        let bar_hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
            class,
            w!(""),
            WS_POPUP,
            0,
            0,
            10,
            10,
            None,
            None,
            Some(hinst),
            None,
        )?;
        let pop_hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
            class,
            w!(""),
            WS_POPUP,
            0,
            0,
            10,
            10,
            None,
            None,
            Some(hinst),
            None,
        )?;
        let buddy_hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
            class,
            w!(""),
            WS_POPUP,
            0,
            0,
            10,
            10,
            None,
            None,
            Some(hinst),
            None,
        )?;
        let stage_hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
            class,
            w!(""),
            WS_POPUP,
            0,
            0,
            10,
            10,
            None,
            None,
            Some(hinst),
            None,
        )?;
        if let Some(a) = app() {
            a.buddy = buddy::Buddy::new(buddy_hwnd, a.scale);
            a.stage = scene::Stage::new(stage_hwnd, a.scale);
            a.plan_scene();
            a.plan_peek();
            a.sync_stats();
            a.sync_water();
            a.sync_eyes();
            sys::sync_start_menu(a.cfg.start_menu);
            let mon_w = a.mon.right - a.mon.left;
            a.bar = bar::Bar::new(bar_hwnd, mon_w, a.scale);
            a.pop = pop::Pop::new(pop_hwnd, a.scale);
        }

        let _ = AddClipboardFormatListener(hwnd);
        // AltGr arrives as Ctrl+Alt, so layouts that type with AltGr+N/T/H can
        // pick Ctrl+Shift+Alt (hotkeys=2) or turn the shortcuts off (hotkeys=0)
        let mods = match app().map_or(1, |a| a.cfg.hotkeys) {
            0 => None,
            2 => Some(MOD_CONTROL | MOD_SHIFT | MOD_ALT | MOD_NOREPEAT),
            _ => Some(MOD_CONTROL | MOD_ALT | MOD_NOREPEAT),
        };
        if let Some(mods) = mods {
            // 1: pin, 3: quick-add a to-do from anywhere, 2: hide
            for (id, key) in [(1, 'N'), (3, 'T'), (2, 'H')] {
                let _ = RegisterHotKey(Some(hwnd), id, mods, key as u32);
            }
        }
        let _ = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(win_event),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        );
        add_tray(hwnd);

        if let Some(a) = app() {
            sys::watch_foreground_location(a.hwnd);
            a.on_foreground();
            a.update_reserve();
            a.sync_bar();
            a.load_brightness_once();
            a.on_media(); // pick up anything the media thread already found
            a.render();
            if !a.hidden {
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            }
            a.arm_minute_timer();
        }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        #[allow(unreachable_code)]
        quit_now(hwnd)
    }
}

/// Remove everything we registered and terminate the process immediately.
/// Result of the background update check (disabled in the Simplified Chinese build).
fn on_update(hwnd: HWND, _code: usize) {
    let cur = env!("CARGO_PKG_VERSION");
    let text = format!("Nock {cur} 简体中文版\n\n已关闭官方自动更新检查，以避免被英文原版覆盖。");
    unsafe {
        let _ = MessageBoxW(
            Some(hwnd),
            &HSTRING::from(text),
            w!("Nock 简体中文版"),
            MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND,
        );
    }
}

fn quit_now(hwnd: HWND) -> ! {
    unsafe {
        remove_tray(hwnd);
        let _ = RemoveClipboardFormatListener(hwnd);
        let _ = UnregisterHotKey(Some(hwnd), 1);
        let _ = UnregisterHotKey(Some(hwnd), 2);
        let _ = TerminateProcess(GetCurrentProcess(), 0);
    }
    std::process::exit(0)
}

unsafe extern "system" fn win_event(
    _hook: HWINEVENTHOOK,
    _event: u32,
    _hwnd: HWND,
    _object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    if let Some(a) = app() {
        sys::watch_foreground_location(a.hwnd);
        a.on_foreground();
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let Some(a) = app() else {
        return DefWindowProcW(hwnd, msg, wp, lp);
    };
    if a.is_bar(hwnd) {
        return a.bar_msg(hwnd, msg, wp, lp);
    }
    if a.is_pop(hwnd) {
        return a.pop_msg(hwnd, msg, wp, lp);
    }
    if a.is_buddy(hwnd) || a.is_stage(hwnd) {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    match msg {
        WM_TIMER => a.on_timer(wp.0),
        WM_MOUSEMOVE => a.on_mouse_move(lo(lp), hi(lp)),
        WM_MOUSELEAVE => a.on_mouse_leave(),
        WM_LBUTTONDOWN => a.on_lbutton_down(lo(lp), hi(lp)),
        WM_LBUTTONUP => a.on_lbutton_up(),
        WM_MOUSEWHEEL => {
            let delta = ((wp.0 >> 16) & 0xffff) as u16 as i16 as i32;
            let mut p = POINT {
                x: lo(lp),
                y: hi(lp),
            };
            let _ = ScreenToClient(hwnd, &mut p);
            a.on_wheel(delta, p.y);
        }
        WM_CHAR => a.on_char(wp.0 as u16),
        WM_KILLFOCUS => a.on_kill_focus(),
        WM_MOUSEACTIVATE => {
            let r = if a.is_entering() {
                MA_ACTIVATE
            } else {
                MA_NOACTIVATE
            };
            return LRESULT(r as isize);
        }
        WM_CLIPBOARDUPDATE => a.on_clipboard(),
        WM_SETTINGCHANGE => a.on_theme_change(),
        WM_HOTKEY => {
            match wp.0 {
                2 => a.toggle_tucked(),
                3 => a.quick_capture(),
                _ => a.toggle_pinned_open(),
            }
        }
        WM_DPICHANGED => a.on_display_change((wp.0 & 0xffff) as f32 / 96.0),
        WM_DISPLAYCHANGE => a.on_display_change(sys::scale_of(sys::pick_monitor(a.cfg.monitor))),
        WM_TRAY => on_tray(hwnd, a, lp),
        WM_DESTROY => {
            sys::reserve_top(hwnd, &RECT::default(), 0);
            PostQuitMessage(0)
        }
        m if m == app::WM_FRAME => a.on_frame(),
        m if m == media::WM_MEDIA => a.on_media(),
        m if m == radio::WM_RADIO => a.on_radio(),
        m if m == radio::WM_BTDONE => a.on_bt_done(wp.0 != 0),
        m if m == sys::WM_POP => a.on_pop_data(),
        m if m == sys::WM_EDGE => a.on_edge(),
        m if m == sys::WM_FSCHK => a.on_fullscreen_check(),
        m if m == sys::WM_APPLIST => a.on_app_list(),
        m if m == sys::WM_UPDATE => on_update(hwnd, wp.0),
        m if m == sys::WM_MIC => a.update_call(),
        m if m == sys::WM_BRIGHT => a.on_brightness(wp.0 != 0, lp.0 as u32),
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    LRESULT(0)
}

// --------------------------------------------------------------------- tray

/// The Notch icon, built from the PNG compiled into the exe (no resource compiler
/// needed). Falls back to the stock application icon if that ever fails.
fn app_icon() -> HICON {
    static PNG: &[u8] = include_bytes!("../assets/icon.png");
    unsafe {
        let size = GetSystemMetrics(SM_CXSMICON).max(16);
        CreateIconFromResourceEx(PNG, true, 0x0003_0000, size, size, LR_DEFAULTCOLOR)
            .or_else(|_| LoadIconW(None, IDI_APPLICATION))
            .unwrap_or_default()
    }
}

fn add_tray(hwnd: HWND) {
    unsafe {
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: WM_TRAY,
            hIcon: app_icon(),
            ..Default::default()
        };
        let tip: Vec<u16> = "Nock".encode_utf16().collect();
        nid.szTip[..tip.len()].copy_from_slice(&tip);
        let _ = Shell_NotifyIconW(NIM_ADD, &nid);
    }
}

fn remove_tray(hwnd: HWND) {
    unsafe {
        let nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            ..Default::default()
        };
        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
    }
}

fn on_tray(hwnd: HWND, a: &mut App, lp: LPARAM) {
    let ev = (lp.0 & 0xffff) as u32;
    if ev != WM_RBUTTONUP && ev != WM_CONTEXTMENU {
        if ev == WM_LBUTTONUP {
            a.toggle_pinned_open();
        }
        return;
    }
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let auto = if sys::autostart_enabled() {
            MF_CHECKED
        } else {
            MF_UNCHECKED
        };
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            5,
            if a.tucked { w!("显示灵动岛  (Ctrl+Alt+H)") } else { w!("隐藏灵动岛  (Ctrl+Alt+H)") },
        );
        let c24 = if a.cfg.clock_24h { MF_CHECKED } else { MF_UNCHECKED };
        let _ = AppendMenuW(menu, MF_STRING | c24, 11, w!("24 小时制时钟"));
        let tb = if a.cfg.top_bar { MF_CHECKED } else { MF_UNCHECKED };
        let _ = AppendMenuW(menu, MF_STRING | tb, 7, w!("顶部状态栏"));
        let st = if a.cfg.stats { MF_CHECKED } else { MF_UNCHECKED };
        let fh = if a.cfg.fs_hide { MF_CHECKED } else { MF_UNCHECKED };
        let _ = AppendMenuW(menu, MF_STRING | fh, 16, w!("全屏应用时自动隐藏"));
        let ah = if a.cfg.auto_hide { MF_CHECKED } else { MF_UNCHECKED };
        let _ = AppendMenuW(menu, MF_STRING | ah, 50, w!("自动隐藏（鼠标移至顶部边缘时显示）"));
        let sh = if a.cfg.smart_hide { MF_CHECKED } else { MF_UNCHECKED };
        let _ = AppendMenuW(menu, MF_STRING | sh, 51, w!("有窗口遮挡时淡出"));
        let ac = if a.cfg.auto_close { MF_CHECKED } else { MF_UNCHECKED };
        let _ = AppendMenuW(menu, MF_STRING | ac, 17, w!("鼠标移出时自动收起面板"));
        let sm = if a.cfg.smart { MF_CHECKED } else { MF_UNCHECKED };
        let _ = AppendMenuW(menu, MF_STRING | sm, 18, w!("智能提示（低电量、休息、复制链接）"));
        let ss = if a.cfg.smart_sound { MF_CHECKED } else { MF_UNCHECKED };
        let _ = AppendMenuW(menu, MF_STRING | ss, 19, w!("会议、低电量与休息提示音"));
        let ab = if a.cfg.auto_break { MF_CHECKED } else { MF_UNCHECKED };
        let _ = AppendMenuW(menu, MF_STRING | ab, 13, w!("专注结束后自动休息（5 分钟）"));
        let _ = AppendMenuW(menu, MF_STRING | st, 10, w!("顶部栏显示 CPU 与内存"));
        let res = if a.cfg.reserve_space { MF_CHECKED } else { MF_UNCHECKED };
        let _ = AppendMenuW(menu, MF_STRING | res, 6, w!("预留顶部屏幕空间（顶部栏关闭时）"));
        if let Ok(sub) = CreatePopupMenu() {
            let cur = a.cfg.buddy;
            let mark = |id: u8| if cur == id { MF_CHECKED } else { MF_UNCHECKED };
            let _ = AppendMenuW(sub, MF_STRING | mark(0), 20, w!("关闭"));
            let _ = AppendMenuW(sub, MF_STRING | mark(5), 25, w!("机器人（默认）"));
            let _ = AppendMenuW(sub, MF_STRING | mark(2), 22, w!("小猫"));
            let _ = AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(sub, MF_STRING | mark(6), 26, w!("浪人（像素，会说话）"));
            let _ = AppendMenuW(sub, MF_STRING | mark(7), 27, w!("信使（像素，会说话）"));
            let _ = AppendMenuW(sub, MF_STRING | mark(8), 28, w!("死灵法师（像素，会说话）"));
            let _ = AppendMenuW(menu, MF_POPUP, sub.0 as usize, w!("桌面伙伴"));
        }
        if let Ok(sub) = CreatePopupMenu() {
            let cur = a.cfg.idle_glance;
            let mark = |id: u8| if cur == id { MF_CHECKED } else { MF_UNCHECKED };
            let _ = AppendMenuW(sub, MF_STRING | mark(0), 90, w!("关闭"));
            let _ = AppendMenuW(sub, MF_STRING | mark(1), 91, w!("剩余待办"));
            let _ = AppendMenuW(sub, MF_STRING | mark(2), 92, w!("今日专注"));
            let _ = AppendMenuW(sub, MF_STRING | mark(3), 93, w!("CPU 与内存"));
            let _ = AppendMenuW(sub, MF_STRING | mark(4), 94, w!("下场会议"));
            let _ = AppendMenuW(menu, MF_POPUP, sub.0 as usize, w!("待机速览"));
        }
        let fb = if a.cfg.idle_focus_bar { MF_CHECKED } else { MF_UNCHECKED };
        let _ = AppendMenuW(menu, MF_STRING | fb, 95, w!("在灵动岛上显示专注进度条"));
        let dl = if a.cfg.day_line { MF_CHECKED } else { MF_UNCHECKED };
        let _ = AppendMenuW(menu, MF_STRING | dl, 96, w!("在灵动岛上显示工作日进度线"));
        let ic = if a.cfg.idle_cycle { MF_CHECKED } else { MF_UNCHECKED };
        let _ = AppendMenuW(menu, MF_STRING | ic, 97, w!("悬停向上滚动切换时间、日期与待办"));
        let sd = if a.cfg.state_dot { MF_CHECKED } else { MF_UNCHECKED };
        let _ = AppendMenuW(menu, MF_STRING | sd, 98, w!("灵动岛状态指示点（麦克风、电量、专注）"));
        let pk = if a.cfg.peek { MF_CHECKED } else { MF_UNCHECKED };
        let _ = AppendMenuW(menu, MF_STRING | pk, 99, w!("伙伴偶尔从灵动岛探头张望"));
        if let Ok(sub) = CreatePopupMenu() {
            let on = if a.cfg.scenes { MF_CHECKED } else { MF_UNCHECKED };
            let _ = AppendMenuW(sub, MF_STRING | on, 30, w!("偶尔播放小剧场"));
            let _ = AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(sub, MF_STRING, 31, w!("播放：巅峰对决"));
            let _ = AppendMenuW(sub, MF_STRING, 32, w!("播放：夺宝奇兵"));
            let _ = AppendMenuW(sub, MF_STRING, 33, w!("播放：联手出击"));
            let _ = AppendMenuW(sub, MF_STRING, 34, w!("播放：黄昏决斗"));
            let _ = AppendMenuW(sub, MF_STRING, 35, w!("播放：亡灵觉醒"));
            let _ = AppendMenuW(sub, MF_STRING, 36, w!("播放：巷战交锋"));
            let _ = AppendMenuW(sub, MF_STRING, 38, w!("播放：哈利大战伏地魔"));
            let _ = AppendMenuW(sub, MF_STRING, 39, w!("播放：猫头鹰送信"));
            let _ = AppendMenuW(sub, MF_STRING, 40, w!("播放：哈利与伙伴大战伏地魔"));
            let _ = AppendMenuW(sub, MF_STRING, 41, w!("播放：魁地奇比赛"));
            let _ = AppendMenuW(sub, MF_STRING, 42, w!("播放：摄魂怪来袭"));
            let _ = AppendMenuW(sub, MF_STRING, 43, w!("播放：周五上线部署"));
            let _ = AppendMenuW(sub, MF_STRING, 44, w!("播放：你忘了开麦"));
            let _ = AppendMenuW(sub, MF_STRING, 45, w!("播放：低电量求生"));
            let _ = AppendMenuW(sub, MF_STRING, 37, w!("播放：板球六分球")); // scene 6
            let _ = AppendMenuW(menu, MF_POPUP, sub.0 as usize, w!("趣味小剧场"));
        }
        if let Ok(sub) = CreatePopupMenu() {
            let cur = a.cfg.clock_style;
            for (i, name) in [w!("数字时钟"), w!("指针时钟"), w!("二进制时钟"), w!("距离周五倒计时")].into_iter().enumerate() {
                let m = if cur as usize == i { MF_CHECKED } else { MF_UNCHECKED };
                let _ = AppendMenuW(sub, MF_STRING | m, 60 + i, name);
            }
            let _ = AppendMenuW(menu, MF_POPUP, sub.0 as usize, w!("时钟样式"));
        }
        if let Ok(sub) = CreatePopupMenu() {
            let cur = a.cfg.water_min;
            for (i, (mins, name)) in [(0u16, w!("关闭")), (30, w!("每 30 分钟")), (45, w!("每 45 分钟")), (60, w!("每小时")), (90, w!("每 90 分钟"))].into_iter().enumerate() {
                let m = if cur == mins { MF_CHECKED } else { MF_UNCHECKED };
                let _ = AppendMenuW(sub, MF_STRING | m, 70 + i, name);
            }
            let _ = AppendMenuW(menu, MF_POPUP, sub.0 as usize, w!("喝水提醒"));
        }
        if let Ok(sub) = CreatePopupMenu() {
            let cur = a.cfg.eye_min;
            for (i, (mins, name)) in [(0u16, w!("关闭")), (20, w!("每 20 分钟")), (30, w!("每 30 分钟")), (45, w!("每 45 分钟"))].into_iter().enumerate() {
                let m = if cur == mins { MF_CHECKED } else { MF_UNCHECKED };
                let _ = AppendMenuW(sub, MF_STRING | m, 80 + i, name);
            }
            let _ = AppendMenuW(menu, MF_POPUP, sub.0 as usize, w!("远眺护眼提醒"));
        }
        let mons = sys::monitors().len();
        if mons > 1 {
            if let Ok(sub) = CreatePopupMenu() {
                let cur = a.cfg.monitor as usize;
                let _ = AppendMenuW(sub, MF_STRING | if cur == 0 { MF_CHECKED } else { MF_UNCHECKED }, 100, w!("主显示器"));
                for i in 1..=mons.min(16) {
                    let m = if cur == i { MF_CHECKED } else { MF_UNCHECKED };
                    let _ = AppendMenuW(sub, MF_STRING | m, 100 + i, &HSTRING::from(format!("显示器 {i}")));
                }
                let _ = AppendMenuW(menu, MF_POPUP, sub.0 as usize, w!("显示在指定屏幕"));
            }
        }
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(menu, MF_STRING | auto, 1, w!("开机自启动"));
        let sm = if a.cfg.start_menu { MF_CHECKED } else { MF_UNCHECKED };
        let _ = AppendMenuW(menu, MF_STRING | sm, 14, w!("在开始菜单和搜索中显示"));
        let _ = AppendMenuW(menu, MF_STRING, 2, w!("编辑固定应用"));
        let _ = AppendMenuW(menu, MF_STRING, 3, w!("重新加载固定应用"));
        let _ = AppendMenuW(menu, MF_STRING, 4, w!("打开配置文件夹"));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(menu, MF_STRING, 15, w!("关于 Nock 简体中文版（已关闭自动更新）"));
        let _ = AppendMenuW(menu, MF_STRING, 9, w!("退出"));

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            None,
            hwnd,
            None,
        );
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);

        match cmd.0 {
            1 => sys::set_autostart(!sys::autostart_enabled()),
            2 => sys::open(
                "notepad.exe",
                &format!("\"{}\"", store::apps_path().display()),
            ),
            3 => a.reload_apps(),
            5 => a.toggle_tucked(),
            6 => a.toggle_reserve(),
            7 => a.toggle_top_bar(),
            10 => a.toggle_stats(),
            11 => a.toggle_clock24(),
            13 => a.toggle_auto_break(),
            16 => a.toggle_fs_hide(),
            17 => a.toggle_auto_close(),
            50 => a.toggle_auto_hide(),
            51 => a.toggle_smart_hide(),
            18 => a.toggle_smart(),
            19 => a.toggle_smart_sound(),
            14 => {
                a.cfg.start_menu = !a.cfg.start_menu;
                store::save_config(&a.cfg);
                sys::sync_start_menu(a.cfg.start_menu);
            }
            4 => sys::open(&store::data_dir().to_string_lossy(), ""),
            15 if sys::is_packaged() => {
                // Store policy: a Store app is updated only by the Store
                MessageBoxW(Some(hwnd), w!("Nock 通过 Microsoft Store 更新。"), w!("Nock 简体中文版"), MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND);
            }
            15 => sys::check_update(hwnd.0 as isize),
            20..=29 => a.set_buddy((cmd.0 - 20) as u8),
            90..=94 => a.set_idle_glance((cmd.0 - 90) as u8),
            95 => a.toggle_idle_focus_bar(),
            96 => a.toggle_day_line(),
            97 => a.toggle_idle_cycle(),
            98 => a.toggle_state_dot(),
            99 => a.toggle_peek(),
            30 => a.toggle_scenes(),
            60..=63 => a.set_clock_style((cmd.0 - 60) as u8),
            80..=83 => a.set_eye_min([0u16, 20, 30, 45][(cmd.0 - 80) as usize]),
            70..=74 => a.set_water_min([0u16, 30, 45, 60, 90][(cmd.0 - 70) as usize]),
            100..=116 => a.set_monitor((cmd.0 - 100) as u8),
            31..=45 => a.play_scene((cmd.0 - 31) as usize),
            9 => {
                // Clean up, then end the process outright so no helper thread,
                // hook or COM apartment can keep notch.exe alive.
                let _ = DestroyWindow(hwnd);
                quit_now(hwnd);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_messages_are_all_different() {
        let all = [
            ("media", media::WM_MEDIA),
            ("brightness", sys::WM_BRIGHT),
            ("tray", WM_TRAY),
            ("radio", radio::WM_RADIO),
            ("popup", sys::WM_POP),
            ("edge", sys::WM_EDGE),
            ("fullscreen", sys::WM_FSCHK),
            ("bluetooth done", radio::WM_BTDONE),
            ("app list", sys::WM_APPLIST),
            ("update", sys::WM_UPDATE),
            ("mic", sys::WM_MIC),
            ("frame", app::WM_FRAME),
        ];
        for (i, (na, a)) in all.iter().enumerate() {
            for (nb, b) in &all[i + 1..] {
                assert_ne!(a, b, "{na} and {nb} use the same message number");
            }
        }
    }
}
