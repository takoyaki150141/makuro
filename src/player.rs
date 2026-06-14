use crate::macro_data::{InputAction, MacroData, MouseButton};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::{thread, time, mem};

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
    
    pub fn play(&mut self, macro_data: &MacroData, repeat_count: u32) {
        self.is_playing.store(true, Ordering::SeqCst);
        self.clear_stop();
        println!("再生を開始しました: {}", macro_data.name);

        let unlimited = repeat_count == 0;
        let total_rounds = if unlimited { u32::MAX } else { repeat_count.max(1) };

        for _ in 0..total_rounds {
            if self.stop_requested.load(Ordering::SeqCst) {
                break;
            }

            for action in &macro_data.actions {
                if self.stop_requested.load(Ordering::SeqCst) {
                    break;
                }

                match action {
                    InputAction::KeyDown(vk) => {
                        Self::send_key(*vk, true);
                        thread::sleep(time::Duration::from_millis(5));
                    }
                    InputAction::KeyUp(vk) => {
                        Self::send_key(*vk, false);
                        thread::sleep(time::Duration::from_millis(5));
                    }
                    InputAction::MouseMove(x, y) => {
                        Self::send_mouse_move(*x, *y);
                    }
                    InputAction::MouseDown(btn) => {
                        Self::send_mouse_button(*btn, true);
                    }
                    InputAction::MouseUp(btn) => {
                        Self::send_mouse_button(*btn, false);
                    }
                    InputAction::MouseWheel(_dx, dy) => {
                        Self::send_mouse_wheel(*dy);
                    }
                    InputAction::Wait(ms) => {
                        thread::sleep(time::Duration::from_millis(*ms));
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
        println!("再生を停止しました");
    }
    
    fn send_key(vk_code: u16, is_down: bool) {
        unsafe {
            let mut inputs: [INPUT; 1] = mem::zeroed();
            inputs[0].r#type = INPUT_KEYBOARD;
            inputs[0].Anonymous.ki.wVk = VIRTUAL_KEY(vk_code);
            inputs[0].Anonymous.ki.dwFlags = if is_down {
                KEYBD_EVENT_FLAGS(0)
            } else {
                KEYEVENTF_KEYUP
            };
            
            SendInput(&inputs, mem::size_of::<INPUT>() as i32);
        }
    }
    
    fn send_mouse_move(x: i32, y: i32) {
        unsafe {
            let screen_width = GetSystemMetrics(SM_CXSCREEN).max(1);
            let screen_height = GetSystemMetrics(SM_CYSCREEN).max(1);
            let abs_x = ((x.max(0) * 65535) / (screen_width - 1).max(1)).clamp(0, 65535);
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
            
            let flag = match btn {
                MouseButton::Left => {
                    if is_down { MOUSEEVENTF_LEFTDOWN } else { MOUSEEVENTF_LEFTUP }
                }
                MouseButton::Right => {
                    if is_down { MOUSEEVENTF_RIGHTDOWN } else { MOUSEEVENTF_RIGHTUP }
                }
                MouseButton::Middle => {
                    if is_down { MOUSEEVENTF_MIDDLEDOWN } else { MOUSEEVENTF_MIDDLEUP }
                }
            };
            inputs[0].Anonymous.mi.dwFlags = flag;
            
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
}
