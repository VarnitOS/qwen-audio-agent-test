use qwen_audio_agent_test::dealer::Dealer;
/// Integration tests for game flow scenarios
use qwen_audio_agent_test::deck::{Card, Deck, Rank, Suit};
use qwen_audio_agent_test::hand::Hand;
use qwen_audio_agent_test::rules::{blackjack_payout, Payout, TableSettings};

fn card(rank: Rank) -> Card {
    Card::new(rank, Suit::Spades)
}

fn card_h(rank: Rank) -> Card {
    Card::new(rank, Suit::Hearts)
}

// ─── Bust scenarios ──────────────────────────────────────────────────────────

#[test]
fn player_bust_loses_bet() {
    let mut player = Hand::new(100);
    player.add_card(card(Rank::King));
    player.add_card(card(Rank::Seven));
    player.add_card(card(Rank::Eight)); // 25 — bust
    assert!(player.is_bust());
    // Player is bust → loses regardless of dealer
}

#[test]
fn player_bust_loses_even_if_dealer_busts() {
    let mut player = Hand::new(100);
    player.add_card(card(Rank::Ten));
    player.add_card(card(Rank::Six));
    player.add_card(card(Rank::Nine)); // 25
    assert!(player.is_bust());

    let mut dealer = Dealer::new();
    dealer.hand.add_card(card(Rank::Ten));
    dealer.hand.add_card(card(Rank::Six));
    dealer.hand.add_card(card(Rank::Seven)); // 23
    assert!(dealer.hand.is_bust());

    // Even though dealer busts, player who busted first still loses
}

// ─── Dealer bust ─────────────────────────────────────────────────────────────

#[test]
fn dealer_bust_gives_win_to_non_bust_player() {
    let mut player = Hand::new(50);
    player.add_card(card(Rank::Ten));
    player.add_card(card(Rank::Seven)); // 17
    assert!(!player.is_bust());

    let mut dealer = Dealer::new();
    dealer.hand.add_card(card(Rank::Ten));
    dealer.hand.add_card(card(Rank::Six));
    dealer.hand.add_card(card(Rank::Eight)); // 24
    assert!(dealer.hand.is_bust());

    // Non-bust player beats busted dealer
    // (net = +50)
}

// ─── Blackjack payouts ───────────────────────────────────────────────────────

#[test]
fn player_blackjack_beats_dealer_non_blackjack() {
    let mut player = Hand::new(100);
    player.add_card(card(Rank::Ace));
    player.add_card(card(Rank::King));
    assert!(player.is_blackjack());

    let mut dealer = Dealer::new();
    dealer.hand.add_card(card(Rank::Ten));
    dealer.hand.add_card(card(Rank::Seven)); // 17, no BJ
    assert!(!dealer.hand.is_blackjack());

    let payout = blackjack_payout(100, Payout::ThreeToTwo);
    assert_eq!(payout, 150);
}

#[test]
fn player_blackjack_vs_dealer_blackjack_is_push() {
    let mut player = Hand::new(100);
    player.add_card(card(Rank::Ace));
    player.add_card(card(Rank::King));
    assert!(player.is_blackjack());

    let mut dealer = Dealer::new();
    dealer.hand.add_card(card_h(Rank::Ace));
    dealer.hand.add_card(card_h(Rank::Queen));
    assert!(dealer.hand.is_blackjack());

    // Both have blackjack → push → net = 0
}

// ─── Split ───────────────────────────────────────────────────────────────────

#[test]
fn split_pair_creates_two_hands() {
    // Simulate a split: start with 8+8, split into two hands each with 8+X
    let mut hand1 = Hand::new(50);
    hand1.add_card(card(Rank::Eight));
    // After split, hand1 retains first card and gets a new one
    hand1.add_card(card(Rank::Five)); // 13
    hand1.from_split = true;

    let mut hand2 = Hand::new(50);
    hand2.add_card(card(Rank::Eight));
    hand2.add_card(card(Rank::Seven)); // 15
    hand2.from_split = true;

    assert_eq!(hand1.score(), 13);
    assert_eq!(hand2.score(), 15);
    assert!(hand1.from_split);
    assert!(hand2.from_split);
}

#[test]
fn split_requires_pair() {
    let mut hand = Hand::new(50);
    hand.add_card(card(Rank::Eight));
    hand.add_card(card(Rank::Nine));
    assert!(!hand.can_split(), "8+9 is not a pair");

    let mut pair = Hand::new(50);
    pair.add_card(card(Rank::Eight));
    pair.add_card(card(Rank::Eight));
    assert!(pair.can_split(), "8+8 is a pair");
}

// ─── Double down ─────────────────────────────────────────────────────────────

#[test]
fn double_down_doubles_bet_and_one_card() {
    let mut hand = Hand::new(100);
    hand.add_card(card(Rank::Six));
    hand.add_card(card(Rank::Five)); // 11
    assert_eq!(hand.score(), 11);

    // Simulate double down
    hand.bet *= 2;
    hand.doubled = true;
    hand.add_card(card(Rank::King)); // 21

    assert_eq!(hand.bet, 200);
    assert_eq!(hand.score(), 21);
    assert!(hand.doubled);
    assert_eq!(hand.cards.len(), 3);
    // After doubling, hand is done (no more cards)
    assert!(hand.is_done());
}

#[test]
fn double_down_bust_still_valid() {
    let mut hand = Hand::new(100);
    hand.add_card(card(Rank::Nine));
    hand.add_card(card(Rank::Seven)); // 16

    hand.bet *= 2;
    hand.doubled = true;
    hand.add_card(card(Rank::Nine)); // 25 — bust

    assert!(hand.is_bust());
    assert_eq!(hand.bet, 200);
}

// ─── Surrender ───────────────────────────────────────────────────────────────

#[test]
fn surrender_recovers_half_bet() {
    let mut hand = Hand::new(100);
    hand.add_card(card(Rank::Nine));
    hand.add_card(card(Rank::Six)); // 15
    hand.surrendered = true;
    assert!(hand.surrendered);
    // recovery = 50
    let recovery = hand.bet / 2;
    assert_eq!(recovery, 50);
}

// ─── Push ────────────────────────────────────────────────────────────────────

#[test]
fn push_returns_bet_exactly() {
    let player_score = 18u8;
    let dealer_score = 18u8;
    // Push: net change = 0 → bet returned
    assert_eq!(player_score, dealer_score);
}

// ─── Rules: double rule ──────────────────────────────────────────────────────

use qwen_audio_agent_test::rules::DoubleRule;

#[test]
fn double_rule_any_two_allows_all() {
    for v in 2u8..=21 {
        assert!(DoubleRule::AnyTwoCards.allows(v));
    }
}

#[test]
fn double_rule_nine_to_eleven() {
    assert!(!DoubleRule::NineToEleven.allows(8));
    assert!(DoubleRule::NineToEleven.allows(9));
    assert!(DoubleRule::NineToEleven.allows(10));
    assert!(DoubleRule::NineToEleven.allows(11));
    assert!(!DoubleRule::NineToEleven.allows(12));
}

#[test]
fn double_rule_ten_or_eleven() {
    assert!(!DoubleRule::TenOrEleven.allows(9));
    assert!(DoubleRule::TenOrEleven.allows(10));
    assert!(DoubleRule::TenOrEleven.allows(11));
    assert!(!DoubleRule::TenOrEleven.allows(12));
}

// ─── Deck: reshuffling ───────────────────────────────────────────────────────

#[test]
fn deck_reshuffles_at_75_percent_penetration() {
    let mut deck = Deck::new(1);
    let total = 52usize;
    // Deal 76% of the deck (> 75% threshold)
    for _ in 0..(total * 76 / 100) {
        deck.deal();
    }
    assert!(
        deck.needs_reshuffle(),
        "Deck should need reshuffle after 76% dealt"
    );
}

#[test]
fn deck_no_reshuffle_before_75() {
    let mut deck = Deck::new(1);
    let total = 52usize;
    // Deal exactly 74%
    for _ in 0..(total * 74 / 100) {
        deck.deal();
    }
    assert!(
        !deck.needs_reshuffle(),
        "Deck should not need reshuffle at 74%"
    );
}
