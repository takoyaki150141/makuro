mod macro_data;
mod recorder;
mod player;

use macro_data::{InputAction, MacroData};
use recorder::Recorder;
use player::Player;
use eframe::egui;
use eframe::egui::{FontData, FontDefinitions, FontFamily};
use std::fs;
use directories::ProjectDirs;
use std::thread;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

struct MacroApp {
    recorder: Recorder,
    player: Player,
    macros: Vec<MacroData>,
    selected_macro: Option<usize>,
    macro_name: String,
    editor_text: String,
    repeat_count: u32,
    start_recording_requested: Arc<AtomicBool>,
    stop_requested: Arc<AtomicBool>,
    status_message: String,
}

impl MacroApp {
    fn new() -> Self {
        let mut app = Self {
            recorder: Recorder::new(),
            player: Player::new(),
            macros: Vec::new(),
            selected_macro: None,
            macro_name: "新規マクロ".to_string(),
            editor_text: String::new(),
            repeat_count: 1,
            start_recording_requested: Arc::new(AtomicBool::new(false)),
            stop_requested: Arc::new(AtomicBool::new(false)),
            status_message: "準備完了".to_string(),
        };

        app.load_macros();
        Self::spawn_global_hotkey_listener(
            app.start_recording_requested.clone(),
            app.stop_requested.clone(),
        );

        app
    }

    fn install_fonts(ctx: &egui::Context) {
        let mut fonts = FontDefinitions::default();
        fonts.font_data.insert(
            "meiryo".to_owned(),
            FontData::from_static(include_bytes!(r"C:\Windows\Fonts\meiryo.ttc")),
        );

        if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
            family.insert(0, "meiryo".to_owned());
        }
        if let Some(family) = fonts.families.get_mut(&FontFamily::Monospace) {
            family.insert(0, "meiryo".to_owned());
        }

        ctx.set_fonts(fonts);
    }

    fn spawn_global_hotkey_listener(start_requested: Arc<AtomicBool>, stop_requested: Arc<AtomicBool>) {
        thread::spawn(move || unsafe {
            let start_id = 1;
            let stop_id = 2;
            let start_registered = RegisterHotKey(
                None,
                start_id,
                HOT_KEY_MODIFIERS((MOD_ALT | MOD_NOREPEAT).0),
                VK_X.0 as u32,
            );
            let stop_registered = RegisterHotKey(
                None,
                stop_id,
                HOT_KEY_MODIFIERS((MOD_ALT | MOD_NOREPEAT).0),
                VK_Z.0 as u32,
            );
            if start_registered.is_err() || stop_registered.is_err() {
                let _ = UnregisterHotKey(None, start_id);
                let _ = UnregisterHotKey(None, stop_id);
                return;
            }

            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).into() {
                if msg.message == WM_HOTKEY {
                    match msg.wParam.0 as i32 {
                        x if x == start_id => {
                            start_requested.store(true, Ordering::SeqCst);
                        }
                        x if x == stop_id => {
                            stop_requested.store(true, Ordering::SeqCst);
                        }
                        _ => {}
                    }
                }
            }

            let _ = UnregisterHotKey(None, start_id);
            let _ = UnregisterHotKey(None, stop_id);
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

    fn load_editor_from_selection(&mut self) {
        if let Some(index) = self.selected_macro {
            if let Some(macro_data) = self.macros.get(index) {
                self.macro_name = macro_data.name.clone();
                self.editor_text = Self::actions_to_text(&macro_data.actions);
            }
        } else {
            self.editor_text.clear();
            if self.macro_name.trim().is_empty() {
                self.macro_name = "New Macro".to_string();
            }
        }
    }

    fn select_macro(&mut self, index: usize) {
        self.selected_macro = Some(index);
        self.load_editor_from_selection();
    }

    fn new_macro(&mut self) {
        self.selected_macro = None;
        self.macro_name = "New Macro".to_string();
        self.editor_text.clear();
        self.status_message = "新規マクロを作成しました".to_string();
    }

    fn macro_file_path(proj_dirs: &ProjectDirs, macro_name: &str, ext: &str) -> PathBuf {
        let safe_name = macro_name.replace(|c: char| !c.is_alphanumeric() && c != '_', "_");
        proj_dirs.data_dir().join(format!("{}.{}", safe_name, ext))
    }

    fn save_macro(&mut self, macro_data: MacroData, previous_name: Option<String>) {
        if let Some(proj_dirs) = ProjectDirs::from("com", "macro_recorder", "MacroRecorder") {
            let data_dir = proj_dirs.data_dir();
            let _ = fs::create_dir_all(data_dir);

            if let Some(old_name) = previous_name {
                if old_name != macro_data.name {
                    let old_mkr = Self::macro_file_path(&proj_dirs, &old_name, "mkr");
                    let old_json = Self::macro_file_path(&proj_dirs, &old_name, "json");
                    let _ = fs::remove_file(old_mkr);
                    let _ = fs::remove_file(old_json);
                }
            }

            let file_path = Self::macro_file_path(&proj_dirs, &macro_data.name, "mkr");
            if let Ok(json) = serde_json::to_string_pretty(&macro_data) {
                let _ = fs::write(file_path, json);
                self.status_message = format!("マクロ '{}' を .mkr で保存しました", macro_data.name);
                self.load_macros();
            }
        }
    }

    fn load_macros(&mut self) {
        self.macros.clear();

        if let Some(proj_dirs) = ProjectDirs::from("com", "macro_recorder", "MacroRecorder") {
            let data_dir = proj_dirs.data_dir();
            if data_dir.exists() {
                if let Ok(entries) = fs::read_dir(data_dir) {
                    for entry in entries.flatten() {
                        let path = entry.path();
                        let ext = path.extension().and_then(|s| s.to_str());
                        if ext == Some("mkr") || ext == Some("json") {
                            if let Ok(json) = fs::read_to_string(&path) {
                                if let Ok(macro_data) = serde_json::from_str::<MacroData>(&json) {
                                    self.macros.push(macro_data);
                                }
                            }
                        }
                    }
                }
            }
        }

        self.macros.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    }

    fn delete_macro(&mut self, index: usize) {
        if let Some(macro_data) = self.macros.get(index) {
            if let Some(proj_dirs) = ProjectDirs::from("com", "macro_recorder", "MacroRecorder") {
                let safe_name = macro_data.name.replace(|c: char| !c.is_alphanumeric() && c != '_', "_");
                let _ = fs::remove_file(proj_dirs.data_dir().join(format!("{}.mkr", safe_name)));
                let _ = fs::remove_file(proj_dirs.data_dir().join(format!("{}.json", safe_name)));
                self.status_message = format!("マクロ '{}' を削除しました", macro_data.name);
                self.load_macros();
                self.selected_macro = None;
                self.editor_text.clear();
                self.macro_name = "新規マクロ".to_string();
            }
        }
    }

    fn save_selected_macro(&mut self) {
        let macro_name = self.macro_name.trim().to_string();
        let macro_name = if macro_name.is_empty() {
            "新規マクロ".to_string()
        } else {
            macro_name
        };

        match Self::parse_actions(&self.editor_text) {
            Ok(actions) => {
                let previous_name = self.selected_macro.and_then(|index| self.macros.get(index).map(|m| m.name.clone()));
                let mut macro_data = if let Some(index) = self.selected_macro {
                    self.macros.get(index).cloned().unwrap_or_else(|| MacroData::new(macro_name.clone()))
                } else {
                    MacroData::new(macro_name.clone())
                };

                macro_data.name = macro_name.clone();
                macro_data.actions = actions;
                macro_data.calculate_duration();
                self.save_macro(macro_data, previous_name);
            }
            Err(err) => {
                self.status_message = err;
            }
        }
    }

    fn reload_selected_macro(&mut self) {
        if let Some(index) = self.selected_macro {
            if let Some(macro_data) = self.macros.get(index) {
                self.macro_name = macro_data.name.clone();
                self.editor_text = Self::actions_to_text(&macro_data.actions);
                self.status_message = format!("マクロ '{}' を開きました", macro_data.name);
            }
        }
    }

    fn play_selected_macro(&mut self) {
        if let Some(index) = self.selected_macro {
            if let Some(macro_data) = self.macros.get(index) {
                let mut macro_to_play = macro_data.clone();
                if let Ok(actions) = Self::parse_actions(&self.editor_text) {
                    macro_to_play.actions = actions;
                    macro_to_play.calculate_duration();
                }
                self.status_message = format!("再生中: {}", macro_to_play.name);
                self.player.clear_stop();
                let repeat_count = self.repeat_count;
                let mut player = self.player.clone();
                thread::spawn(move || {
                    player.play(&macro_to_play, repeat_count);
                });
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
                self.save_macro(macro_data, None);
            }
            self.status_message = "録画を停止しました".to_string();
        } else {
            self.recorder.start_recording();
            self.status_message = "録画中... (F1 で停止)".to_string();
        }
    }
}

impl eframe::App for MacroApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::TopBottomPanel::bottom("shortcuts_footer").show(ctx, |ui| {
            ui.separator();
            ui.label("ショートカット: F1 = 録画開始/停止, F2 = 再生, Alt+X = 録画開始, Alt+Z = 停止");
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            if self.start_recording_requested.swap(false, Ordering::SeqCst) && !self.recorder.is_recording() {
                self.toggle_recording();
            }

            if self.stop_requested.swap(false, Ordering::SeqCst) {
                if self.recorder.is_recording() {
                    self.toggle_recording();
                    self.request_stop_all();
                    self.status_message = "録画を停止しました".to_string();
                } else {
                    self.request_stop_all();
                    self.status_message = "再生を停止しました".to_string();
                }
            }

                    if self.recorder.is_recording() {
                        self.recorder.update();
                    }

            egui::ScrollArea::vertical()
                .auto_shrink([false; 2])
                .show(ui, |ui| {
                    ui.heading("マクロ録画・再生アプリ (Windows)");
                    ui.separator();

                    ui.horizontal(|ui| {
                        if self.recorder.is_recording() {
                            if ui.button("録画停止 (F1)").clicked() {
                                self.toggle_recording();
                            }
                        } else {
                            if ui.button("録画開始 (F1)").clicked() {
                                self.toggle_recording();
                            }
                        }

                        ui.add_space(10.0);

                        ui.label("繰り返し回数:");
                        ui.add(
                            egui::DragValue::new(&mut self.repeat_count)
                                .clamp_range(0..=9999)
                                .speed(1),
                        );
                        ui.label("0 = 無限");

                        ui.add_space(10.0);

                        if self.selected_macro.is_some() {
                            if ui.button("再生 (F2)").clicked() {
                                self.play_selected_macro();
                            }
                        }

                        ui.add_space(10.0);

                        if self.recorder.is_recording() {
                            ui.colored_label(egui::Color32::RED, "録画中");
                        } else if self.selected_macro.is_some() {
                            ui.colored_label(egui::Color32::GREEN, "選択中");
                        } else {
                            ui.label("待機中");
                        }
                    });

                    ui.add_space(10.0);
                    ui.label(format!("状態: {}", self.status_message));
                    ui.separator();

                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(250.0);
                            ui.heading("マクロ一覧");
                            ui.add_space(5.0);

                            let mut clicked_macro: Option<usize> = None;
                            egui::ScrollArea::vertical().show(ui, |ui| {
                                for (i, macro_data) in self.macros.iter().enumerate() {
                                    let label = format!("{} ({}件)",
                                        macro_data.name,
                                        macro_data.actions.len()
                                    );

                                    if ui.selectable_label(self.selected_macro == Some(i), label).clicked() {
                                        clicked_macro = Some(i);
                                    }
                                }
                            });

                            if let Some(index) = clicked_macro {
                                self.select_macro(index);
                            }

                            ui.add_space(10.0);

                            if ui.button("新規マクロ").clicked() {
                                self.new_macro();
                            }

                            ui.add_space(6.0);

                            if !self.macros.is_empty() && self.selected_macro.is_some() {
                                if ui.button("削除").clicked() {
                                    if let Some(index) = self.selected_macro {
                                        self.delete_macro(index);
                                    }
                                }
                            }

                        });

                        ui.separator();

                        ui.vertical(|ui| {
                            ui.heading("編集");
                            ui.add_space(5.0);

                            ui.horizontal(|ui| {
                                ui.label("名前:");
                                ui.text_edit_singleline(&mut self.macro_name);
                            });
                            ui.add_space(4.0);
                            ui.label("下のテキストを編集してください:");
                            ui.label("MOVE x y | KEYDOWN n | KEYUP n | MOUSEDOWN left/right/middle | MOUSEUP ... | WAIT ms | WHEEL dx dy");
                            ui.add_space(6.0);

                            egui::Frame::group(ui.style()).show(ui, |ui| {
                                ui.set_min_height(320.0);
                                ui.set_max_height(320.0);
                                ui.set_width(ui.available_width());
                                egui::ScrollArea::vertical()
                                    .auto_shrink([false; 2])
                                    .show(ui, |ui| {
                                        ui.add_sized(
                                            [ui.available_width(), 320.0],
                                            egui::TextEdit::multiline(&mut self.editor_text)
                                                .font(egui::TextStyle::Monospace)
                                                .desired_rows(18)
                                                .lock_focus(true)
                                                .desired_width(f32::INFINITY),
                                        );
                                    });
                            });

                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                if ui.button(".mkr で保存").clicked() {
                                    self.save_selected_macro();
                                    self.load_editor_from_selection();
                                }
                                if ui.button("選択中を開く").clicked() {
                                    self.reload_selected_macro();
                                }
                            });
                            ui.add_space(4.0);
                            if let Some(index) = self.selected_macro {
                                if let Some(macro_data) = self.macros.get(index) {
                                    ui.label(format!("作成日時: {}", macro_data.created_at));
                                    ui.label(format!("時間: {}ms", macro_data.duration_ms));
                                    ui.label(format!("アクション数: {}", macro_data.actions.len()));
                                }
                            } else {
                                ui.label("ヒント: 新規マクロを作成して名前を付け、.mkr で保存できます。");
                            }
                        });
                    });
                });
        });

        ctx.request_repaint();
    }
}

fn main() {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([950.0, 650.0])
            .with_title("マクロ録画・再生アプリ"),
        ..Default::default()
    };

    eframe::run_native(
        "マクロ録画・再生アプリ",
        options,
        Box::new(|cc| {
            MacroApp::install_fonts(&cc.egui_ctx);
            Box::new(MacroApp::new())
        }),
    ).unwrap();
}
