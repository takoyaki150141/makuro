use serde::{Serialize, Deserialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum InputAction {
    KeyDown(u16),
    KeyUp(u16),
    MouseMove(i32, i32),
    MouseDown(MouseButton),
    MouseUp(MouseButton),
    MouseWheel(i32, i32),
    Wait(u64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MacroData {
    pub name: String,
    pub actions: Vec<InputAction>,
    pub created_at: String,
    pub duration_ms: u64,
}

impl MacroData {
    pub fn new(name: String) -> Self {
        Self {
            name,
            actions: Vec::new(),
            created_at: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
            duration_ms: 0,
        }
    }
    
    pub fn add_action(&mut self, action: InputAction) {
        self.actions.push(action);
    }
    
    pub fn calculate_duration(&mut self) {
        let mut total: u64 = 0;
        for action in &self.actions {
            if let InputAction::Wait(ms) = action {
                total += ms;
            }
        }
        self.duration_ms = total;
    }
}