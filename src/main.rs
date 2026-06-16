mod macro_data;
mod recorder;
mod player;

use macro_data::{InputAction, MacroData};
use recorder::Recorder;
use player::{Player, PlayMode, WindowInfo, enumerate_windows};
use windows::Win32::Foundation::HWND;
use eframe::egui;
use eframe::egui::{FontData, FontDefinitions, FontFamily};
use std::fs;
use std::thread;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, PartialEq, Eq)]
enum CaptureTarget {
    MouseBtnCoords,
    MouseMoveCoords,
}

const KEYS: &[(&str, u16)] = &[
    ("A", 0x41), ("B", 0x42), ("C", 0x43), ("D", 0x44), ("E", 0x45), ("F", 0x46),
    ("G", 0x47), ("H", 0x48), ("I", 0x49), ("J", 0x4A), ("K", 0x4B), ("L", 0x4C),
    ("M", 0x4D), ("N", 0x4E), ("O", 0x4F), ("P", 0x50), ("Q", 0x51), ("R", 0x52),
    ("S", 0x53), ("T", 0x54), ("U", 0x55), ("V", 0x56), ("W", 0x57), ("X", 0x58),
    ("Y", 0x59), ("Z", 0x5A),
    ("0", 0x30), ("1", 0x31), ("2", 0x32), ("3", 0x33), ("4", 0x34),
    ("5", 0x35), ("6", 0x36), ("7", 0x37), ("8", 0x38), ("9", 0x39),
    ("Space", 0x20), ("Enter", 0x0D), ("Escape", 0x1B), ("Tab", 0x09), ("Backspace", 0x08),
    ("Shift", 0x10), ("Ctrl", 0x11), ("Alt", 0x12),
    ("↑", 0x26), ("↓", 0x28), ("←", 0x25), ("→", 0x27),
    ("F1", 0x70), ("F2", 0x71), ("F3", 0x72), ("F4", 0x73), ("F5", 0x74), ("F6", 0x75),
    ("F7", 0x76), ("F8", 0x77), ("F9", 0x78), ("F10", 0x79), ("F11", 0x7A), ("F12", 0x7B),
];

struct MacroApp {
    recorder: Recorder,
    player: Player,
    current_macro: Option<MacroData>,
    current_path: Option<PathBuf>,
    macro_name: String,
    editor_text: String,
    play_mode: PlayMode,
    window_list: Vec<WindowInfo>,
    selected_window_idx: usize,  // 0 = フォアグラウンド
    repeat_count: u32,
    start_recording_requested: Arc<AtomicBool>,
    stop_requested: Arc<AtomicBool>,
    play_requested: Arc<AtomicBool>,
    status_message: String,
    
    // New UI state variables
    record_mouse_movement: bool,
    selected_key_index: usize,
    kbd_state: usize,
    kbd_wait_ms: u64,
    mouse_btn: usize,
    mouse_btn_state: usize,
    mouse_x: i32,
    mouse_y: i32,
    mouse_btn_wait_ms: u64,
    move_x: i32,
    move_y: i32,
    mouse_move_wait_ms: u64,
    wait_time_ms: u64,
    coordinate_capture_timer: Option<(std::time::Instant, CaptureTarget)>,
}

impl MacroApp {
    fn new() -> Self {
        let app = Self {
            recorder: Recorder::new(),
            player: Player::new(),
            current_macro: None,
            current_path: None,
            macro_name: "新規マクロ".to_string(),
            editor_text: String::new(),
            play_mode: PlayMode::SendInput,
            window_list: Vec::new(),
            selected_window_idx: 0,
            repeat_count: 1,
            start_recording_requested: Arc::new(AtomicBool::new(false)),
            stop_requested: Arc::new(AtomicBool::new(false)),
            play_requested: Arc::new(AtomicBool::new(false)),
            status_message: "準備完了".to_string(),
            record_mouse_movement: false,
            selected_key_index: 0,
            kbd_state: 0,
            kbd_wait_ms: 200,
            mouse_btn: 0,
            mouse_btn_state: 0,
            mouse_x: 0,
            mouse_y: 0,
            mouse_btn_wait_ms: 200,
            move_x: 0,
            move_y: 0,
            mouse_move_wait_ms: 200,
            wait_time_ms: 1000,
            coordinate_capture_timer: None,
        };

        Self::spawn_global_hotkey_listener(
            app.start_recording_requested.clone(),
            app.stop_requested.clone(),
            app.play_requested.clone(),
        );

        app
    }

    fn install_fonts(ctx: &egui::Context) {
        let mut fonts = FontDefinitions::default();
        // Meiryo is standard on Windows. For a truly portable app, you might want to bundle a font.
        if let Ok(font_data) = fs::read(r"C:\Windows\Fonts\meiryo.ttc") {
            fonts.font_data.insert(
                "meiryo".to_owned(),
                FontData::from_owned(font_data),
            );
        } else {
             // Fallback to default if Meiryo is not found
             return;
        }

        if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
            family.insert(0, "meiryo".to_owned());
        }
        if let Some(family) = fonts.families.get_mut(&FontFamily::Monospace) {
            family.insert(0, "meiryo".to_owned());
        }

        ctx.set_fonts(fonts);
    }

    fn spawn_global_hotkey_listener(start_recording_requested: Arc<AtomicBool>, stop_requested: Arc<AtomicBool>, play_requested: Arc<AtomicBool>) {
        thread::spawn(move || unsafe {
            let record_id = 1; // Alt+C = 録画開始
            let stop_id   = 2; // Alt+Z = 停止
            let play_id   = 3; // Alt+X = 再生

            let r1 = RegisterHotKey(None, record_id, HOT_KEY_MODIFIERS((MOD_ALT | MOD_NOREPEAT).0), VK_C.0 as u32);
            let r2 = RegisterHotKey(None, stop_id,   HOT_KEY_MODIFIERS((MOD_ALT | MOD_NOREPEAT).0), VK_Z.0 as u32);
            let r3 = RegisterHotKey(None, play_id,   HOT_KEY_MODIFIERS((MOD_ALT | MOD_NOREPEAT).0), VK_X.0 as u32);

            if r1.is_err() || r2.is_err() || r3.is_err() {
                let _ = UnregisterHotKey(None, record_id);
                let _ = UnregisterHotKey(None, stop_id);
                let _ = UnregisterHotKey(None, play_id);
                return;
            }

            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).into() {
                if msg.message == WM_HOTKEY {
                    match msg.wParam.0 as i32 {
                        x if x == record_id => {
                            start_recording_requested.store(true, Ordering::SeqCst);
                        }
                        x if x == stop_id => {
                            stop_requested.store(true, Ordering::SeqCst);
                        }
                        x if x == play_id => {
                            play_requested.store(true, Ordering::SeqCst);
                        }
                        _ => {}
                    }
                }
            }

            let _ = UnregisterHotKey(None, record_id);
            let _ = UnregisterHotKey(None, stop_id);
            let _ = UnregisterHotKey(None, play_id);
        });
    }

    fn actions_to_text(actions: &[InputAction]) -> String {
        let mut lines = Vec::new();
        for action in actions {
            let line = match action {
                InputAction::KeyDown(vk) => format!("KEYDOWN {}", vk),
                InputAction::KeyUp(vk) => format!("KEYUP {}", vk),
                InputAction::MouseMove(x, y) => format!("MOVE {} {}", x, y),
                InputAction::MouseDown(button) => format!("MOUSEDOWN {:?}", button),
                InputAction::MouseUp(button) => format!("MOUSEUP {:?}", button),
                InputAction::MouseWheel(dx, dy) => format!("WHEEL {} {}", dx, dy),
                InputAction::Wait(ms) => format!("WAIT {}", ms),
            };
            lines.push(line);
        }
        lines.join("\n")
    }

    fn parse_actions(text: &str) -> Result<Vec<InputAction>, String> {
        let mut actions = Vec::new();

        for (line_no, raw_line) in text.lines().enumerate() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }

            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.is_empty() {
                continue;
            }

            let command = parts[0].to_ascii_uppercase();
            match command.as_str() {
                "KEYDOWN" => {
                    if parts.len() != 2 {
                        return Err(format!("Line {}: KEYDOWN needs 1 argument", line_no + 1));
                    }
                    let vk = parts[1].parse::<u16>().map_err(|_| format!("Line {}: invalid key code", line_no + 1))?;
                    actions.push(InputAction::KeyDown(vk));
                }
                "KEYUP" => {
                    if parts.len() != 2 {
                        return Err(format!("Line {}: KEYUP needs 1 argument", line_no + 1));
                    }
                    let vk = parts[1].parse::<u16>().map_err(|_| format!("Line {}: invalid key code", line_no + 1))?;
                    actions.push(InputAction::KeyUp(vk));
                }
                "MOVE" => {
                    if parts.len() != 3 {
                        return Err(format!("Line {}: MOVE needs 2 arguments", line_no + 1));
                    }
                    let x = parts[1].parse::<i32>().map_err(|_| format!("Line {}: invalid x value", line_no + 1))?;
                    let y = parts[2].parse::<i32>().map_err(|_| format!("Line {}: invalid y value", line_no + 1))?;
                    actions.push(InputAction::MouseMove(x, y));
                }
                "MOUSEDOWN" => {
                    if parts.len() != 2 {
                        return Err(format!("Line {}: MOUSEDOWN needs 1 argument", line_no + 1));
                    }
                    let button = match parts[1].to_ascii_lowercase().as_str() {
                        "left" => macro_data::MouseButton::Left,
                        "right" => macro_data::MouseButton::Right,
                        "middle" => macro_data::MouseButton::Middle,
                        _ => return Err(format!("Line {}: invalid mouse button", line_no + 1)),
                    };
                    actions.push(InputAction::MouseDown(button));
                }
                "MOUSEUP" => {
                    if parts.len() != 2 {
                        return Err(format!("Line {}: MOUSEUP needs 1 argument", line_no + 1));
                    }
                    let button = match parts[1].to_ascii_lowercase().as_str() {
                        "left" => macro_data::MouseButton::Left,
                        "right" => macro_data::MouseButton::Right,
                        "middle" => macro_data::MouseButton::Middle,
                        _ => return Err(format!("Line {}: invalid mouse button", line_no + 1)),
                    };
                    actions.push(InputAction::MouseUp(button));
                }
                "WHEEL" => {
                    if parts.len() != 3 {
                        return Err(format!("Line {}: WHEEL needs 2 arguments", line_no + 1));
                    }
                    let dx = parts[1].parse::<i32>().map_err(|_| format!("Line {}: invalid wheel dx", line_no + 1))?;
                    let dy = parts[2].parse::<i32>().map_err(|_| format!("Line {}: invalid wheel dy", line_no + 1))?;
                    actions.push(InputAction::MouseWheel(dx, dy));
                }
                "WAIT" => {
                    if parts.len() != 2 {
                        return Err(format!("Line {}: WAIT needs 1 argument", line_no + 1));
                    }
                    let ms = parts[1].parse::<u64>().map_err(|_| format!("Line {}: invalid wait time", line_no + 1))?;
                    actions.push(InputAction::Wait(ms));
                }
                _ => {
                    return Err(format!("Line {}: unknown command '{}'", line_no + 1, parts[0]));
                }
            }
        }

        Ok(actions)
    }

    fn new_macro(&mut self) {
        self.current_macro = None;
        self.current_path = None;
        self.macro_name = "新規マクロ".to_string();
        self.editor_text.clear();
        self.status_message = "新規マクロを作成しました".to_string();
    }

    fn open_macro_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Macro File", &["mkr", "json"])
            .pick_file()
        {
            self.load_macro_from_file(path);
        }
    }

    fn load_macro_from_file(&mut self, path: PathBuf) {
        if let Ok(json) = fs::read_to_string(&path) {
            if let Ok(macro_data) = serde_json::from_str::<MacroData>(&json) {
                self.current_macro = Some(macro_data.clone());
                self.current_path = Some(path.clone());
                self.macro_name = macro_data.name.clone();
                self.editor_text = Self::actions_to_text(&macro_data.actions);
                self.status_message = format!("マクロ '{}' を読み込みました", macro_data.name);
            } else {
                self.status_message = "ファイルの解析に失敗しました".to_string();
            }
        } else {
            self.status_message = "ファイルの読み込みに失敗しました".to_string();
        }
    }

    fn save_macro_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Macro File", &["mkr"])
            .set_file_name(&format!("{}.mkr", self.macro_name))
            .save_file()
        {
            self.save_macro_at_path(path);
        }
    }

    fn save_macro_at_path(&mut self, path: PathBuf) {
        match Self::parse_actions(&self.editor_text) {
            Ok(actions) => {
                let mut macro_data = self.current_macro.clone().unwrap_or_else(|| MacroData::new(self.macro_name.clone()));
                macro_data.name = self.macro_name.clone();
                macro_data.actions = actions;
                macro_data.calculate_duration();

                if let Ok(json) = serde_json::to_string_pretty(&macro_data) {
                    if fs::write(&path, json).is_ok() {
                        self.current_macro = Some(macro_data);
                        self.current_path = Some(path);
                        self.status_message = "保存しました".to_string();
                    } else {
                        self.status_message = "ファイルの書き込みに失敗しました".to_string();
                    }
                }
            }
            Err(err) => {
                self.status_message = err;
            }
        }
    }

    fn save_current_macro(&mut self) {
        if let Some(path) = self.current_path.clone() {
            self.save_macro_at_path(path);
        } else {
            self.save_macro_dialog();
        }
    }

    fn play_current_macro(&mut self) {
        match Self::parse_actions(&self.editor_text) {
            Ok(actions) => {
                let mut macro_to_play = self.current_macro.clone().unwrap_or_else(|| MacroData::new(self.macro_name.clone()));
                macro_to_play.name = self.macro_name.clone();
                macro_to_play.actions = actions;
                macro_to_play.calculate_duration();

                // PostMessageモード時の対象ウィンドウ
                let target_hwnd: Option<HWND> = if self.play_mode == PlayMode::PostMessage {
                    if self.selected_window_idx == 0 {
                        None // フォアグラウンドウィンドウ
                    } else {
                        self.window_list.get(self.selected_window_idx - 1).map(|w| w.hwnd)
                    }
                } else {
                    None
                };

                let mode_label = match self.play_mode {
                    PlayMode::SendInput   => "通常",
                    PlayMode::PostMessage => "ウィンドウ送信",
                };
                self.status_message = format!("再生中 [{}]: {}", mode_label, macro_to_play.name);
                self.player.clear_stop();
                let repeat_count = self.repeat_count;
                let mode = self.play_mode;
                let mut player = self.player.clone();
                thread::spawn(move || {
                    player.play(&macro_to_play, repeat_count, mode, target_hwnd);
                });
            }
            Err(err) => {
                self.status_message = format!("解析エラー: {}", err);
            }
        }
    }

    fn request_stop_all(&mut self) {
        self.player.request_stop();
    }

    fn toggle_recording(&mut self) {
        if self.recorder.is_recording() {
            self.recorder.stop_recording();
            let macro_data = self.recorder.get_macro();
            if !macro_data.actions.is_empty() {
                self.current_macro = Some(macro_data.clone());
                self.macro_name = macro_data.name.clone();
                self.editor_text = Self::actions_to_text(&macro_data.actions);
                self.status_message = "録画を停止しました。編集して保存してください。".to_string();
            } else {
                self.status_message = "録画を停止しました (空のマクロ)".to_string();
            }
        } else {
            self.recorder.start_recording();
            self.status_message = "録画中... (F1 または Alt+Z で停止)".to_string();
        }
    }

    fn insert_editor_text(&mut self, text: &str) {
        if !self.editor_text.is_empty() && !self.editor_text.ends_with('\n') {
            self.editor_text.push('\n');
        }
        self.editor_text.push_str(text);
        
        if let Ok(actions) = Self::parse_actions(&self.editor_text) {
            let mut macro_data = self.current_macro.clone().unwrap_or_else(|| MacroData::new(self.macro_name.clone()));
            macro_data.name = self.macro_name.clone();
            macro_data.actions = actions;
            macro_data.calculate_duration();
            self.current_macro = Some(macro_data);
        }
    }
}

impl eframe::App for MacroApp {
    fn persist_egui_memory(&self) -> bool {
        false
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Handle delayed coordinate capture
        if let Some((start_time, target)) = self.coordinate_capture_timer {
            let elapsed = start_time.elapsed().as_millis();
            if elapsed >= 2000 {
                unsafe {
                    let mut point = windows::Win32::Foundation::POINT::default();
                    let _ = GetCursorPos(&mut point);
                    match target {
                        CaptureTarget::MouseBtnCoords => {
                            self.mouse_x = point.x;
                            self.mouse_y = point.y;
                        }
                        CaptureTarget::MouseMoveCoords => {
                            self.move_x = point.x;
                            self.move_y = point.y;
                        }
                    }
                }
                self.status_message = "座標を取得しました。".to_string();
                self.coordinate_capture_timer = None;
            } else {
                let remaining = 2.0 - (elapsed as f32 / 1000.0);
                self.status_message = format!("{:.1}秒後に座標を取得します。目的の場所に移動してください...", remaining);
            }
        }

        // Dynamically update window title
        let window_title = if let Some(path) = &self.current_path {
            let filename = path.file_name().and_then(|s| s.to_str()).unwrap_or("Unknown");
            format!("マクロ録画・再生アプリ Ver.1.0.2.0 - {}", filename)
        } else {
            "マクロ録画・再生アプリ Ver.1.0.2.0".to_string()
        };
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(window_title));

        // Global hotkey check (keyboard events mapped to window)
        // Alt+C = 録画開始（再生中は無効）
        if self.start_recording_requested.swap(false, Ordering::SeqCst) {
            if !self.player.is_playing() && !self.recorder.is_recording() {
                self.toggle_recording();
            }
        }

        // Alt+X = 再生（録画中は無効）
        if self.play_requested.swap(false, Ordering::SeqCst) {
            if !self.recorder.is_recording() {
                self.play_current_macro();
            }
        }

        // Alt+Z = 停止（録画・再生どちらも停止）
        if self.stop_requested.swap(false, Ordering::SeqCst) {
            if self.recorder.is_recording() {
                self.toggle_recording();
                self.status_message = "録画を停止しました".to_string();
            } else if self.player.is_playing() {
                self.request_stop_all();
                self.status_message = "再生を停止しました".to_string();
            }
        }

        if self.recorder.is_recording() {
            self.recorder.update(self.record_mouse_movement);
        }

        // Top Toolbar panel
        egui::TopBottomPanel::top("top_toolbar").show(ctx, |ui| {
            ui.add_space(2.0);
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    if ui.button("📄 新規").on_hover_text("新規マクロ作成").clicked() {
                        self.new_macro();
                    }
                    if ui.button("📁 開く").on_hover_text("マクロファイルを開く").clicked() {
                        self.open_macro_dialog();
                    }
                    if ui.button("💾 保存").on_hover_text("マクロを保存").clicked() {
                        self.save_current_macro();
                    }
                    if ui.button("💾✍ 別名").on_hover_text("名前を付けて保存").clicked() {
                        self.save_macro_dialog();
                    }

                    ui.separator();

                    let is_recording = self.recorder.is_recording();
                    let is_playing = self.player.is_playing();

                    let play_btn_label = if is_playing { "▶ 再生中" } else { "▶ 再生" };
                    let play_btn = ui.add_enabled(
                        !is_recording,
                        egui::Button::new(play_btn_label),
                    );
                    if play_btn.on_hover_text(if is_recording {
                        "録画中は再生できません"
                    } else {
                        "マクロの再生 (Alt+X)"
                    }).clicked() {
                        self.play_current_macro();
                    }

                    let record_btn_label = if is_recording { "🔴 録画停止" } else { "🔴 録画" };
                    let record_btn = ui.add_enabled(
                        !is_playing,
                        egui::Button::new(record_btn_label),
                    );
                    if record_btn.on_hover_text(if is_playing {
                        "再生中は録画できません"
                    } else {
                        "マクロの録画 (Alt+C)"
                    }).clicked() {
                        self.toggle_recording();
                    }

                    if ui.button("⏹ 停止").on_hover_text("再生・録画の停止 (Alt+Z)").clicked() {
                        self.request_stop_all();
                        if self.recorder.is_recording() {
                            self.toggle_recording();
                        }
                        self.status_message = "停止しました".to_string();
                    }

                    ui.separator();

                    ui.label("実行回数:");
                    ui.add(
                        egui::DragValue::new(&mut self.repeat_count)
                            .clamp_range(0..=9999)
                            .speed(1),
                    );

                    ui.separator();

                    ui.label("マウスの記録:");
                    egui::ComboBox::from_id_source("record_mouse_combobox")
                        .selected_text(if self.record_mouse_movement { "ON" } else { "OFF" })
                        .width(80.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.record_mouse_movement, false, "OFF");
                            ui.selectable_value(&mut self.record_mouse_movement, true, "ON");
                        });
                });

                ui.horizontal(|ui| {
                    ui.label("再生モード:");
                    egui::ComboBox::from_id_source("play_mode_select")
                        .selected_text(self.play_mode.label())
                        .width(220.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.play_mode, PlayMode::SendInput,
                                PlayMode::SendInput.label());
                            ui.selectable_value(&mut self.play_mode, PlayMode::PostMessage,
                                PlayMode::PostMessage.label());
                        });

                    // PostMessageモード時のみウィンドウ選択を表示
                    if self.play_mode == PlayMode::PostMessage {
                        ui.separator();

                        if ui.button("🔄 更新").on_hover_text("ウィンドウ一覧を再取得").clicked() {
                            self.window_list = enumerate_windows();
                            self.selected_window_idx = 0;
                        }

                        let selected_label = if self.selected_window_idx == 0 {
                            "フォアグラウンド".to_string()
                        } else {
                            self.window_list
                                .get(self.selected_window_idx - 1)
                                .map(|w| {
                                    let t = &w.title;
                                    if t.chars().count() > 30 {
                                        format!("{}…", t.chars().take(30).collect::<String>())
                                    } else {
                                        t.clone()
                                    }
                                })
                                .unwrap_or_else(|| "フォアグラウンド".to_string())
                        };

                        ui.label("対象ウィンドウ:");
                        egui::ComboBox::from_id_source("window_select")
                            .selected_text(selected_label)
                            .width(200.0)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut self.selected_window_idx, 0, "フォアグラウンド（自動）");
                                for (i, w) in self.window_list.iter().enumerate() {
                                    let label = if w.title.chars().count() > 40 {
                                        format!("{}…", w.title.chars().take(40).collect::<String>())
                                    } else {
                                        w.title.clone()
                                    };
                                    ui.selectable_value(&mut self.selected_window_idx, i + 1, label);
                                }
                            });
                    }
                });
            });
            ui.add_space(2.0);
        });

        // Bottom Status bar panel
        egui::TopBottomPanel::bottom("bottom_status_bar").show(ctx, |ui| {
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                let mut status_lbl = format!("状態: {}", self.status_message);
                if let Some(macro_data) = &self.current_macro {
                    status_lbl.push_str(&format!(" | アクション数: {} | 推定時間: {}ms", macro_data.actions.len(), macro_data.duration_ms));
                }
                ui.label(status_lbl);
            });
            ui.add_space(2.0);
        });

        // Right Side Panel (for settings/insertion groups)
        egui::SidePanel::right("right_panel")
            .resizable(false)
            .default_width(290.0)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false; 2])
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(280.0);
                            
                            // 1. キーボード (KBD)
                            egui::Frame::group(ui.style()).show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.label(egui::RichText::new("キーボード (KBD)").strong());
                                ui.add_space(2.0);
                                
                                ui.horizontal(|ui| {
                                    ui.label("キー");
                                    let current_key_label = KEYS[self.selected_key_index].0;
                                    egui::ComboBox::from_id_source("kbd_key_select")
                                        .selected_text(current_key_label)
                                        .show_ui(ui, |ui| {
                                            for (idx, (key_name, _)) in KEYS.iter().enumerate() {
                                                ui.selectable_value(&mut self.selected_key_index, idx, *key_name);
                                            }
                                        });
                                });
                                ui.add_space(2.0);
                                ui.horizontal(|ui| {
                                    ui.label("状態");
                                    egui::ComboBox::from_id_source("kbd_state_select")
                                        .selected_text(match self.kbd_state {
                                            0 => "CLICK",
                                            1 => "DOWN",
                                            2 => "UP",
                                            _ => "CLICK",
                                        })
                                        .show_ui(ui, |ui| {
                                            ui.selectable_value(&mut self.kbd_state, 0, "CLICK");
                                            ui.selectable_value(&mut self.kbd_state, 1, "DOWN");
                                            ui.selectable_value(&mut self.kbd_state, 2, "UP");
                                        });
                                });
                                ui.add_space(2.0);
                                
                                ui.horizontal(|ui| {
                                    ui.label("ウェイト");
                                    ui.add(
                                        egui::DragValue::new(&mut self.kbd_wait_ms)
                                            .clamp_range(0..=60000)
                                            .speed(10),
                                    );
                                    ui.label("ms");
                                    
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui.button("挿入").clicked() {
                                            let vk = KEYS[self.selected_key_index].1;
                                            let mut to_insert = String::new();
                                            match self.kbd_state {
                                                0 => { // CLICK
                                                    to_insert.push_str(&format!("KEYDOWN {}\n", vk));
                                                    to_insert.push_str(&format!("WAIT {}\n", self.kbd_wait_ms));
                                                    to_insert.push_str(&format!("KEYUP {}\n", vk));
                                                    to_insert.push_str(&format!("WAIT {}", self.kbd_wait_ms));
                                                }
                                                1 => { // DOWN
                                                    to_insert.push_str(&format!("KEYDOWN {}\n", vk));
                                                    to_insert.push_str(&format!("WAIT {}", self.kbd_wait_ms));
                                                }
                                                2 => { // UP
                                                    to_insert.push_str(&format!("KEYUP {}\n", vk));
                                                    to_insert.push_str(&format!("WAIT {}", self.kbd_wait_ms));
                                                }
                                                _ => {}
                                            }
                                            self.insert_editor_text(&to_insert);
                                        }
                                    });
                                });
                            });

                            ui.add_space(4.0);

                            // 2. マウスボタン (MUS)
                            egui::Frame::group(ui.style()).show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.label(egui::RichText::new("マウスボタン (MUS)").strong());
                                ui.add_space(2.0);
                                
                                ui.horizontal(|ui| {
                                    ui.label("ボタン");
                                    egui::ComboBox::from_id_source("mouse_btn_select")
                                        .selected_text(match self.mouse_btn {
                                            0 => "LEFT",
                                            1 => "RIGHT",
                                            2 => "MIDDLE",
                                            _ => "LEFT",
                                        })
                                        .show_ui(ui, |ui| {
                                            ui.selectable_value(&mut self.mouse_btn, 0, "LEFT");
                                            ui.selectable_value(&mut self.mouse_btn, 1, "RIGHT");
                                            ui.selectable_value(&mut self.mouse_btn, 2, "MIDDLE");
                                        });
                                });
                                ui.add_space(2.0);
                                ui.horizontal(|ui| {
                                    ui.label("状態");
                                    egui::ComboBox::from_id_source("mouse_btn_state_select")
                                        .selected_text(match self.mouse_btn_state {
                                            0 => "CLICK",
                                            1 => "DOWN",
                                            2 => "UP",
                                            _ => "CLICK",
                                        })
                                        .show_ui(ui, |ui| {
                                            ui.selectable_value(&mut self.mouse_btn_state, 0, "CLICK");
                                            ui.selectable_value(&mut self.mouse_btn_state, 1, "DOWN");
                                            ui.selectable_value(&mut self.mouse_btn_state, 2, "UP");
                                        });
                                });
                                ui.add_space(2.0);
                                
                                ui.horizontal(|ui| {
                                    ui.label("座標");
                                    ui.add(
                                        egui::DragValue::new(&mut self.mouse_x)
                                            .clamp_range(0..=9999)
                                            .speed(1),
                                    );
                                    ui.add(
                                        egui::DragValue::new(&mut self.mouse_y)
                                            .clamp_range(0..=9999)
                                            .speed(1),
                                    );
                                    
                                    if ui.button("...").on_hover_text("2秒後に現在位置の座標を取得します").clicked() {
                                        self.coordinate_capture_timer = Some((
                                            std::time::Instant::now(),
                                            CaptureTarget::MouseBtnCoords,
                                        ));
                                    }
                                });
                                ui.add_space(2.0);
                                
                                ui.horizontal(|ui| {
                                    ui.label("ウェイト");
                                    ui.add(
                                        egui::DragValue::new(&mut self.mouse_btn_wait_ms)
                                            .clamp_range(0..=60000)
                                            .speed(10),
                                    );
                                    ui.label("ms");
                                    
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui.button("挿入").clicked() {
                                            let btn_str = match self.mouse_btn {
                                                0 => "left",
                                                1 => "right",
                                                2 => "middle",
                                                _ => "left",
                                            };
                                            let mut to_insert = format!("MOVE {} {}\n", self.mouse_x, self.mouse_y);
                                            match self.mouse_btn_state {
                                                0 => { // CLICK
                                                    to_insert.push_str(&format!("MOUSEDOWN {}\n", btn_str));
                                                    to_insert.push_str(&format!("WAIT {}\n", self.mouse_btn_wait_ms));
                                                    to_insert.push_str(&format!("MOUSEUP {}\n", btn_str));
                                                    to_insert.push_str(&format!("WAIT {}", self.mouse_btn_wait_ms));
                                                }
                                                1 => { // DOWN
                                                    to_insert.push_str(&format!("MOUSEDOWN {}\n", btn_str));
                                                    to_insert.push_str(&format!("WAIT {}", self.mouse_btn_wait_ms));
                                                }
                                                2 => { // UP
                                                    to_insert.push_str(&format!("MOUSEUP {}\n", btn_str));
                                                    to_insert.push_str(&format!("WAIT {}", self.mouse_btn_wait_ms));
                                                }
                                                _ => {}
                                            }
                                            self.insert_editor_text(&to_insert);
                                        }
                                    });
                                });
                            });

                            ui.add_space(4.0);

                            // 3. マウス移動 (MMV)
                            egui::Frame::group(ui.style()).show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.label(egui::RichText::new("マウス移動 (MMV)").strong());
                                ui.add_space(2.0);
                                
                                ui.horizontal(|ui| {
                                    ui.label("座標");
                                    ui.add(
                                        egui::DragValue::new(&mut self.move_x)
                                            .clamp_range(0..=9999)
                                            .speed(1),
                                    );
                                    ui.add(
                                        egui::DragValue::new(&mut self.move_y)
                                            .clamp_range(0..=9999)
                                            .speed(1),
                                    );
                                    
                                    if ui.button("...").on_hover_text("2秒後に現在位置の座標を取得します").clicked() {
                                        self.coordinate_capture_timer = Some((
                                            std::time::Instant::now(),
                                            CaptureTarget::MouseMoveCoords,
                                        ));
                                    }
                                });
                                ui.add_space(2.0);
                                
                                ui.horizontal(|ui| {
                                    ui.label("ウェイト");
                                    ui.add(
                                        egui::DragValue::new(&mut self.mouse_move_wait_ms)
                                            .clamp_range(0..=60000)
                                            .speed(10),
                                    );
                                    ui.label("ms");
                                    
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui.button("挿入").clicked() {
                                            let to_insert = format!("MOVE {} {}\nWAIT {}", self.move_x, self.move_y, self.mouse_move_wait_ms);
                                            self.insert_editor_text(&to_insert);
                                        }
                                    });
                                });
                            });

                            ui.add_space(4.0);

                            // 4. 待機 (WAIT)
                            egui::Frame::group(ui.style()).show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.label(egui::RichText::new("待機 (WAIT)").strong());
                                ui.add_space(2.0);
                                
                                ui.horizontal(|ui| {
                                    ui.label("ウェイト");
                                    ui.add(
                                        egui::DragValue::new(&mut self.wait_time_ms)
                                            .clamp_range(0..=60000)
                                            .speed(10),
                                    );
                                    ui.label("ms");
                                    
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui.button("挿入").clicked() {
                                            let to_insert = format!("WAIT {}", self.wait_time_ms);
                                            self.insert_editor_text(&to_insert);
                                        }
                                    });
                                });
                            });
                        });
                    });
            });

        // Central Panel (fills the remaining space on the left)
        egui::CentralPanel::default().show(ctx, |ui| {
            let available_size = ui.available_size();
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .max_height(available_size.y)
                .show(ui, |ui| {
                    ui.add_sized(
                        available_size,
                        egui::TextEdit::multiline(&mut self.editor_text)
                            .font(egui::FontId::monospace(14.0))
                            .lock_focus(true)
                            .desired_width(available_size.x),
                    );
                });
        });

        ctx.request_repaint();
    }
}

fn main() {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([815.0, 562.0])
            .with_title("マクロ録画・再生アプリ Ver.1.0.2.0"),
        ..Default::default()
    };

    eframe::run_native(
        "マクロ録画・再生アプリ_v4",
        options,
        Box::new(|cc| {
            MacroApp::install_fonts(&cc.egui_ctx);
            Box::new(MacroApp::new())
        }),
    ).unwrap();
}