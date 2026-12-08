use rand::rng;
use rand::seq::SliceRandom;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Suit {
    Hearts,
    Diamonds,
    Clubs,
    Spades,
}

impl Suit {
    pub fn symbol(&self) -> &'static str {
        match self {
            Suit::Hearts => "♥",
            Suit::Diamonds => "♦",
            Suit::Clubs => "♣",
            Suit::Spades => "♠",
        }
    }

    pub fn is_red(&self) -> bool {
        matches!(self, Suit::Hearts | Suit::Diamonds)
    }

    pub fn all() -> [Suit; 4] {
        [Suit::Hearts, Suit::Diamonds, Suit::Clubs, Suit::Spades]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Rank {
    Ace,
    Two,
    Three,
    Four,
    Five,
    Six,
    Seven,
    Eight,
    Nine,
    Ten,
    Jack,
    Queen,
    King,
}

impl Rank {
    pub fn value(&self) -> u8 {
        match self {
            Rank::Ace => 11, // Ace starts as 11; hand scoring demotes if bust
            Rank::Two => 2,
            Rank::Three => 3,
            Rank::Four => 4,
            Rank::Five => 5,
            Rank::Six => 6,
            Rank::Seven => 7,
            Rank::Eight => 8,
            Rank::Nine => 9,
            Rank::Ten | Rank::Jack | Rank::Queen | Rank::King => 10,
        }
    }

    pub fn display(&self) -> &'static str {
        match self {
            Rank::Ace => "A",
            Rank::Two => "2",
            Rank::Three => "3",
            Rank::Four => "4",
            Rank::Five => "5",
            Rank::Six => "6",
            Rank::Seven => "7",
            Rank::Eight => "8",
            Rank::Nine => "9",
            Rank::Ten => "10",
            Rank::Jack => "J",
            Rank::Queen => "Q",
            Rank::King => "K",
        }
    }

    pub fn all() -> [Rank; 13] {
        [
            Rank::Ace,
            Rank::Two,
            Rank::Three,
            Rank::Four,
            Rank::Five,
            Rank::Six,
            Rank::Seven,
            Rank::Eight,
            Rank::Nine,
            Rank::Ten,
            Rank::Jack,
            Rank::Queen,
            Rank::King,
        ]
    }
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct Card {
    pub rank: Rank,
    pub suit: Suit,
}

impl Card {
    pub fn new(rank: Rank, suit: Suit) -> Self {
        Card { rank, suit }
    }

    pub fn value(&self) -> u8 {
        self.rank.value()
    }

    pub fn is_ace(&self) -> bool {
        self.rank == Rank::Ace
    }

    #[allow(dead_code)]
    pub fn is_ten_value(&self) -> bool {
        self.rank.value() == 10
    }
}

pub struct Deck {
    cards: Vec<Card>,
    num_decks: u8,
    dealt: usize,
}

impl Deck {
    pub fn new(num_decks: u8) -> Self {
        let mut deck = Deck {
            cards: Vec::new(),
            num_decks,
            dealt: 0,
        };
        deck.build();
        deck.shuffle();
        deck
    }

    fn build(&mut self) {
        self.cards.clear();
        for _ in 0..self.num_decks {
            for suit in Suit::all() {
                for rank in Rank::all() {
                    self.cards.push(Card::new(rank, suit));
                }
            }
        }
        self.dealt = 0;
    }

    pub fn shuffle(&mut self) {
        let mut rng = rng();
        self.cards.shuffle(&mut rng);
        self.dealt = 0;
    }

    pub fn deal(&mut self) -> Option<Card> {
        if self.dealt >= self.cards.len() {
            return None;
        }
        let card = self.cards[self.dealt];
        self.dealt += 1;
        Some(card)
    }

    pub fn needs_reshuffle(&self) -> bool {
        let total = self.cards.len();
        let penetration = self.dealt as f64 / total as f64;
        penetration >= 0.75
    }

    pub fn reshuffle_if_needed(&mut self) {
        if self.needs_reshuffle() {
            self.build();
            self.shuffle();
        }
    }

    #[allow(dead_code)]
    pub fn cards_remaining(&self) -> usize {
        self.cards.len() - self.dealt
    }
}
