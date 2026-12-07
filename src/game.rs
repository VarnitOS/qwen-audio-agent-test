use crossterm::terminal;

use crate::currency::Bankroll;
use crate::dealer::Dealer;
use crate::deck::Deck;
use crate::hand::Hand;
use crate::input::{read_action, GameAction};
use crate::rules::{blackjack_payout, insurance_payout, surrender_recovery, TableSettings};

/// Tracks insurance state for the current hand clearly.
#[derive(Debug, Clone, PartialEq)]
pub enum InsuranceState {
    /// Not yet offered (dealer does not show ace, or offer not reached yet).
    NotOffered,
    /// Offered to player; awaiting decision.
    Offered,
    /// Player declined.
    Declined,
    /// Player accepted with this bet amount.
    Taken(u32),
}
use crate::ui;

#[derive(Debug, Clone, PartialEq)]
pub enum GameState {
    Betting,
    Dealing,
    PlayerTurn,
    DealerTurn,
    Payout,
    GameOver,
}

pub struct Game {
    pub deck: Deck,
    pub dealer: Dealer,
    pub player_hands: Vec<Hand>,
    pub active_hand: usize,
    pub bankroll: Bankroll,
    pub settings: TableSettings,
    pub current_bet: u32,
    pub insurance_bet: InsuranceState,
    pub state: GameState,
    pub message: String,
    pub split_count: u8,
}

impl Game {
    pub fn new(bankroll: Bankroll, settings: TableSettings) -> Self {
        let deck = Deck::new(settings.num_decks);
        Game {
            deck,
            dealer: Dealer::new(),
            player_hands: Vec::new(),
            active_hand: 0,
            bankroll,
            settings,
            current_bet: 10,
            insurance_bet: InsuranceState::NotOffered,
            state: GameState::Betting,
            message: String::new(),
            split_count: 0,
        }
    }

    pub fn run(&mut self) -> Result<(), String> {
        // Enter raw mode for keyboard input
        terminal::enable_raw_mode().map_err(|e| e.to_string())?;
        ui::hide_cursor();

        let result = self.game_loop();

        // Always restore terminal
        terminal::disable_raw_mode().map_err(|e| e.to_string())?;
        ui::show_cursor();

        result
    }

    fn game_loop(&mut self) -> Result<(), String> {
        loop {
            match self.state.clone() {
                GameState::Betting => {
                    if !self.betting_phase()? {
                        break;
                    }
                }
                GameState::Dealing => {
                    self.deal_phase()?;
                }
                GameState::PlayerTurn => {
                    self.player_turn_phase()?;
                }
                GameState::DealerTurn => {
                    self.dealer_turn_phase()?;
                }
                GameState::Payout => {
                    self.payout_phase()?;
                }
                GameState::GameOver => {
                    break;
                }
            }
        }
        self.bankroll.finalize_session();
        self.bankroll.save().unwrap_or(());
        Ok(())
    }

    fn betting_phase(&mut self) -> Result<bool, String> {
        self.current_bet = self.settings.clamp_bet(self.current_bet);
        loop {
            ui::render_betting_ui(
                &self.bankroll,
                self.current_bet,
                &self.settings,
                &self.message,
            );
            self.message.clear();

            let action = read_action(5000);
            match action {
                GameAction::Quit => return Ok(false),
                GameAction::Confirm => {
                    if self.bankroll.can_bet(self.current_bet) {
                        self.state = GameState::Dealing;
                        return Ok(true);
                    } else {
                        self.message = format!("Insufficient balance! Need ${}", self.current_bet);
                    }
                }
                GameAction::BetIncrease => {
                    self.current_bet = self
                        .settings
                        .clamp_bet(self.current_bet + self.settings.min_bet);
                }
                GameAction::BetDecrease => {
                    self.current_bet = self
                        .settings
                        .clamp_bet(self.current_bet.saturating_sub(self.settings.min_bet));
                }
                GameAction::BetHalve => {
                    self.current_bet = self.settings.clamp_bet(self.current_bet / 2);
                }
                GameAction::BetDouble => {
                    self.current_bet = self.settings.clamp_bet(self.current_bet * 2);
                }
                _ => {}
            }
        }
    }

    fn deal_phase(&mut self) -> Result<(), String> {
        self.deck.reshuffle_if_needed();
        self.dealer.reset();
        self.player_hands.clear();
        self.active_hand = 0;
        self.insurance_bet = InsuranceState::NotOffered;
        self.split_count = 0;

        // Create player hand with bet
        let mut player_hand = Hand::new(self.current_bet);

        // Deal: player, dealer, player, dealer
        let c1 = self.deck.deal().ok_or("Deck empty")?;
        player_hand.add_card(c1);
        let d1 = self.deck.deal().ok_or("Deck empty")?;
        self.dealer.hand.add_card(d1);
        let c2 = self.deck.deal().ok_or("Deck empty")?;
        player_hand.add_card(c2);
        let d2 = self.deck.deal().ok_or("Deck empty")?;
        self.dealer.hand.add_card(d2);

        self.player_hands.push(player_hand);

        // Check for dealer blackjack after dealing
        // If dealer shows ace, offer insurance before resolving
        if self.dealer.shows_ace() {
            self.state = GameState::PlayerTurn; // will handle insurance in player turn
        } else if self.player_hands[0].is_blackjack() {
            self.state = GameState::Payout;
        } else {
            self.state = GameState::PlayerTurn;
        }

        Ok(())
    }

    fn player_turn_phase(&mut self) -> Result<(), String> {
        // Handle insurance offer: gated on dealer ace only (independent of surrender rules).
        if self.dealer.shows_ace() && self.insurance_bet == InsuranceState::NotOffered {
            self.insurance_bet = InsuranceState::Offered;
            let max_insurance = (self.current_bet / 2).max(1);
            if self.bankroll.can_bet(max_insurance) {
                self.message = format!(
                    "Dealer shows Ace. Insurance? [I] = ${} side bet, or press any other key to continue",
                    max_insurance
                );
                self.render(true);
                let action = read_action(10000);
                if action == GameAction::Insurance {
                    self.insurance_bet = InsuranceState::Taken(max_insurance);
                    self.message = "Insurance bet placed.".to_string();
                } else {
                    self.insurance_bet = InsuranceState::Declined;
                }
            } else {
                self.insurance_bet = InsuranceState::Declined;
            }
        }

        // Check immediate blackjack scenarios
        if self.player_hands.len() == 1 && self.player_hands[0].is_blackjack() {
            self.state = GameState::DealerTurn;
            return Ok(());
        }

        loop {
            if self.active_hand >= self.player_hands.len() {
                self.state = GameState::DealerTurn;
                return Ok(());
            }

            let hand_done = self.player_hands[self.active_hand].is_done();
            if hand_done {
                self.active_hand += 1;
                continue;
            }

            self.render(true);
            self.render_actions();

            let action = read_action(30000);
            match action {
                GameAction::Quit => {
                    self.state = GameState::GameOver;
                    return Ok(());
                }
                GameAction::Hit => {
                    self.do_hit()?;
                }
                GameAction::Stand => {
                    self.do_stand();
                }
                GameAction::Double => {
                    self.do_double()?;
                }
                GameAction::Split => {
                    self.do_split()?;
                }
                GameAction::Surrender => {
                    self.do_surrender();
                }
                _ => {}
            }

            if self.player_hands[self.active_hand].is_done() {
                self.active_hand += 1;
            }

            if self.active_hand >= self.player_hands.len() {
                self.state = GameState::DealerTurn;
                return Ok(());
            }
        }
    }

    fn do_hit(&mut self) -> Result<(), String> {
        let card = self.deck.deal().ok_or("Deck empty")?;
        self.player_hands[self.active_hand].add_card(card);
        if self.player_hands[self.active_hand].is_bust() {
            self.message = "BUST!".to_string();
        }
        Ok(())
    }

    fn do_stand(&mut self) {
        self.player_hands[self.active_hand].stood = true;
    }

    fn do_double(&mut self) -> Result<(), String> {
        let hand = &self.player_hands[self.active_hand];
        let hand_val = hand.score();
        let hand_bet = hand.bet;
        let from_split = hand.from_split;

        // Check double down rules
        let can_double_rule = self.settings.double_down.allows(hand_val);
        let can_double_after_split = !from_split || self.settings.double_after_split;

        if !can_double_rule || !can_double_after_split {
            self.message = "Double down not allowed here.".to_string();
            return Ok(());
        }

        if !self.bankroll.can_bet(hand_bet) {
            self.message = "Insufficient balance to double down.".to_string();
            return Ok(());
        }

        self.player_hands[self.active_hand].bet *= 2;
        self.player_hands[self.active_hand].doubled = true;
        let card = self.deck.deal().ok_or("Deck empty")?;
        self.player_hands[self.active_hand].add_card(card);
        Ok(())
    }

    fn do_split(&mut self) -> Result<(), String> {
        let hand = &self.player_hands[self.active_hand];

        if !hand.can_split() {
            self.message = "Cannot split — no pair.".to_string();
            return Ok(());
        }

        if self.split_count >= self.settings.max_splits {
            self.message = format!("Max splits ({}) reached.", self.settings.max_splits);
            return Ok(());
        }

        let hand_bet = hand.bet;
        if !self.bankroll.can_bet(hand_bet) {
            self.message = "Insufficient balance to split.".to_string();
            return Ok(());
        }

        // Check resplit aces rule
        let is_aces = self.player_hands[self.active_hand].cards[0].is_ace();
        if is_aces && self.player_hands[self.active_hand].from_split && !self.settings.resplit_aces
        {
            self.message = "Re-splitting aces not allowed.".to_string();
            return Ok(());
        }

        self.split_count += 1;

        // Take second card from current hand
        let second_card = self.player_hands[self.active_hand].cards.remove(1);

        // Deal one card to current hand
        let new_card1 = self.deck.deal().ok_or("Deck empty")?;
        self.player_hands[self.active_hand].add_card(new_card1);
        self.player_hands[self.active_hand].from_split = true;

        // If splitting aces, one card each (auto-stand)
        if is_aces {
            self.player_hands[self.active_hand].stood = true;
        }

        // Create new hand with the split card
        let mut new_hand = Hand::new(hand_bet);
        new_hand.add_card(second_card);
        new_hand.from_split = true;

        // Deal one card to new hand
        let new_card2 = self.deck.deal().ok_or("Deck empty")?;
        new_hand.add_card(new_card2);

        if is_aces {
            new_hand.stood = true;
        }

        // Insert new hand after active
        let insert_pos = self.active_hand + 1;
        self.player_hands.insert(insert_pos, new_hand);

        Ok(())
    }

    fn do_surrender(&mut self) {
        if !self.settings.late_surrender {
            self.message = "Surrender not allowed at this table.".to_string();
            return;
        }
        self.player_hands[self.active_hand].surrendered = true;
        self.message = "Surrendered — half bet returned.".to_string();
    }

    fn dealer_turn_phase(&mut self) -> Result<(), String> {
        // Check if all player hands are busted/surrendered — no need to play
        let all_busted = self
            .player_hands
            .iter()
            .all(|h| h.is_bust() || h.surrendered);

        self.dealer.reveal_hole();

        if !all_busted {
            self.dealer.play(&mut self.deck, &self.settings)?;
        }

        self.state = GameState::Payout;
        Ok(())
    }

    fn payout_phase(&mut self) -> Result<(), String> {
        self.dealer.reveal_hole();
        let dealer_score = self.dealer.hand.score();
        let dealer_bj = self.dealer.hand.is_blackjack();
        let dealer_bust = self.dealer.hand.is_bust();

        let mut total_net: i64 = 0;
        let mut results: Vec<String> = Vec::new();

        for hand in &self.player_hands {
            let bet = hand.bet as i64;

            if hand.surrendered {
                let recovery = surrender_recovery(hand.bet) as i64;
                total_net -= bet - recovery;
                results.push(format!("Surrendered: -${}", bet - recovery));
                continue;
            }

            if hand.is_bust() {
                total_net -= bet;
                results.push(format!("Bust: -${}", bet));
                continue;
            }

            let player_bj = hand.is_blackjack() && !hand.from_split;

            if player_bj && dealer_bj {
                // Push
                total_net += 0;
                results.push("Push (both blackjack)".to_string());
            } else if player_bj {
                // Player blackjack wins
                let profit = blackjack_payout(hand.bet, self.settings.blackjack_payout) as i64;
                total_net += profit;
                results.push(format!("Blackjack! +${}", profit));
            } else if dealer_bj {
                // Dealer blackjack wins
                total_net -= bet;
                results.push(format!("Dealer Blackjack: -${}", bet));
            } else if dealer_bust {
                total_net += bet;
                results.push(format!("Dealer bust, you win: +${}", bet));
            } else {
                let player_score = hand.score();
                if player_score > dealer_score {
                    total_net += bet;
                    results.push(format!(
                        "Win ({}vs{}): +${}",
                        player_score, dealer_score, bet
                    ));
                } else if player_score < dealer_score {
                    total_net -= bet;
                    results.push(format!(
                        "Lose ({}vs{}): -${}",
                        player_score, dealer_score, bet
                    ));
                } else {
                    total_net += 0;
                    results.push(format!("Push ({}): $0", player_score));
                }
            }
        }

        // Handle insurance
        if let InsuranceState::Taken(ins_bet) = self.insurance_bet {
            if dealer_bj {
                let ins_win = insurance_payout(ins_bet) as i64;
                total_net += ins_win;
                results.push(format!("Insurance pays: +${}", ins_win));
            } else {
                total_net -= ins_bet as i64;
                results.push(format!("Insurance lost: -${}", ins_bet));
            }
        }

        // Apply net to bankroll
        if total_net > 0 {
            self.bankroll.add_win(total_net);
        } else if total_net < 0 {
            self.bankroll.add_loss(-total_net);
        } else {
            self.bankroll.add_push();
        }

        // Build result message
        let summary = results.join(" | ");
        let net_str = if total_net >= 0 {
            format!("+${}", total_net)
        } else {
            format!("-${}", -total_net)
        };
        self.message = format!(
            "Result: {} | Net: {} | Balance: ${}",
            summary, net_str, self.bankroll.balance
        );

        self.render(false);
        self.show_result_and_wait();

        // Check bankroll
        if self.bankroll.balance <= 0 {
            self.message = "Out of money! Game over.".to_string();
            self.render(false);
            self.show_result_and_wait();
            self.state = GameState::GameOver;
        } else {
            self.state = GameState::Betting;
        }

        self.bankroll.save().unwrap_or(());
        Ok(())
    }

    fn show_result_and_wait(&mut self) {
        // Wait for a keypress to continue
        let _ = crate::input::wait_for_key();
    }

    fn render(&self, hide_dealer_hole: bool) {
        ui::render_table(
            &self.dealer.hand,
            &self.player_hands,
            self.active_hand,
            &self.bankroll,
            self.current_bet,
            &self.settings,
            &self.message,
            hide_dealer_hole && self.dealer.hole_card_hidden,
        );
    }

    fn render_actions(&self) {
        if self.active_hand >= self.player_hands.len() {
            return;
        }
        let hand = &self.player_hands[self.active_hand];
        let hand_val = hand.score();
        let from_split = hand.from_split;

        let can_double = hand.cards.len() == 2
            && self.settings.double_down.allows(hand_val)
            && (!from_split || self.settings.double_after_split)
            && self.bankroll.can_bet(hand.bet);

        let can_split = hand.can_split()
            && self.split_count < self.settings.max_splits
            && self.bankroll.can_bet(hand.bet);

        let can_surrender = self.settings.late_surrender && hand.cards.len() == 2 && !from_split;

        let can_insurance = self.dealer.shows_ace()
            && self.insurance_bet == InsuranceState::NotOffered
            && hand.cards.len() == 2;

        ui::render_action_bar(can_double, can_split, can_surrender, can_insurance);
    }
}
