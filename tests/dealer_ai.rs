/// Integration tests for dealer AI hit/stand logic
use qwen_audio_agent_test::dealer::Dealer;

// ─── Core hit/stand rules ────────────────────────────────────────────────────

#[test]
fn dealer_hits_all_values_below_17() {
    for score in 1u8..17 {
        assert!(
            Dealer::should_hit(score, false, true),
            "Dealer should hit on hard {} (hits_soft17=true)",
            score
        );
        assert!(
            Dealer::should_hit(score, false, false),
            "Dealer should hit on hard {} (hits_soft17=false)",
            score
        );
        // Soft below 17 should also hit
        assert!(
            Dealer::should_hit(score, true, true),
            "Dealer should hit on soft {} (hits_soft17=true)",
            score
        );
        assert!(
            Dealer::should_hit(score, true, false),
            "Dealer should hit on soft {} (hits_soft17=false)",
            score
        );
    }
}

#[test]
fn dealer_stands_hard_17_regardless_of_setting() {
    assert!(
        !Dealer::should_hit(17, false, true),
        "Hard 17, hits_soft17=true  → stand"
    );
    assert!(
        !Dealer::should_hit(17, false, false),
        "Hard 17, hits_soft17=false → stand"
    );
}

#[test]
fn dealer_hits_soft_17_when_enabled() {
    assert!(
        Dealer::should_hit(17, true, true),
        "Soft 17, hits_soft17=true → hit"
    );
}

#[test]
fn dealer_stands_soft_17_when_disabled() {
    assert!(
        !Dealer::should_hit(17, true, false),
        "Soft 17, hits_soft17=false → stand"
    );
}

#[test]
fn dealer_stands_hard_18_to_21() {
    for score in 18u8..=21 {
        assert!(
            !Dealer::should_hit(score, false, true),
            "Dealer should stand on hard {}",
            score
        );
    }
}

#[test]
fn dealer_stands_soft_18_to_21() {
    for score in 18u8..=21 {
        assert!(
            !Dealer::should_hit(score, true, true),
            "Dealer should stand on soft {}",
            score
        );
        assert!(
            !Dealer::should_hit(score, true, false),
            "Dealer should stand on soft {}",
            score
        );
    }
}

// ─── Live dealer play through Deck ───────────────────────────────────────────

use qwen_audio_agent_test::deck::{Card, Deck, Rank, Suit};
use qwen_audio_agent_test::hand::Hand;
use qwen_audio_agent_test::rules::TableSettings;

fn card(rank: Rank) -> Card {
    Card::new(rank, Suit::Spades)
}

#[test]
fn dealer_play_stops_at_hard_17() {
    // Build a deck that always gives the dealer a 2 (so we can count cards)
    // Dealer starts with 10 + 7 = hard 17 → should stand immediately
    let mut dealer = Dealer::new();
    dealer.hand.add_card(card(Rank::Ten));
    dealer.hand.add_card(card(Rank::Seven));
    // dealer.hand has 17 hard; play() should not draw

    let mut deck = Deck::new(1);
    let mut settings = TableSettings::default();
    settings.dealer_hits_soft17 = false;
    dealer.play(&mut deck, &settings).expect("play failed");
    assert_eq!(dealer.hand.score(), 17);
    assert_eq!(dealer.hand.cards.len(), 2, "No extra card drawn on hard 17");
}

#[test]
fn dealer_play_hits_soft_17_when_enabled() {
    // Dealer has A + 6 = soft 17 → with hits_soft17=true must draw at least once
    let mut dealer = Dealer::new();
    dealer.hand.add_card(card(Rank::Ace));
    dealer.hand.add_card(card(Rank::Six));
    assert_eq!(dealer.hand.score(), 17);
    assert!(dealer.hand.is_soft());

    let mut deck = Deck::new(1);
    let mut settings = TableSettings::default();
    settings.dealer_hits_soft17 = true;
    dealer.play(&mut deck, &settings).expect("play failed");
    assert!(
        dealer.hand.cards.len() >= 3,
        "Dealer drew at least one card on soft 17"
    );
}

#[test]
fn dealer_play_stands_soft_17_when_disabled() {
    let mut dealer = Dealer::new();
    dealer.hand.add_card(card(Rank::Ace));
    dealer.hand.add_card(card(Rank::Six));

    let mut deck = Deck::new(1);
    let mut settings = TableSettings::default();
    settings.dealer_hits_soft17 = false;
    dealer.play(&mut deck, &settings).expect("play failed");
    assert_eq!(
        dealer.hand.cards.len(),
        2,
        "Dealer stood on soft 17 (rule disabled)"
    );
}

#[test]
fn dealer_play_draws_until_17() {
    // Dealer starts with 5 + 5 = 10 hard — must draw until >= 17
    let mut dealer = Dealer::new();
    dealer.hand.add_card(card(Rank::Five));
    dealer.hand.add_card(card(Rank::Five));
    assert_eq!(dealer.hand.score(), 10);

    let mut deck = Deck::new(6); // big deck, won't run out
    let settings = TableSettings::default();
    dealer.play(&mut deck, &settings).expect("play failed");
    let final_score = dealer.hand.score();
    assert!(
        final_score >= 17 || dealer.hand.is_bust(),
        "Dealer stopped at {} (must be >=17 or bust)",
        final_score
    );
}
