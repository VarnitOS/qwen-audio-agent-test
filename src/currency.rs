use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionSummary {
    pub date: String,
    pub starting_balance: i64,
    pub ending_balance: i64,
    pub hands_played: u32,
    pub wins: u32,
    pub losses: u32,
    pub pushes: u32,
    pub net: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Bankroll {
    pub balance: i64,
    pub session_wins: u32,
    pub session_losses: u32,
    pub session_pushes: u32,
    pub hands_played: u32,
    pub session_start_balance: i64,
    pub history: Vec<SessionSummary>,
}

impl Default for Bankroll {
    fn default() -> Self {
        Bankroll {
            balance: 1000,
            session_wins: 0,
            session_losses: 0,
            session_pushes: 0,
            hands_played: 0,
            session_start_balance: 1000,
            history: Vec::new(),
        }
    }
}

impl Bankroll {
    pub fn config_path() -> PathBuf {
        let mut path = home_dir();
        path.push(".config");
        path.push("blackjack");
        path.push("bankroll.json");
        path
    }

    pub fn load() -> (Self, bool) {
        let path = Self::config_path();
        if let Ok(contents) = fs::read_to_string(&path) {
            if let Ok(bankroll) = serde_json::from_str::<Bankroll>(&contents) {
                return (bankroll, false);
            }
        }
        (Self::default(), true) // true = first run
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let contents = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        fs::write(&path, contents).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn add_win(&mut self, amount: i64) {
        self.balance += amount;
        self.session_wins += 1;
        self.hands_played += 1;
    }

    pub fn add_loss(&mut self, amount: i64) {
        self.balance -= amount;
        self.session_losses += 1;
        self.hands_played += 1;
    }

    pub fn add_push(&mut self) {
        self.session_pushes += 1;
        self.hands_played += 1;
    }

    pub fn can_bet(&self, amount: u32) -> bool {
        self.balance >= amount as i64
    }

    pub fn reset(&mut self) {
        self.balance = 1000;
        self.session_wins = 0;
        self.session_losses = 0;
        self.session_pushes = 0;
        self.hands_played = 0;
        self.session_start_balance = 1000;
    }

    pub fn finalize_session(&mut self) {
        let summary = SessionSummary {
            date: current_date_str(),
            starting_balance: self.session_start_balance,
            ending_balance: self.balance,
            hands_played: self.hands_played,
            wins: self.session_wins,
            losses: self.session_losses,
            pushes: self.session_pushes,
            net: self.balance - self.session_start_balance,
        };
        self.history.push(summary);
        // Keep only last 20 sessions
        if self.history.len() > 20 {
            let len = self.history.len();
            self.history.drain(0..len - 20);
        }
        // Reset session counters for next session
        self.session_start_balance = self.balance;
        self.session_wins = 0;
        self.session_losses = 0;
        self.session_pushes = 0;
        self.hands_played = 0;
    }

    pub fn print_history(&self) {
        if self.history.is_empty() {
            println!("No session history yet.");
            return;
        }
        println!(
            "{:<20} {:>10} {:>10} {:>8} {:>6} {:>6} {:>6} {:>8}",
            "Date", "Start($)", "End($)", "Hands", "W", "L", "P", "Net($)"
        );
        println!("{}", "-".repeat(80));
        for s in self.history.iter().rev().take(20) {
            println!(
                "{:<20} {:>10} {:>10} {:>8} {:>6} {:>6} {:>6} {:>+8}",
                s.date,
                s.starting_balance,
                s.ending_balance,
                s.hands_played,
                s.wins,
                s.losses,
                s.pushes,
                s.net
            );
        }
    }
}

fn home_dir() -> PathBuf {
    std::env::var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
}

fn current_date_str() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    // Simple date formatting: days since epoch
    let days = secs / 86400;
    let years_since_1970 = days / 365; // approximate
    let year = 1970 + years_since_1970;
    let day_of_year = days % 365;
    let month = day_of_year / 30 + 1;
    let day = day_of_year % 30 + 1;
    format!("{:04}-{:02}-{:02}", year, month.min(12), day.min(31))
}
