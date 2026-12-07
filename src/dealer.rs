use crate::deck::{Card, Deck};
use crate::hand::Hand;
use crate::rules::TableSettings;

pub struct Dealer {
    pub hand: Hand,
    pub hole_card_hidden: bool,
}

impl Dealer {
    pub fn new() -> Self {
        Dealer {
            hand: Hand::new(0),
            hole_card_hidden: true,
        }
    }

    pub fn reset(&mut self) {
        self.hand = Hand::new(0);
        self.hole_card_hidden = true;
    }

    #[allow(dead_code)]
    pub fn deal_initial(&mut self, deck: &mut Deck) -> Result<(), String> {
        let c1 = deck.deal().ok_or("Deck empty")?;
        let c2 = deck.deal().ok_or("Deck empty")?;
        self.hand.add_card(c1);
        self.hand.add_card(c2);
        Ok(())
    }

    pub fn upcard(&self) -> Option<&Card> {
        self.hand.cards.first()
    }

    pub fn shows_ace(&self) -> bool {
        self.upcard().map(|c| c.is_ace()).unwrap_or(false)
    }

    #[allow(dead_code)]
    pub fn has_blackjack(&self) -> bool {
        self.hand.is_blackjack()
    }

    pub fn reveal_hole(&mut self) {
        self.hole_card_hidden = false;
    }

    /// Dealer plays out their hand according to table rules.
    pub fn play(&mut self, deck: &mut Deck, settings: &TableSettings) -> Result<(), String> {
        self.hole_card_hidden = false;
        loop {
            let (score, is_soft) = self.hand.value();
            if score > 21 {
                break; // bust
            }
            if score > 17 {
                break; // stand on hard 18+
            }
            if score == 17 {
                if is_soft && settings.dealer_hits_soft17 {
                    // hit soft 17
                } else {
                    break; // stand on hard 17 or soft 17 (when not hitting soft17)
                }
            }
            // score < 17 or (score == 17 && soft && hits_soft17): hit
            let card = deck.deal().ok_or("Deck empty during dealer play")?;
            self.hand.add_card(card);
        }
        Ok(())
    }

    #[allow(dead_code)]
    /// Should dealer hit? (Used for AI logic testing)
    pub fn should_hit(score: u8, is_soft: bool, hits_soft17: bool) -> bool {
        if score < 17 {
            return true;
        }
        if score == 17 && is_soft && hits_soft17 {
            return true;
        }
        false
    }
}

impl Default for Dealer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dealer_hits_below_17() {
        assert!(Dealer::should_hit(16, false, true));
        assert!(Dealer::should_hit(16, false, false));
        assert!(Dealer::should_hit(14, true, false));
    }

    #[test]
    fn dealer_stands_hard_17() {
        assert!(!Dealer::should_hit(17, false, true));
        assert!(!Dealer::should_hit(17, false, false));
    }

    #[test]
    fn dealer_hits_soft_17_when_enabled() {
        assert!(Dealer::should_hit(17, true, true));
    }

    #[test]
    fn dealer_stands_soft_17_when_disabled() {
        assert!(!Dealer::should_hit(17, true, false));
    }

    #[test]
    fn dealer_stands_hard_18_plus() {
        assert!(!Dealer::should_hit(18, false, true));
        assert!(!Dealer::should_hit(21, false, true));
    }
}
