use crate::deck::Card;

#[derive(Debug, Clone)]
pub struct Hand {
    pub cards: Vec<Card>,
    pub bet: u32,
    pub doubled: bool,
    pub surrendered: bool,
    pub stood: bool,
    pub from_split: bool,
}

impl Hand {
    pub fn new(bet: u32) -> Self {
        Hand {
            cards: Vec::new(),
            bet,
            doubled: false,
            surrendered: false,
            stood: false,
            from_split: false,
        }
    }

    pub fn add_card(&mut self, card: Card) {
        self.cards.push(card);
    }

    /// Returns (value, is_soft)
    pub fn value(&self) -> (u8, bool) {
        let mut total: u16 = 0;
        let mut aces = 0u8;

        for card in &self.cards {
            if card.is_ace() {
                aces += 1;
                total += 11;
            } else {
                total += card.value() as u16;
            }
        }

        // Demote aces from 11 to 1 as needed
        let mut soft = aces > 0;
        while total > 21 && aces > 0 {
            total -= 10;
            aces -= 1;
        }
        // soft means at least one ace still counting as 11
        soft = soft && aces > 0 && total <= 21;

        (total.min(255) as u8, soft)
    }

    pub fn score(&self) -> u8 {
        self.value().0
    }

    pub fn is_soft(&self) -> bool {
        self.value().1
    }

    pub fn is_bust(&self) -> bool {
        self.score() > 21
    }

    pub fn is_blackjack(&self) -> bool {
        self.cards.len() == 2 && self.score() == 21
    }

    pub fn is_pair(&self) -> bool {
        if self.cards.len() != 2 {
            return false;
        }
        self.cards[0].rank == self.cards[1].rank
    }

    pub fn can_split(&self) -> bool {
        self.is_pair()
    }

    pub fn is_done(&self) -> bool {
        self.surrendered
            || self.stood
            || self.is_bust()
            || self.is_blackjack()
            || (self.doubled && self.cards.len() >= 3)
    }

    #[allow(dead_code)]
    pub fn card_count(&self) -> usize {
        self.cards.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deck::{Card, Rank, Suit};

    fn make_card(rank: Rank) -> Card {
        Card::new(rank, Suit::Spades)
    }

    #[test]
    fn test_ace_king_is_21() {
        let mut hand = Hand::new(10);
        hand.add_card(make_card(Rank::Ace));
        hand.add_card(make_card(Rank::King));
        assert_eq!(hand.score(), 21);
        assert!(hand.is_blackjack());
    }

    #[test]
    fn test_ace_king_five_is_16_not_blackjack() {
        let mut hand = Hand::new(10);
        hand.add_card(make_card(Rank::Ace));
        hand.add_card(make_card(Rank::King));
        hand.add_card(make_card(Rank::Five));
        assert_eq!(hand.score(), 16);
        assert!(!hand.is_blackjack());
    }
}
