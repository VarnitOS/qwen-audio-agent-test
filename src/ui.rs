use crossterm::{
    cursor,
    execute, queue,
    style::{Color, Print, ResetColor, SetForegroundColor},
    terminal::{self, ClearType},
};
use std::io::{stdout, Write};

use crate::deck::Card;
use crate::hand::Hand;
use crate::rules::TableSettings;
use crate::currency::Bankroll;

pub fn clear_screen() {
    let mut stdout = stdout();
    execute!(
        stdout,
        terminal::Clear(ClearType::All),
        cursor::MoveTo(0, 0)
    ).unwrap_or(());
}

pub fn hide_cursor() {
    execute!(stdout(), cursor::Hide).unwrap_or(());
}

pub fn show_cursor() {
    execute!(stdout(), cursor::Show).unwrap_or(());
}

/// Render a single card as ASCII art lines (returns 5 lines)
pub fn card_lines(card: &Card) -> Vec<String> {
    let rank = card.rank.display();
    let suit = card.suit.symbol();
    let is_red = card.suit.is_red();

    let (top_rank, bot_rank) = if rank.len() == 2 {
        (rank.to_string(), rank.to_string())
    } else {
        (format!("{} ", rank), format!(" {}", rank))
    };

    let color_prefix = if is_red { "\x1b[31m" } else { "\x1b[37m" };
    let reset = "\x1b[0m";

    vec![
        format!("{}┌─────┐{}", color_prefix, reset),
        format!("{}│{:<5}│{}", color_prefix, top_rank, reset),
        format!("{}│  {}  │{}", color_prefix, suit, reset),
        format!("{}│{:>5}│{}", color_prefix, bot_rank, reset),
        format!("{}└─────┘{}", color_prefix, reset),
    ]
}

/// Render a face-down card
pub fn hidden_card_lines() -> Vec<String> {
    let color = "\x1b[90m";
    let reset = "\x1b[0m";
    vec![
        format!("{}┌─────┐{}", color, reset),
        format!("{}│?????│{}", color, reset),
        format!("{}│ ??? │{}", color, reset),
        format!("{}│?????│{}", color, reset),
        format!("{}└─────┘{}", color, reset),
    ]
}

/// Render a hand of cards side by side
pub fn render_hand_cards(cards: &[Card], hide_second: bool) -> Vec<String> {
    if cards.is_empty() {
        return vec!["".to_string(); 5];
    }
    let mut all_lines: Vec<Vec<String>> = Vec::new();
    for (i, card) in cards.iter().enumerate() {
        if i == 1 && hide_second {
            all_lines.push(hidden_card_lines());
        } else {
            all_lines.push(card_lines(card));
        }
    }

    let mut result = vec![String::new(); 5];
    for card_lines in &all_lines {
        for (row, line) in card_lines.iter().enumerate() {
            if row < 5 {
                result[row].push_str(line);
                result[row].push(' ');
            }
        }
    }
    result
}

pub fn render_table(
    dealer_hand: &Hand,
    player_hands: &[Hand],
    active_hand_idx: usize,
    bankroll: &Bankroll,
    current_bet: u32,
    settings: &TableSettings,
    message: &str,
    hide_dealer_hole: bool,
) {
    let mut stdout = stdout();
    execute!(stdout, terminal::Clear(ClearType::All), cursor::MoveTo(0, 0)).unwrap_or(());

    let width = 80usize;

    // Title bar
    let title = "♠ BLACKJACK ♠";
    let padding = (width.saturating_sub(title.len())) / 2;
    println!("{}{}", " ".repeat(padding), title);
    println!("{}", "─".repeat(width));

    // Bankroll info
    println!("  Balance: ${:<10} Bet: ${:<8} Decks: {}  BJ Pays: {}",
        bankroll.balance, current_bet, settings.num_decks, settings.blackjack_payout.display());
    println!("  Session: W:{} L:{} P:{} Hands:{}",
        bankroll.session_wins, bankroll.session_losses,
        bankroll.session_pushes, bankroll.hands_played);
    println!("{}", "─".repeat(width));

    // Dealer section
    let dealer_score = if hide_dealer_hole {
        // Show only upcard value
        dealer_hand.cards.first()
            .map(|c| format!("{}", c.value()))
            .unwrap_or_else(|| "?".to_string())
    } else {
        format!("{}{}", dealer_hand.score(),
            if dealer_hand.is_soft() { " (soft)" } else { "" })
    };

    println!("  DEALER: {}", dealer_score);
    let dealer_rows = render_hand_cards(&dealer_hand.cards, hide_dealer_hole);
    for row in &dealer_rows {
        println!("  {}", row);
    }
    println!();

    // Player section
    println!("{}", "─".repeat(width));
    for (i, hand) in player_hands.iter().enumerate() {
        let marker = if i == active_hand_idx { "▶" } else { " " };
        let score = hand.score();
        let status = if hand.is_bust() {
            " BUST".to_string()
        } else if hand.is_blackjack() {
            " BLACKJACK!".to_string()
        } else if hand.surrendered {
            " SURRENDERED".to_string()
        } else if hand.stood {
            " STOOD".to_string()
        } else {
            String::new()
        };
        let soft_str = if hand.is_soft() { " (soft)" } else { "" };
        println!("  {}PLAYER [Hand {}]: {}{}{} | Bet: ${}",
            marker, i + 1, score, soft_str, status, hand.bet);
        let rows = render_hand_cards(&hand.cards, false);
        for row in &rows {
            println!("    {}", row);
        }
        println!();
    }

    // Message
    println!("{}", "─".repeat(width));
    if !message.is_empty() {
        println!("  {}", message);
        println!("{}", "─".repeat(width));
    }
    let _ = stdout.flush();
}

pub fn render_betting_ui(
    bankroll: &Bankroll,
    current_bet: u32,
    settings: &TableSettings,
    message: &str,
) {
    let mut stdout = stdout();
    execute!(stdout, terminal::Clear(ClearType::All), cursor::MoveTo(0, 0)).unwrap_or(());

    let width = 80usize;
    println!("{}", "─".repeat(width));
    println!("  ♠ BLACKJACK — PLACE YOUR BET ♠");
    println!("{}", "─".repeat(width));
    println!("  Balance: ${}", bankroll.balance);
    println!("  Current Bet: ${}", current_bet);
    println!("  Min: ${:<10} Max: ${}", settings.min_bet, settings.max_bet);
    println!("{}", "─".repeat(width));
    println!("  Controls:");
    println!("    ↑/↓     Increase/Decrease bet by ${}", settings.min_bet);
    println!("    ←/→     Halve/Double bet");
    println!("    Enter   Deal");
    println!("    Q       Quit");
    if !message.is_empty() {
        println!("{}", "─".repeat(width));
        println!("  {}", message);
    }
    println!("{}", "─".repeat(width));
    let _ = stdout.flush();
}

pub fn render_action_bar(
    can_double: bool,
    can_split: bool,
    can_surrender: bool,
    can_insurance: bool,
) {
    println!("  Actions: [H]it  [S]tand{}{}{}{} [Q]uit",
        if can_double { "  [D]ouble" } else { "" },
        if can_split { "  [P]split" } else { "" },
        if can_insurance { "  [I]nsurance" } else { "" },
        if can_surrender { "  [R]surrender" } else { "" },
    );
}

pub fn print_colored(text: &str, color: Color) {
    let mut stdout = stdout();
    queue!(stdout,
        SetForegroundColor(color),
        Print(text),
        ResetColor,
    ).unwrap_or(());
    stdout.flush().unwrap_or(());
}

pub fn print_separator(width: usize) {
    println!("{}", "─".repeat(width));
}
