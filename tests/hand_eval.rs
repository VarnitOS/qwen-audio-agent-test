/// Integration tests for hand evaluation logic

use qwen_audio_agent_test::deck::{Card, Rank, Suit};
use qwen_audio_agent_test::hand::Hand;

fn card(rank: Rank) -> Card {
    Card::new(rank, Suit::Spades)
}

fn red_card(rank: Rank) -> Card {
    Card::new(rank, Suit::Hearts)
}

fn make_hand(ranks: &[Rank]) -> Hand {
    let mut h = Hand::new(10);
    for &r in ranks {
        h.add_card(card(r));
    }
    h
}

// ─── Basic value tests ───────────────────────────────────────────────────────

#[test]
fn ace_king_is_21() {
    let h = make_hand(&[Rank::Ace, Rank::King]);
    assert_eq!(h.score(), 21);
}

#[test]
fn ace_king_is_blackjack() {
    let h = make_hand(&[Rank::Ace, Rank::King]);
    assert!(h.is_blackjack());
}

#[test]
fn ace_king_five_is_16() {
    let h = make_hand(&[Rank::Ace, Rank::King, Rank::Five]);
    assert_eq!(h.score(), 16);
}

#[test]
fn ace_king_five_is_not_blackjack() {
    let h = make_hand(&[Rank::Ace, Rank::King, Rank::Five]);
    assert!(!h.is_blackjack());
}

// ─── Soft hand tests ─────────────────────────────────────────────────────────

#[test]
fn ace_six_is_soft_17() {
    let h = make_hand(&[Rank::Ace, Rank::Six]);
    let (val, soft) = h.value();
    assert_eq!(val, 17);
    assert!(soft, "Ace+6 should be soft 17");
}

#[test]
fn ace_six_eight_is_hard_15() {
    let h = make_hand(&[Rank::Ace, Rank::Six, Rank::Eight]);
    let (val, soft) = h.value();
    assert_eq!(val, 15);
    assert!(!soft, "Ace+6+8 = 15 hard (ace demoted to 1)");
}

// ─── Bust detection ──────────────────────────────────────────────────────────

#[test]
fn nine_seven_eight_is_bust() {
    let h = make_hand(&[Rank::Nine, Rank::Seven, Rank::Eight]);
    assert_eq!(h.score(), 24);
    assert!(h.is_bust());
}

// ─── Blackjack detection (exactly two cards = 21) ────────────────────────────

#[test]
fn blackjack_requires_exactly_two_cards() {
    let bj = make_hand(&[Rank::Ace, Rank::King]);
    assert!(bj.is_blackjack());

    let not_bj = make_hand(&[Rank::Ace, Rank::Five, Rank::Five]);
    assert_eq!(not_bj.score(), 21);
    assert!(!not_bj.is_blackjack(), "Three-card 21 is not a blackjack");
}

#[test]
fn ace_queen_is_blackjack() {
    let h = make_hand(&[Rank::Ace, Rank::Queen]);
    assert!(h.is_blackjack());
}

#[test]
fn ace_jack_is_blackjack() {
    let h = make_hand(&[Rank::Ace, Rank::Jack]);
    assert!(h.is_blackjack());
}

#[test]
fn ace_ten_is_blackjack() {
    let h = make_hand(&[Rank::Ace, Rank::Ten]);
    assert!(h.is_blackjack());
}

// ─── Multiple aces ───────────────────────────────────────────────────────────

#[test]
fn two_aces_nine_is_21() {
    // A + A + 9 → 11 + 1 + 9 = 21 (one ace = 11, one demoted to 1)
    let h = make_hand(&[Rank::Ace, Rank::Ace, Rank::Nine]);
    assert_eq!(h.score(), 21);
    // Exactly two cards? No, three. Not a blackjack.
    assert!(!h.is_blackjack());
}

#[test]
fn ace_ace_is_soft_12() {
    // A + A → 11 + 1 = 12 (soft)
    let h = make_hand(&[Rank::Ace, Rank::Ace]);
    let (val, soft) = h.value();
    assert_eq!(val, 12);
    assert!(soft);
}

#[test]
fn multiple_aces_dont_bust() {
    // A + A + A + A = 14 (11 + 1 + 1 + 1)
    let h = make_hand(&[Rank::Ace, Rank::Ace, Rank::Ace, Rank::Ace]);
    assert_eq!(h.score(), 14);
    assert!(!h.is_bust());
}

// ─── Pair detection ──────────────────────────────────────────────────────────

#[test]
fn same_rank_is_pair() {
    let h = make_hand(&[Rank::Eight, Rank::Eight]);
    assert!(h.is_pair());
}

#[test]
fn different_rank_not_pair() {
    let h = make_hand(&[Rank::Eight, Rank::Nine]);
    assert!(!h.is_pair());
}

#[test]
fn three_cards_not_pair() {
    let h = make_hand(&[Rank::Eight, Rank::Eight, Rank::Eight]);
    assert!(!h.is_pair());
}

// ─── Edge cases ──────────────────────────────────────────────────────────────

#[test]
fn ten_ten_is_20_not_blackjack() {
    let h = make_hand(&[Rank::Ten, Rank::Ten]);
    assert_eq!(h.score(), 20);
    assert!(!h.is_blackjack());
}

#[test]
fn suits_dont_affect_value() {
    let mut h = Hand::new(10);
    h.add_card(Card::new(Rank::Ace, Suit::Hearts));
    h.add_card(Card::new(Rank::King, Suit::Diamonds));
    assert_eq!(h.score(), 21);
    assert!(h.is_blackjack());
}
