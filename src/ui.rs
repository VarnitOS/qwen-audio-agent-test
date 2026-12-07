use crossterm::{
    cursor, execute, queue,
    style::{Color, Print, ResetColor, SetForegroundColor},
    terminal::{self, ClearType},
};
use std::io::{stdout, Write};

use crate::currency::Bankroll;
use crate::deck::Card;
use crate::hand::Hand;
use crate::rules::TableSettings;

// Each card occupies 7 display columns (┌─────┐) plus 1 space separator.
const CARD_DISPLAY_WIDTH: usize = 8;
const MIN_TERMINAL_WIDTH: usize = 40;

// In crossterm raw mode, \n moves the cursor down but NOT back to column 0.
// Every rendered line must end with \r\n. This macro is a drop-in for
// println! that appends \r before \n so output is correct in raw mode.
macro_rules! tln {
    () => { print!("\r\n") };
    ($fmt:literal) => { print!(concat!($fmt, "\r\n")) };
    ($fmt:literal, $($arg:tt)*) => { print!(concat!($fmt, "\r\n"), $($arg)*) };
}

/// Query the actual terminal width, clamped to a sensible minimum.
fn terminal_width() -> usize {
    terminal::size()
        .map(|(cols, _)| cols as usize)
        .unwrap_or(80)
        .max(MIN_TERMINAL_WIDTH)
}

/// How many cards fit in `available_cols` display columns.
/// N cards need N×7 + (N−1)×1 = N×8−1 columns.
fn max_cards_for_width(available_cols: usize) -> usize {
    if available_cols < 7 {
        return 1;
    }
    ((available_cols + 1) / CARD_DISPLAY_WIDTH).max(1)
}

/// Truncate `s` so it occupies at most `max_cols` display columns.
/// Safe for multi-byte UTF-8: never splits a codepoint.
/// Assumes each codepoint is 1 display column (correct for our game text).
fn truncate_display(s: &str, max_cols: usize) -> &str {
    for (cols, (byte_pos, _)) in s.char_indices().enumerate() {
        if cols >= max_cols {
            return &s[..byte_pos];
        }
    }
    s
}

/// Display-column width of a string (counts chars, not bytes).
fn display_width(s: &str) -> usize {
    s.chars().count()
}

#[allow(dead_code)]
pub fn clear_screen() {
    let mut stdout = stdout();
    execute!(
        stdout,
        terminal::Clear(ClearType::All),
        cursor::MoveTo(0, 0)
    )
    .unwrap_or(());
}

pub fn hide_cursor() {
    execute!(stdout(), cursor::Hide).unwrap_or(());
}

pub fn show_cursor() {
    execute!(stdout(), cursor::Show).unwrap_or(());
}

/// Render a single card as 5 ASCII art lines (each 7 display columns wide).
pub fn card_lines(card: &Card) -> Vec<String> {
    let rank = card.rank.display();
    let suit = card.suit.symbol();
    let is_red = card.suit.is_red();

    let (top_rank, bot_rank) = if rank.len() == 2 {
        (rank.to_string(), rank.to_string())
    } else {
        (format!("{} ", rank), format!(" {}", rank))
    };

    // Build colored card strings using raw ANSI codes so we can join them
    // horizontally. Crossterm emits the same bytes.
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

/// Render cards side by side with no limit (used outside raw mode / in tests).
#[allow(dead_code)]
pub fn render_hand_cards(cards: &[Card], hide_second: bool) -> Vec<String> {
    render_hand_cards_clamped(cards, hide_second, usize::MAX)
}

/// Render cards side by side, showing at most `max_visible` cards.
/// Rows where more cards were truncated get a "+N more" annotation.
pub fn render_hand_cards_clamped(
    cards: &[Card],
    hide_second: bool,
    max_visible: usize,
) -> Vec<String> {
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

    // Trim the trailing space added after the last card.
    for row in result.iter_mut() {
        if row.ends_with(' ') {
            row.pop();
        }
    }

    // Annotate the middle row when cards were clipped.
    if hidden_count > 0 {
        result[2].push_str(&format!("  \x1b[90m+{} more\x1b[0m", hidden_count));
    }

    result
}

#[allow(clippy::too_many_arguments)]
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
    let mut out = stdout();
    execute!(out, terminal::Clear(ClearType::All), cursor::MoveTo(0, 0)).unwrap_or(());

    let width = terminal_width();
    // Indent: dealer 2 spaces, player 4 spaces.
    let max_dealer_cards = max_cards_for_width(width.saturating_sub(2));
    let max_player_cards = max_cards_for_width(width.saturating_sub(4));

    // ── Title ────────────────────────────────────────────────────────────────
    let title = "♠ BLACKJACK ♠";
    let title_w = display_width(title);
    let padding = width.saturating_sub(title_w) / 2;
    tln!("{}{}", " ".repeat(padding), title);
    tln!("{}", "─".repeat(width));

    // ── Bankroll info ─────────────────────────────────────────────────────────
    let info1 = format!(
        "  Balance: ${:<10} Bet: ${:<8} Decks: {}  BJ Pays: {}",
        bankroll.balance,
        current_bet,
        settings.num_decks,
        settings.blackjack_payout.display()
    );
    tln!("{}", truncate_display(&info1, width));

    let info2 = format!(
        "  Session: W:{} L:{} P:{} Hands:{}",
        bankroll.session_wins,
        bankroll.session_losses,
        bankroll.session_pushes,
        bankroll.hands_played
    );
    tln!("{}", truncate_display(&info2, width));
    tln!("{}", "─".repeat(width));

    // ── Dealer ────────────────────────────────────────────────────────────────
    let dealer_score = if hide_dealer_hole {
        dealer_hand
            .cards
            .first()
            .map(|c| format!("{}", c.value()))
            .unwrap_or_else(|| "?".to_string())
    } else {
        format!(
            "{}{}",
            dealer_hand.score(),
            if dealer_hand.is_soft() { " (soft)" } else { "" }
        )
    };

    tln!("  DEALER: {}", dealer_score);
    let dealer_rows =
        render_hand_cards_clamped(&dealer_hand.cards, hide_dealer_hole, max_dealer_cards);
    for row in &dealer_rows {
        tln!("  {}", row);
    }
    tln!();

    // ── Player hands ──────────────────────────────────────────────────────────
    tln!("{}", "─".repeat(width));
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
            marker,
            i + 1,
            score,
            soft_str,
            status,
            hand.bet
        );
        tln!("{}", truncate_display(&header, width));

        let rows = render_hand_cards_clamped(&hand.cards, false, max_player_cards);
        for row in &rows {
            tln!("    {}", row);
        }
        tln!();
    }

    // ── Message ───────────────────────────────────────────────────────────────
    tln!("{}", "─".repeat(width));
    if !message.is_empty() {
        for chunk in wrap_text(message, width.saturating_sub(2)) {
            tln!("  {}", chunk);
        }
        tln!("{}", "─".repeat(width));
    }

    let _ = out.flush();
}

pub fn render_betting_ui(
    bankroll: &Bankroll,
    current_bet: u32,
    settings: &TableSettings,
    message: &str,
) {
    let mut out = stdout();
    execute!(out, terminal::Clear(ClearType::All), cursor::MoveTo(0, 0)).unwrap_or(());

    let width = terminal_width();
    tln!("{}", "─".repeat(width));
    tln!("  ♠ BLACKJACK — PLACE YOUR BET ♠");
    tln!("{}", "─".repeat(width));
    tln!("  Balance: ${}", bankroll.balance);
    tln!("  Current Bet: ${}", current_bet);
    tln!(
        "  Min: ${:<10} Max: ${}",
        settings.min_bet,
        settings.max_bet
    );
    tln!("{}", "─".repeat(width));
    tln!("  Controls:");
    tln!("    ↑/↓     Increase/Decrease bet by ${}", settings.min_bet);
    tln!("    ←/→     Halve/Double bet");
    tln!("    Enter   Deal");
    tln!("    Q       Quit");
    if !message.is_empty() {
        tln!("{}", "─".repeat(width));
        for chunk in wrap_text(message, width.saturating_sub(2)) {
            tln!("  {}", chunk);
        }
    }
    tln!("{}", "─".repeat(width));
    let _ = out.flush();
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
        if can_double { "  [D]ouble" } else { "" },
        if can_split { "  [P]split" } else { "" },
        if can_insurance { "  [I]nsurance" } else { "" },
        if can_surrender { "  [R]surrender" } else { "" },
    );
    tln!("{}", truncate_display(&bar, width));
}

/// Word-wrap `text` so each piece is at most `max_width` display columns.
fn wrap_text(text: &str, max_width: usize) -> Vec<&str> {
    if max_width == 0 || display_width(text) <= max_width {
        return vec![text];
    }
    let mut lines = Vec::new();
    let mut start = 0;
    while start < text.len() {
        let end = {
            let mut byte_end = text.len();
            for (col, (pos, _)) in text[start..].char_indices().enumerate() {
                if col >= max_width {
                    byte_end = start + pos;
                    break;
                }
            }
            byte_end
        };
        // Break at a space if possible.
        let break_at = if end == text.len() {
            end
        } else {
            text[start..end]
                .rfind(' ')
                .map(|p| start + p)
                .unwrap_or(end)
        };
        lines.push(text[start..break_at].trim_end());
        start = break_at + text[break_at..].chars().next().map_or(1, |c| c.len_utf8());
    }
    lines
}

#[allow(dead_code)]
pub fn print_colored(text: &str, color: Color) {
    let mut out = stdout();
    queue!(out, SetForegroundColor(color), Print(text), ResetColor,).unwrap_or(());
    out.flush().unwrap_or(());
}

#[allow(dead_code)]
pub fn print_separator(width: usize) {
    tln!("{}", "─".repeat(width));
}
