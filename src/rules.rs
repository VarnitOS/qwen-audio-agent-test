use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Payout {
    ThreeToTwo,
    SixToFive,
    EvenMoney,
}

impl Payout {
    pub fn multiplier(&self) -> f64 {
        match self {
            Payout::ThreeToTwo => 1.5,
            Payout::SixToFive => 1.2,
            Payout::EvenMoney => 1.0,
        }
    }

    pub fn display(&self) -> &'static str {
        match self {
            Payout::ThreeToTwo => "3:2",
            Payout::SixToFive => "6:5",
            Payout::EvenMoney => "Even",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DoubleRule {
    AnyTwoCards,
    NineToEleven,
    TenOrEleven,
}

impl DoubleRule {
    pub fn allows(&self, hand_value: u8) -> bool {
        match self {
            DoubleRule::AnyTwoCards => true,
            DoubleRule::NineToEleven => (9..=11).contains(&hand_value),
            DoubleRule::TenOrEleven => hand_value == 10 || hand_value == 11,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TableSettings {
    pub num_decks: u8,
    pub dealer_hits_soft17: bool,
    pub blackjack_payout: Payout,
    pub double_down: DoubleRule,
    pub double_after_split: bool,
    pub resplit_aces: bool,
    pub late_surrender: bool,
    pub max_splits: u8,
    pub min_bet: u32,
    pub max_bet: u32,
}

impl Default for TableSettings {
    fn default() -> Self {
        TableSettings {
            num_decks: 6,
            dealer_hits_soft17: true,
            blackjack_payout: Payout::ThreeToTwo,
            double_down: DoubleRule::AnyTwoCards,
            double_after_split: true,
            resplit_aces: false,
            late_surrender: true,
            max_splits: 3,
            min_bet: 10,
            max_bet: 500,
        }
    }
}

impl TableSettings {
    pub fn config_path() -> PathBuf {
        let mut path = dirs_home();
        path.push(".config");
        path.push("blackjack");
        path.push("settings.toml");
        path
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        if let Ok(contents) = fs::read_to_string(&path) {
            if let Ok(settings) = toml::from_str(&contents) {
                return settings;
            }
        }
        Self::default()
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let contents = toml::to_string_pretty(self).map_err(|e| e.to_string())?;
        fs::write(&path, contents).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn clamp_bet(&self, bet: u32) -> u32 {
        bet.clamp(self.min_bet, self.max_bet)
    }
}

/// Calculate winnings for a blackjack (natural) payout
/// Returns the net profit (not including return of original bet)
pub fn blackjack_payout(bet: u32, payout: Payout) -> u32 {
    let profit = (bet as f64 * payout.multiplier()).floor() as u32;
    profit
}

/// Calculate insurance payout (2:1 on insurance bet)
pub fn insurance_payout(insurance_bet: u32) -> u32 {
    insurance_bet * 2
}

/// Calculate surrender recovery (half bet returned)
pub fn surrender_recovery(bet: u32) -> u32 {
    bet / 2
}

fn dirs_home() -> PathBuf {
    std::env::var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_three_to_two_payout() {
        assert_eq!(blackjack_payout(100, Payout::ThreeToTwo), 150);
    }

    #[test]
    fn test_six_to_five_payout() {
        assert_eq!(blackjack_payout(100, Payout::SixToFive), 120);
    }

    #[test]
    fn test_even_money_payout() {
        assert_eq!(blackjack_payout(100, Payout::EvenMoney), 100);
    }

    #[test]
    fn test_surrender_recovery() {
        assert_eq!(surrender_recovery(100), 50);
    }

    #[test]
    fn test_insurance_payout() {
        assert_eq!(insurance_payout(50), 100);
    }
}
