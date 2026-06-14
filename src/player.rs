use crate::macro_data::{InputAction, MacroData, MouseButton};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::Win32::Foundation::{HWND, POINT, WPARAM, LPARAM, BOOL};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::{thread, time, mem};

/// 再生モード
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayMode {
    /// SendInput: 物理デバイスを乗っ取る。確実だがマウス/キーボードが動く
    SendInput,
    /// PostMessage: 対象ウィンドウに直接メッセージ送信。乗っ取りなし、動くかはアプリ次第
    PostMessage,
}

impl PlayMode {
    pub fn label(&self) -> &'static str {
        match self {
            PlayMode::SendInput   => "通常モード（確実・乗っ取りあり）",
            PlayMode::PostMessage => "ウィンドウ送信（乗っ取りなし・不確実）",
        }
    }
}

#[derive(Clone)]
pub struct Player {
    is_playing: Arc<AtomicBool>,
    stop_requested: Arc<AtomicBool>,
}

impl Player {
    pub fn new() -> Self {
        Self {
            is_playing: Arc::new(AtomicBool::new(false)),
            stop_requested: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn request_stop(&self) {
        self.stop_requested.store(true, Ordering::SeqCst);
    }

    pub fn clear_stop(&self) {
        self.stop_requested.store(false, Ordering::SeqCst);
    }

    pub fn is_playing(&self) -> bool {
        self.is_playing.load(Ordering::SeqCst)
    }

    pub fn play(&mut self, macro_data: &MacroData, repeat_count: u32, mode: PlayMode, target_hwnd: Option<HWND>) {
        self.is_playing.store(true, Ordering::SeqCst);
        self.clear_stop();
        println!("再生を開始しました: {} ({:?})", macro_data.name, mode);

        let unlimited = repeat_count == 0;
        let total_rounds = if unlimited { u32::MAX } else { repeat_count.max(1) };

        for _ in 0..total_rounds {
            if self.stop_requested.load(Ordering::SeqCst) { break; }

            for action in &macro_data.actions {
                if self.stop_requested.load(Ordering::SeqCst) { break; }

                match mode {
                    PlayMode::SendInput => Self::dispatch_sendinput(action),
                    PlayMode::PostMessage => {
                        let hwnd = target_hwnd.unwrap_or_else(|| unsafe { GetForegroundWindow() });
                        Self::dispatch_postmessage(action, hwnd);
                    }
                }
            }
        }

        self.is_playing.store(false, Ordering::SeqCst);
        println!("再生が終了しました");
    }

    pub fn stop(&mut self) {
        self.is_playing.store(false, Ordering::SeqCst);
        self.request_stop();
    }

    // ── SendInput モード ──────────────────────────────────────────
    fn dispatch_sendinput(action: &InputAction) {
        match action {
            InputAction::KeyDown(vk)         => { Self::send_key(*vk, true);  thread::sleep(time::Duration::from_millis(5)); }
            InputAction::KeyUp(vk)           => { Self::send_key(*vk, false); thread::sleep(time::Duration::from_millis(5)); }
            InputAction::MouseMove(x, y)     => Self::send_mouse_move(*x, *y),
            InputAction::MouseDown(btn)      => Self::send_mouse_button(*btn, true),
            InputAction::MouseUp(btn)        => Self::send_mouse_button(*btn, false),
            InputAction::MouseWheel(_dx, dy) => Self::send_mouse_wheel(*dy),
            InputAction::Wait(ms)            => thread::sleep(time::Duration::from_millis(*ms)),
        }
    }

    fn send_key(vk_code: u16, is_down: bool) {
        unsafe {
            let mut inputs: [INPUT; 1] = mem::zeroed();
            inputs[0].r#type = INPUT_KEYBOARD;
            inputs[0].Anonymous.ki.wVk = VIRTUAL_KEY(vk_code);
            inputs[0].Anonymous.ki.dwFlags = if is_down { KEYBD_EVENT_FLAGS(0) } else { KEYEVENTF_KEYUP };
            SendInput(&inputs, mem::size_of::<INPUT>() as i32);
        }
    }

    fn send_mouse_move(x: i32, y: i32) {
        unsafe {
            let screen_width  = GetSystemMetrics(SM_CXSCREEN).max(1);
            let screen_height = GetSystemMetrics(SM_CYSCREEN).max(1);
            let abs_x = ((x.max(0) * 65535) / (screen_width  - 1).max(1)).clamp(0, 65535);
            let abs_y = ((y.max(0) * 65535) / (screen_height - 1).max(1)).clamp(0, 65535);
            let mut inputs: [INPUT; 1] = mem::zeroed();
            inputs[0].r#type = INPUT_MOUSE;
            inputs[0].Anonymous.mi.dx = abs_x;
            inputs[0].Anonymous.mi.dy = abs_y;
            inputs[0].Anonymous.mi.dwFlags = MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE;
            SendInput(&inputs, mem::size_of::<INPUT>() as i32);
        }
    }

    fn send_mouse_button(btn: MouseButton, is_down: bool) {
        unsafe {
            let mut inputs: [INPUT; 1] = mem::zeroed();
            inputs[0].r#type = INPUT_MOUSE;
            inputs[0].Anonymous.mi.dwFlags = match btn {
                MouseButton::Left   => if is_down { MOUSEEVENTF_LEFTDOWN   } else { MOUSEEVENTF_LEFTUP   },
                MouseButton::Right  => if is_down { MOUSEEVENTF_RIGHTDOWN  } else { MOUSEEVENTF_RIGHTUP  },
                MouseButton::Middle => if is_down { MOUSEEVENTF_MIDDLEDOWN } else { MOUSEEVENTF_MIDDLEUP },
            };
            SendInput(&inputs, mem::size_of::<INPUT>() as i32);
        }
    }

    fn send_mouse_wheel(dy: i32) {
        unsafe {
            let mut inputs: [INPUT; 1] = mem::zeroed();
            inputs[0].r#type = INPUT_MOUSE;
            inputs[0].Anonymous.mi.dwFlags = MOUSEEVENTF_WHEEL;
            inputs[0].Anonymous.mi.mouseData = (dy * 120) as u32;
            SendInput(&inputs, mem::size_of::<INPUT>() as i32);
        }
    }

    // ── PostMessage モード ────────────────────────────────────────
    fn dispatch_postmessage(action: &InputAction, hwnd: HWND) {
        unsafe {
            match action {
                InputAction::KeyDown(vk) => {
                    let scan = MapVirtualKeyW(*vk as u32, MAPVK_VK_TO_VSC);
                    let lparam: isize = 1 | ((scan as isize) << 16);
                    let _ = PostMessageW(hwnd, WM_KEYDOWN, WPARAM(*vk as usize), LPARAM(lparam));
                }
                InputAction::KeyUp(vk) => {
                    let scan = MapVirtualKeyW(*vk as u32, MAPVK_VK_TO_VSC);
                    let lparam: isize = 1 | ((scan as isize) << 16) | (1 << 30) | (1 << 31);
                    let _ = PostMessageW(hwnd, WM_KEYUP, WPARAM(*vk as usize), LPARAM(lparam));
                }
                InputAction::MouseMove(x, y) => {
                    let lparam = Self::screen_to_client_lparam(*x, *y, hwnd);
                    let _ = PostMessageW(hwnd, WM_MOUSEMOVE, WPARAM(0), LPARAM(lparam));
                }
                InputAction::MouseDown(btn) => {
                    let (msg, wparam) = match btn {
                        MouseButton::Left   => (WM_LBUTTONDOWN, WPARAM(0x0001)),
                        MouseButton::Right  => (WM_RBUTTONDOWN, WPARAM(0x0002)),
                        MouseButton::Middle => (WM_MBUTTONDOWN, WPARAM(0x0010)),
                    };
                    let _ = PostMessageW(hwnd, msg, wparam, LPARAM(0));
                }
                InputAction::MouseUp(btn) => {
                    let (msg, wparam) = match btn {
                        MouseButton::Left   => (WM_LBUTTONUP,   WPARAM(0)),
                        MouseButton::Right  => (WM_RBUTTONUP,   WPARAM(0)),
                        MouseButton::Middle => (WM_MBUTTONUP,   WPARAM(0)),
                    };
                    let _ = PostMessageW(hwnd, msg, wparam, LPARAM(0));
                }
                InputAction::MouseWheel(_dx, dy) => {
                    let delta = (dy * 120) as u16 as usize;
                    let wparam = delta << 16;
                    let _ = PostMessageW(hwnd, WM_MOUSEWHEEL, WPARAM(wparam), LPARAM(0));
                }
                InputAction::Wait(ms) => {
                    thread::sleep(time::Duration::from_millis(*ms));
                }
            }
        }
    }

    /// スクリーン座標 → クライアント座標 → LPARAM(y<<16 | x)
    fn screen_to_client_lparam(screen_x: i32, screen_y: i32, hwnd: HWND) -> isize {
        unsafe {
            #[link(name = "user32")]
            extern "system" {
                fn ScreenToClient(hwnd: HWND, pt: *mut POINT) -> i32;
            }
            let mut pt = POINT { x: screen_x, y: screen_y };
            ScreenToClient(hwnd, &mut pt);
            let x = pt.x.clamp(0, 0xFFFF) as u16;
            let y = pt.y.clamp(0, 0xFFFF) as u16;
            ((y as usize) << 16 | x as usize) as isize
        }
    }
}

/// 可視ウィンドウ一覧取得
#[derive(Clone, Debug)]
pub struct WindowInfo {
    pub hwnd: HWND,
    pub title: String,
}

pub fn enumerate_windows() -> Vec<WindowInfo> {
    let mut list: Vec<WindowInfo> = Vec::new();
    let list_ptr = &mut list as *mut Vec<WindowInfo>;

    unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> BOOL {
        if IsWindowVisible(hwnd).as_bool() {
            let mut buf = [0u16; 256];
            let len = GetWindowTextW(hwnd, &mut buf);
            if len > 0 {
                let title = String::from_utf16_lossy(&buf[..len as usize]);
                let list = &mut *(lparam.0 as *mut Vec<WindowInfo>);
                list.push(WindowInfo { hwnd, title });
            }
        }
        BOOL(1)
    }

    unsafe {
        let _ = EnumWindows(Some(callback), LPARAM(list_ptr as isize));
    }
    list
}