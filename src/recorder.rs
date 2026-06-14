use crate::macro_data::{InputAction, MacroData, MouseButton};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::Foundation::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;
use std::collections::HashSet;

pub struct Recorder {
    pub is_recording: Arc<AtomicBool>,
    last_time: Instant,
    macro_data: MacroData,
    last_mouse_pos: (i32, i32),
    pressed_keys: HashSet<u32>,
}

impl Recorder {
    pub fn new() -> Self {
        Self {
            is_recording: Arc::new(AtomicBool::new(false)),
            last_time: Instant::now(),
            macro_data: MacroData::new("新規マクロ".to_string()),
            last_mouse_pos: (0, 0),
            pressed_keys: HashSet::new(),
        }
    }
    
    pub fn start_recording(&mut self) {
        self.is_recording.store(true, Ordering::SeqCst);
        self.last_time = Instant::now();
        self.macro_data = MacroData::new(self.macro_data.name.clone());
        self.last_mouse_pos = self.get_mouse_position();
        self.pressed_keys.clear();
        println!("録画を開始しました");
    }
    
    pub fn stop_recording(&mut self) {
        self.is_recording.store(false, Ordering::SeqCst);
        self.macro_data.calculate_duration();
        println!("録画を停止しました。アクション数: {}", self.macro_data.actions.len());
    }
    
    pub fn is_recording(&self) -> bool {
        self.is_recording.load(Ordering::SeqCst)
    }
    
    pub fn get_macro(&self) -> MacroData {
        self.macro_data.clone()
    }
    
    pub fn set_macro_name(&mut self, name: String) {
        self.macro_data.name = name;
    }
    
    fn get_mouse_position(&self) -> (i32, i32) {
        unsafe {
            let mut point = POINT::default();
            let _ = GetCursorPos(&mut point);
            (point.x, point.y)
        }
    }
    
    fn is_key_pressed(vk_code: u16) -> bool {
        unsafe {
            let state = GetAsyncKeyState(vk_code as i32);
            ((state as u16) & 0x8000) != 0
        }
    }
    
    pub fn update(&mut self, record_mouse: bool) {
        if !self.is_recording() {
            return;
        }
        
        // Mouse position
        if record_mouse {
            let current_pos = self.get_mouse_position();
            if current_pos != self.last_mouse_pos {
                let now = Instant::now();
                let elapsed = now.duration_since(self.last_time).as_millis() as u64;
                if elapsed > 0 {
                    self.macro_data.add_action(InputAction::Wait(elapsed.min(5000)));
                }
                self.last_time = now;
                self.macro_data.add_action(InputAction::MouseMove(current_pos.0, current_pos.1));
                self.last_mouse_pos = current_pos;
            }
        } else {
            self.last_mouse_pos = self.get_mouse_position();
        }
        
        // Mouse buttons
        self.check_mouse_button(VK_LBUTTON.0, MouseButton::Left);
        self.check_mouse_button(VK_RBUTTON.0, MouseButton::Right);
        self.check_mouse_button(VK_MBUTTON.0, MouseButton::Middle);
        
        // Keyboard
        let keys_to_check = vec![
            VK_A.0, VK_B.0, VK_C.0, VK_D.0, VK_E.0, VK_F.0, VK_G.0, VK_H.0, VK_I.0, VK_J.0,
            VK_K.0, VK_L.0, VK_M.0, VK_N.0, VK_O.0, VK_P.0, VK_Q.0, VK_R.0, VK_S.0, VK_T.0,
            VK_U.0, VK_V.0, VK_W.0, VK_X.0, VK_Y.0, VK_Z.0, VK_0.0, VK_1.0, VK_2.0, VK_3.0,
            VK_4.0, VK_5.0, VK_6.0, VK_7.0, VK_8.0, VK_9.0, VK_SPACE.0, VK_RETURN.0, VK_ESCAPE.0,
            VK_TAB.0, VK_BACK.0, VK_F1.0, VK_F2.0, VK_F3.0, VK_F4.0, VK_UP.0, VK_DOWN.0,
            VK_LEFT.0, VK_RIGHT.0, VK_SHIFT.0, VK_CONTROL.0, VK_MENU.0,
        ];
        
        for vk in keys_to_check {
            self.check_key(vk);
        }
    }
    
    fn check_key(&mut self, vk_code: u16) {
        let is_pressed = Self::is_key_pressed(vk_code);
        let was_pressed = self.pressed_keys.contains(&(vk_code as u32));
        
        if is_pressed && !was_pressed {
            let now = Instant::now();
            let elapsed = now.duration_since(self.last_time).as_millis() as u64;
            if elapsed > 0 {
                self.macro_data.add_action(InputAction::Wait(elapsed.min(5000)));
            }
            self.last_time = now;
            self.macro_data.add_action(InputAction::KeyDown(vk_code));
            self.pressed_keys.insert(vk_code as u32);
        } else if !is_pressed && was_pressed {
            let now = Instant::now();
            let elapsed = now.duration_since(self.last_time).as_millis() as u64;
            if elapsed > 0 {
                self.macro_data.add_action(InputAction::Wait(elapsed.min(5000)));
            }
            self.last_time = now;
            self.macro_data.add_action(InputAction::KeyUp(vk_code));
            self.pressed_keys.remove(&(vk_code as u32));
        }
    }
    
    fn check_mouse_button(&mut self, vk_code: u16, button: MouseButton) {
        let is_pressed = Self::is_key_pressed(vk_code);
        let key_id = 1000 + vk_code as u32;
        let was_pressed = self.pressed_keys.contains(&key_id);
        
        if is_pressed && !was_pressed {
            let now = Instant::now();
            let elapsed = now.duration_since(self.last_time).as_millis() as u64;
            if elapsed > 0 {
                self.macro_data.add_action(InputAction::Wait(elapsed.min(5000)));
            }
            self.last_time = now;
            self.macro_data.add_action(InputAction::MouseDown(button));
            self.pressed_keys.insert(key_id);
        } else if !is_pressed && was_pressed {
            let now = Instant::now();
            let elapsed = now.duration_since(self.last_time).as_millis() as u64;
            if elapsed > 0 {
                self.macro_data.add_action(InputAction::Wait(elapsed.min(5000)));
            }
            self.last_time = now;
            self.macro_data.add_action(InputAction::MouseUp(button));
            self.pressed_keys.remove(&key_id);
        }
    }
}
