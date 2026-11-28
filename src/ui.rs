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

// Each card occupies 7 display columns (┌─────┐) plus 1 space separator.
const CARD_DISPLAY_WIDTH: usize = 8;
const MIN_TERMINAL_WIDTH: usize = 40;

/// Query the actual terminal width, clamped to a sensible minimum.
fn terminal_width() -> usize {
    terminal::size()
        .map(|(cols, _)| cols as usize)
        .unwrap_or(80)
        .max(MIN_TERMINAL_WIDTH)
}

/// How many cards fit in `available_cols` display columns.
fn max_cards_for_width(available_cols: usize) -> usize {
    if available_cols < 7 {
        return 1;
    }
    // N cards need N*8 - 1 columns (last card has no trailing space).
    // N*8 - 1 <= available  →  N <= (available + 1) / 8
    ((available_cols + 1) / CARD_DISPLAY_WIDTH).max(1)
}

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

/// Render a single card as 5 ASCII art lines.
pub fn card_lines(card: &Card) -> Vec<String> {
    let rank = card.rank.display();
    let suit = card.suit.symbol();
    let is_red = card.suit.is_red();

    let (top_rank, bot_rank) = if rank.len() == 2 {
        (rank.to_string(), rank.to_string())
    } else {
        (format!("{} ", rank), format!(" {}", rank))
    };

    // Use crossterm color codes via ANSI — these are the same bytes crossterm
    // emits, but we build strings here so we can join them horizontally.
    let color_prefix = if is_red { "\x1b[31m" } else { "\x1b[97m" };
    let reset = "\x1b[0m";

    vec![
        format!("{}┌─────┐{}", color_prefix, reset),
        format!("{}│{:<5}│{}", color_prefix, top_rank, reset),
        format!("{}│  {}  │{}", color_prefix, suit, reset),
        format!("{}│{:>5}│{}", color_prefix, bot_rank, reset),
        format!("{}└─────┘{}", color_prefix, reset),
    ]
}

/// Render a face-down card as 5 ASCII art lines.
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

/// Render cards side by side, clamped to `max_visible` cards.
/// If more cards exist than fit, appends a "+N more" indicator on row 2.
pub fn render_hand_cards(cards: &[Card], hide_second: bool) -> Vec<String> {
    render_hand_cards_clamped(cards, hide_second, usize::MAX)
}

pub fn render_hand_cards_clamped(cards: &[Card], hide_second: bool, max_visible: usize) -> Vec<String> {
    if cards.is_empty() {
        return vec![String::new(); 5];
    }

    let visible_count = cards.len().min(max_visible);
    let hidden_count = cards.len().saturating_sub(visible_count);

    let mut all_card_lines: Vec<Vec<String>> = Vec::new();
    for (i, card) in cards.iter().take(visible_count).enumerate() {
        if i == 1 && hide_second {
            all_card_lines.push(hidden_card_lines());
        } else {
            all_card_lines.push(card_lines(card));
        }
    }

    let mut result = vec![String::new(); 5];
    for card_art in &all_card_lines {
        for (row, line) in card_art.iter().enumerate() {
            if row < 5 {
                result[row].push_str(line);
                result[row].push(' ');
            }
        }
    }

    // Trim trailing space from each row.
    for row in result.iter_mut() {
        if row.ends_with(' ') {
            row.pop();
        }
    }

    // If cards were truncated, annotate the middle row.
    if hidden_count > 0 {
        result[2].push_str(&format!("  \x1b[90m+{} more\x1b[0m", hidden_count));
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

    let width = terminal_width();
    // Cards in dealer/player sections are indented by 2/4 spaces.
    let dealer_card_cols = width.saturating_sub(2);
    let player_card_cols = width.saturating_sub(4);
    let max_dealer_cards = max_cards_for_width(dealer_card_cols);
    let max_player_cards = max_cards_for_width(player_card_cols);

    // Title bar
    let title = "♠ BLACKJACK ♠";
    let padding = width.saturating_sub(title.len()) / 2;
    println!("{}{}", " ".repeat(padding), title);
    println!("{}", "─".repeat(width));

    // Bankroll info — truncate gracefully on narrow terminals
    let info1 = format!(
        "  Balance: ${:<10} Bet: ${:<8} Decks: {}  BJ Pays: {}",
        bankroll.balance, current_bet, settings.num_decks,
        settings.blackjack_payout.display()
    );
    println!("{}", &info1[..info1.len().min(width)]);

    let info2 = format!(
        "  Session: W:{} L:{} P:{} Hands:{}",
        bankroll.session_wins, bankroll.session_losses,
        bankroll.session_pushes, bankroll.hands_played
    );
    println!("{}", &info2[..info2.len().min(width)]);
    println!("{}", "─".repeat(width));

    // Dealer section
    let dealer_score = if hide_dealer_hole {
        dealer_hand.cards.first()
            .map(|c| format!("{}", c.value()))
            .unwrap_or_else(|| "?".to_string())
    } else {
        format!("{}{}",
            dealer_hand.score(),
            if dealer_hand.is_soft() { " (soft)" } else { "" })
    };

    println!("  DEALER: {}", dealer_score);
    let dealer_rows = render_hand_cards_clamped(&dealer_hand.cards, hide_dealer_hole, max_dealer_cards);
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
            " BUST"
        } else if hand.is_blackjack() {
            " BLACKJACK!"
        } else if hand.surrendered {
            " SURRENDERED"
        } else if hand.stood {
            " STOOD"
        } else {
            ""
        };
        let soft_str = if hand.is_soft() { " (soft)" } else { "" };
        let header = format!(
            "  {}PLAYER [Hand {}]: {}{}{} | Bet: ${}",
            marker, i + 1, score, soft_str, status, hand.bet
        );
        println!("{}", &header[..header.len().min(width)]);

        let rows = render_hand_cards_clamped(&hand.cards, false, max_player_cards);
        for row in &rows {
            println!("    {}", row);
        }
        println!();
    }

    // Message
    println!("{}", "─".repeat(width));
    if !message.is_empty() {
        // Word-wrap long messages at terminal width
        for chunk in wrap_text(message, width.saturating_sub(2)) {
            println!("  {}", chunk);
        }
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

    let width = terminal_width();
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
        for chunk in wrap_text(message, width.saturating_sub(2)) {
            println!("  {}", chunk);
        }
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
    let width = terminal_width();
    let bar = format!(
        "  Actions: [H]it  [S]tand{}{}{}{} [Q]uit",
        if can_double    { "  [D]ouble"    } else { "" },
        if can_split     { "  [P]split"    } else { "" },
        if can_insurance { "  [I]nsurance" } else { "" },
        if can_surrender { "  [R]surrender"} else { "" },
    );
    // On very narrow terminals, truncate rather than wrap the action bar.
    println!("{}", &bar[..bar.len().min(width)]);
}

/// Naive word-wrap: split at spaces so no line exceeds `max_width` chars.
fn wrap_text(text: &str, max_width: usize) -> Vec<&str> {
    if max_width == 0 || text.len() <= max_width {
        return vec![text];
    }
    let mut lines = Vec::new();
    let mut start = 0;
    while start < text.len() {
        let end = (start + max_width).min(text.len());
        // Try to break at a space.
        let break_at = if end == text.len() {
            end
        } else {
            text[start..end]
                .rfind(' ')
                .map(|p| start + p)
                .unwrap_or(end)
        };
        lines.push(text[start..break_at].trim_end());
        start = break_at + 1;
    }
    lines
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
