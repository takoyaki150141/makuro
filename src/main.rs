mod macro_data;
mod recorder;
mod player;

use macro_data::{InputAction, MacroData};
use recorder::Recorder;
use player::Player;
use eframe::egui;
use std::fs;
use directories::ProjectDirs;
use std::thread;

struct MacroApp {
    recorder: Recorder,
    player: Player,
    macros: Vec<MacroData>,
    selected_macro: Option<usize>,
    editor_text: String,
    repeat_count: u32,
    status_message: String,
}

impl MacroApp {
    fn new() -> Self {
        let mut app = Self {
            recorder: Recorder::new(),
            player: Player::new(),
            macros: Vec::new(),
            selected_macro: None,
            editor_text: String::new(),
            repeat_count: 1,
            status_message: "Ready".to_string(),
        };

        app.load_macros();

        app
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
                self.editor_text = Self::actions_to_text(&macro_data.actions);
            }
        } else {
            self.editor_text.clear();
        }
    }

    fn select_macro(&mut self, index: usize) {
        self.selected_macro = Some(index);
        self.load_editor_from_selection();
    }

    fn save_macro(&mut self, macro_data: MacroData) {
        if let Some(proj_dirs) = ProjectDirs::from("com", "macro_recorder", "MacroRecorder") {
            let data_dir = proj_dirs.data_dir();
            let _ = fs::create_dir_all(data_dir);

            let safe_name = macro_data.name.replace(|c: char| !c.is_alphanumeric() && c != '_', "_");
            let file_path = data_dir.join(format!("{}.json", safe_name));
            if let Ok(json) = serde_json::to_string_pretty(&macro_data) {
                let _ = fs::write(file_path, json);
                self.status_message = format!("Saved macro '{}'", macro_data.name);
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
                        if path.extension().and_then(|s| s.to_str()) == Some("json") {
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
                let file_path = proj_dirs.data_dir().join(format!("{}.json", safe_name));
                let _ = fs::remove_file(file_path);
                self.status_message = format!("Deleted macro '{}'", macro_data.name);
                self.load_macros();
                self.selected_macro = None;
                self.editor_text.clear();
            }
        }
    }

    fn save_selected_macro(&mut self) {
        if let Some(index) = self.selected_macro {
            match Self::parse_actions(&self.editor_text) {
                Ok(actions) => {
                    if let Some(macro_data) = self.macros.get_mut(index) {
                        macro_data.actions = actions;
                        macro_data.calculate_duration();
                    }
                    if let Some(macro_data) = self.macros.get(index).cloned() {
                        self.save_macro(macro_data);
                    }
                }
                Err(err) => {
                    self.status_message = err;
                }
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
                self.status_message = format!("Playing: {}", macro_to_play.name);
                self.player.clear_stop();
                let repeat_count = self.repeat_count;
                let mut player = self.player.clone();
                thread::spawn(move || {
                    player.play(&macro_to_play, repeat_count);
                });
            }
        }
    }

    fn emergency_stop(&mut self) {
        self.player.stop();
        self.status_message = "Playback stopped".to_string();
    }

    fn toggle_recording(&mut self) {
        if self.recorder.is_recording() {
            self.recorder.stop_recording();
            let macro_data = self.recorder.get_macro();
            if !macro_data.actions.is_empty() {
                self.save_macro(macro_data);
            }
            self.status_message = "Recording stopped".to_string();
        } else {
            self.recorder.start_recording();
            self.status_message = "Recording... (press F1 to stop)".to_string();
        }
    }
}

impl eframe::App for MacroApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::TopBottomPanel::bottom("shortcuts_footer").show(ctx, |ui| {
            ui.separator();
            ui.label("Shortcuts: F1 = start/stop recording, F2 = play");
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            if self.recorder.is_recording() {
                self.recorder.update();
            }

            if ctx.input(|i| i.key_pressed(egui::Key::Escape) || i.key_pressed(egui::Key::F3)) {
                self.emergency_stop();
            }

            egui::ScrollArea::vertical()
                .auto_shrink([false; 2])
                .show(ui, |ui| {
                    ui.heading("Macro Recorder and Player (Windows)");
                    ui.separator();

                    ui.horizontal(|ui| {
                        if self.recorder.is_recording() {
                            if ui.button("Stop Recording (F1)").clicked() {
                                self.toggle_recording();
                            }
                        } else {
                            if ui.button("Start Recording (F1)").clicked() {
                                self.toggle_recording();
                            }
                        }

                        ui.add_space(10.0);

                        ui.label("Repeat:");
                        ui.add(
                            egui::DragValue::new(&mut self.repeat_count)
                                .clamp_range(0..=9999)
                                .speed(1),
                        );
                        ui.label("0 = infinite");

                        ui.add_space(10.0);

                        if self.selected_macro.is_some() {
                            if ui.button("Play (F2)").clicked() {
                                self.play_selected_macro();
                            }
                        }

                        ui.add_space(10.0);

                        if ui.add(egui::Button::new("Emergency Stop (Esc / F3)").fill(egui::Color32::from_rgb(180, 40, 40))).clicked() {
                            self.emergency_stop();
                        }

                        ui.add_space(10.0);

                        if self.recorder.is_recording() {
                            ui.colored_label(egui::Color32::RED, "Recording");
                        } else if self.selected_macro.is_some() {
                            ui.colored_label(egui::Color32::GREEN, "Selected");
                        } else {
                            ui.label("Idle");
                        }
                    });

                    ui.add_space(10.0);
                    ui.label(format!("Status: {}", self.status_message));
                    ui.separator();

                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(250.0);
                            ui.heading("Macros");
                            ui.add_space(5.0);

                            let mut clicked_macro: Option<usize> = None;
                            egui::ScrollArea::vertical().show(ui, |ui| {
                                for (i, macro_data) in self.macros.iter().enumerate() {
                                    let label = format!("{} ({} actions)",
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

                            if !self.macros.is_empty() && self.selected_macro.is_some() {
                                if ui.button("Delete").clicked() {
                                    if let Some(index) = self.selected_macro {
                                        self.delete_macro(index);
                                    }
                                }
                            }

                        });

                        ui.separator();

                        ui.vertical(|ui| {
                            ui.heading("Details");
                            ui.add_space(5.0);

                            if let Some(index) = self.selected_macro {
                                if let Some(macro_data) = self.macros.get(index) {
                                    ui.label(format!("Name: {}", macro_data.name));
                                    ui.label(format!("Created: {}", macro_data.created_at));
                                    ui.label(format!("Duration: {}ms", macro_data.duration_ms));
                                    ui.label(format!("Actions: {}", macro_data.actions.len()));
                                    ui.add_space(6.0);
                                    ui.label("Edit the action script below:");
                                    ui.label("MOVE x y | KEYDOWN n | KEYUP n | MOUSEDOWN left/right/middle | MOUSEUP ... | WAIT ms | WHEEL dx dy");
                                    ui.add_space(6.0);

                                    ui.add_sized(
                                        [ui.available_width(), 320.0],
                                        egui::TextEdit::multiline(&mut self.editor_text)
                                            .font(egui::TextStyle::Monospace)
                                            .desired_rows(18)
                                            .lock_focus(true),
                                    );

                                    ui.add_space(6.0);
                                    ui.horizontal(|ui| {
                                        if ui.button("Save edits").clicked() {
                                            self.save_selected_macro();
                                            self.load_editor_from_selection();
                                            self.status_message = "Saved edits".to_string();
                                        }
                                        if ui.button("Reload").clicked() {
                                            self.load_editor_from_selection();
                                            self.status_message = "Reloaded script".to_string();
                                        }
                                    });
                                    ui.add_space(4.0);
                                    ui.label("Tip: you can edit movement coordinates directly in the text.");
                                }
                            } else {
                                ui.label("Select a macro from the list on the left.");
                                ui.label("");
                                ui.label("How to use:");
                                ui.label("1. Click Start Recording");
                                ui.label("2. Use the keyboard and mouse");
                                ui.label("3. Click Stop Recording");
                                ui.label("4. Select a macro and click Play");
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
            .with_title("Macro Recorder and Player"),
        ..Default::default()
    };

    eframe::run_native(
        "Macro Recorder and Player",
        options,
        Box::new(|_cc| Box::new(MacroApp::new())),
    ).unwrap();
}
