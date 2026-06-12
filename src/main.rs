mod macro_data;
mod recorder;
mod player;

use macro_data::{InputAction, MacroData};
use recorder::Recorder;
use player::Player;
use eframe::egui;
use eframe::egui::{FontData, FontDefinitions, FontFamily};
use std::fs;
use std::thread;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

struct MacroApp {
    recorder: Recorder,
    player: Player,
    current_macro: Option<MacroData>,
    current_path: Option<PathBuf>,
    macro_name: String,
    editor_text: String,
    repeat_count: u32,
    start_recording_requested: Arc<AtomicBool>,
    stop_requested: Arc<AtomicBool>,
    status_message: String,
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
            repeat_count: 1,
            start_recording_requested: Arc::new(AtomicBool::new(false)),
            stop_requested: Arc::new(AtomicBool::new(false)),
            status_message: "準備完了".to_string(),
        };

        Self::spawn_global_hotkey_listener(
            app.start_recording_requested.clone(),
            app.stop_requested.clone(),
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

                self.status_message = format!("再生中: {}", macro_to_play.name);
                self.player.clear_stop();
                let repeat_count = self.repeat_count;
                let mut player = self.player.clone();
                thread::spawn(move || {
                    player.play(&macro_to_play, repeat_count);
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
            self.status_message = "録画中... (F1 で停止)".to_string();
        }
    }
}

impl eframe::App for MacroApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::TopBottomPanel::top("top_menu_bar").show(ctx, |ui| {
            egui::menu::bar(ui, |ui| {
                ui.menu_button("ファイル", |ui| {
                    if ui.button("📄 新規作成").clicked() {
                        self.new_macro();
                        ui.close_menu();
                    }
                    if ui.button("📁 開く").clicked() {
                        self.open_macro_dialog();
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("💾 上書き保存").clicked() {
                        self.save_current_macro();
                        ui.close_menu();
                    }
                    if ui.button("💾 名前を付けて保存").clicked() {
                        self.save_macro_dialog();
                        ui.close_menu();
                    }
                });
            });
        });

        egui::TopBottomPanel::bottom("shortcuts_footer").show(ctx, |ui| {
            ui.separator();
            ui.label("ショートカット: F1 = 録画開始/停止, F2 = 再生, Alt+X = 録画開始, Alt+Z = 停止");
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            if ui.input(|i| i.key_pressed(egui::Key::F1)) {
                self.toggle_recording();
            }
            if ui.input(|i| i.key_pressed(egui::Key::F2)) && !self.recorder.is_recording() {
                self.play_current_macro();
            }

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

                        if ui.button("再生 (F2)").clicked() {
                            self.play_current_macro();
                        }

                        ui.add_space(10.0);

                        if self.recorder.is_recording() {
                            ui.colored_label(egui::Color32::RED, "録画中");
                        } else if self.current_macro.is_some() {
                            ui.colored_label(egui::Color32::GREEN, "読み込み済み");
                        } else {
                            ui.label("待機中");
                        }
                    });

                    ui.add_space(10.0);
                    ui.label(format!("状態: {}", self.status_message));
                    ui.separator();

                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(200.0);
                            ui.heading("マクロ情報");
                            ui.add_space(5.0);

                            if let Some(path) = &self.current_path {
                                ui.label("現在のファイル:");
                                ui.colored_label(egui::Color32::LIGHT_BLUE, path.file_name().and_then(|s| s.to_str()).unwrap_or("Unknown"));
                                ui.add_space(5.0);
                                if ui.button("📁 フォルダを開く").clicked() {
                                    if let Some(parent) = path.parent() {
                                        let _ = std::process::Command::new("explorer").arg(parent).spawn();
                                    }
                                }
                            } else {
                                ui.label("ファイル未保存");
                            }

                            ui.add_space(10.0);
                            ui.separator();
                            ui.add_space(10.0);

                            ui.label("ヒント:");
                            ui.label("上部メニューから");
                            ui.label("マクロの保存や読み込みが");
                            ui.label("可能です。");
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
                                if ui.button("保存して更新").clicked() {
                                    self.save_current_macro();
                                }
                                if ui.button("元に戻す").clicked() {
                                    if let Some(path) = self.current_path.clone() {
                                        self.load_macro_from_file(path);
                                    }
                                }
                            });
                            ui.add_space(4.0);
                            if let Some(macro_data) = &self.current_macro {
                                ui.label(format!("作成日時: {}", macro_data.created_at));
                                ui.label(format!("推定時間: {}ms", macro_data.duration_ms));
                                ui.label(format!("アクション数: {}", macro_data.actions.len()));
                            } else {
                                ui.label("ヒント: 録画するか、既存のマクロを開いてください。");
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
