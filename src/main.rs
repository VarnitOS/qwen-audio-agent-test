mod currency;
mod dealer;
mod deck;
mod game;
mod hand;
mod input;
mod rules;
mod ui;

use clap::Parser;
use currency::Bankroll;
use rules::TableSettings;

#[derive(Parser, Debug)]
#[command(name = "blackjack")]
#[command(about = "Terminal Blackjack — play in your terminal with full ASCII card rendering")]
#[command(version = "0.1.0")]
struct Cli {
    /// Show last 20 session summaries and exit
    #[arg(long)]
    history: bool,

    /// Reset bankroll to $1000 (prompts for confirmation)
    #[arg(long)]
    reset: bool,

    /// Set number of decks (1, 2, 4, 6, or 8)
    #[arg(long, value_name = "N")]
    decks: Option<u8>,

    /// Set blackjack payout: 32 (3:2), 65 (6:5), or ev (even)
    #[arg(long, value_name = "TYPE")]
    payout: Option<String>,

    /// Set minimum bet
    #[arg(long, value_name = "AMOUNT")]
    min_bet: Option<u32>,

    /// Set maximum bet
    #[arg(long, value_name = "AMOUNT")]
    max_bet: Option<u32>,
}

fn main() {
    let cli = Cli::parse();

    let (mut bankroll, is_first_run) = Bankroll::load();
    let mut settings = TableSettings::load();

    // Handle --history
    if cli.history {
        bankroll.print_history();
        return;
    }

    // Handle --reset
    if cli.reset {
        println!("Reset bankroll to $1000? This cannot be undone. Type 'yes' to confirm:");
        let mut input = String::new();
        if std::io::stdin().read_line(&mut input).is_ok() {
            if input.trim().eq_ignore_ascii_case("yes") {
                bankroll.reset();
                if let Err(e) = bankroll.save() {
                    eprintln!("Error saving bankroll: {}", e);
                } else {
                    println!("Bankroll reset to $1000.");
                }
            } else {
                println!("Reset cancelled.");
            }
        }
        return;
    }

    // Apply CLI setting overrides
    if let Some(decks) = cli.decks {
        let valid = [1u8, 2, 4, 6, 8];
        if valid.contains(&decks) {
            settings.num_decks = decks;
        } else {
            eprintln!("Invalid deck count. Use 1, 2, 4, 6, or 8.");
            std::process::exit(1);
        }
    }

    if let Some(ref payout_str) = cli.payout {
        match payout_str.as_str() {
            "32" | "3:2" => settings.blackjack_payout = rules::Payout::ThreeToTwo,
            "65" | "6:5" => settings.blackjack_payout = rules::Payout::SixToFive,
            "ev" | "even" => settings.blackjack_payout = rules::Payout::EvenMoney,
            other => {
                eprintln!("Unknown payout: '{}'. Use '32', '65', or 'ev'.", other);
                std::process::exit(1);
            }
        }
    }

    if let Some(min) = cli.min_bet {
        settings.min_bet = min;
    }
    if let Some(max) = cli.max_bet {
        settings.max_bet = max;
    }

    // Save settings if changed
    if cli.decks.is_some() || cli.payout.is_some() || cli.min_bet.is_some() || cli.max_bet.is_some()
    {
        if let Err(e) = settings.save() {
            eprintln!("Warning: could not save settings: {}", e);
        }
    }

    // First run: prompt for starting balance
    if is_first_run {
        println!("Welcome to Blackjack!");
        println!("Starting balance: $1000");
        println!("Your bankroll will be saved between sessions.");
        println!("Press Enter to start...");
        let mut _input = String::new();
        let _ = std::io::stdin().read_line(&mut _input);
    }

    // Start the game
    let mut game = game::Game::new(bankroll, settings);
    if let Err(e) = game.run() {
        // Make sure terminal is restored on error
        let _ = crossterm::terminal::disable_raw_mode();
        ui::show_cursor();
        eprintln!("Game error: {}", e);
        std::process::exit(1);
    }
}
