use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyModifiers};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq)]
pub enum GameAction {
    Hit,
    Stand,
    Double,
    Split,
    Insurance,
    Surrender,
    Quit,
    BetIncrease,
    BetDecrease,
    BetHalve,
    BetDouble,
    Confirm,
    None,
}

pub fn read_action(timeout_ms: u64) -> GameAction {
    if event::poll(Duration::from_millis(timeout_ms)).unwrap_or(false) {
        if let Ok(Event::Key(KeyEvent {
            code, modifiers, ..
        })) = event::read()
        {
            // Allow Ctrl+C to quit
            if modifiers.contains(KeyModifiers::CONTROL) && code == KeyCode::Char('c') {
                return GameAction::Quit;
            }
            return match code {
                KeyCode::Char('h') | KeyCode::Char('H') => GameAction::Hit,
                KeyCode::Char('s') | KeyCode::Char('S') => GameAction::Stand,
                KeyCode::Char('d') | KeyCode::Char('D') => GameAction::Double,
                KeyCode::Char('p') | KeyCode::Char('P') => GameAction::Split,
                KeyCode::Char('i') | KeyCode::Char('I') => GameAction::Insurance,
                KeyCode::Char('r') | KeyCode::Char('R') => GameAction::Surrender,
                KeyCode::Char('q') | KeyCode::Char('Q') => GameAction::Quit,
                KeyCode::Up => GameAction::BetIncrease,
                KeyCode::Down => GameAction::BetDecrease,
                KeyCode::Left => GameAction::BetHalve,
                KeyCode::Right => GameAction::BetDouble,
                KeyCode::Enter | KeyCode::Char(' ') => GameAction::Confirm,
                _ => GameAction::None,
            };
        }
    }
    GameAction::None
}

pub fn wait_for_key() -> KeyCode {
    loop {
        if let Ok(Event::Key(KeyEvent { code, .. })) = event::read() {
            return code;
        }
    }
}

#[allow(dead_code)]
pub fn read_line_raw() -> String {
    // For non-raw mode input (menus, prompts)
    let mut input = String::new();
    std::io::stdin().read_line(&mut input).unwrap_or(0);
    input.trim().to_string()
}
