/// Integration tests for payout calculations

use qwen_audio_agent_test::rules::{
    blackjack_payout, insurance_payout, surrender_recovery, Payout,
};

// ─── Blackjack payouts ───────────────────────────────────────────────────────

#[test]
fn three_to_two_bet_100_wins_150() {
    assert_eq!(blackjack_payout(100, Payout::ThreeToTwo), 150);
}

#[test]
fn six_to_five_bet_100_wins_120() {
    assert_eq!(blackjack_payout(100, Payout::SixToFive), 120);
}

#[test]
fn even_money_bet_100_wins_100() {
    assert_eq!(blackjack_payout(100, Payout::EvenMoney), 100);
}

// ─── Insurance ───────────────────────────────────────────────────────────────

#[test]
fn insurance_pays_two_to_one() {
    // $50 insurance bet → $100 profit when dealer has BJ
    assert_eq!(insurance_payout(50), 100);
}

#[test]
fn insurance_payout_scales_with_bet() {
    assert_eq!(insurance_payout(25), 50);
    assert_eq!(insurance_payout(100), 200);
}

// ─── Surrender ───────────────────────────────────────────────────────────────

#[test]
fn surrender_recovers_half_bet() {
    assert_eq!(surrender_recovery(100), 50);
    assert_eq!(surrender_recovery(200), 100);
    assert_eq!(surrender_recovery(10), 5);
}

// ─── Edge cases ──────────────────────────────────────────────────────────────

#[test]
fn three_to_two_odd_bet_floors() {
    // $101 × 1.5 = $151.5 → floors to $151
    assert_eq!(blackjack_payout(101, Payout::ThreeToTwo), 151);
}

#[test]
fn six_to_five_odd_bet_floors() {
    // $101 × 1.2 = $121.2 → floors to $121
    assert_eq!(blackjack_payout(101, Payout::SixToFive), 121);
}

#[test]
fn payout_multipliers_are_correct() {
    assert!((Payout::ThreeToTwo.multiplier() - 1.5).abs() < f64::EPSILON);
    assert!((Payout::SixToFive.multiplier() - 1.2).abs() < f64::EPSILON);
    assert!((Payout::EvenMoney.multiplier() - 1.0).abs() < f64::EPSILON);
}
