use thiserror::Error;

#[derive(Debug, Error, Clone, PartialEq)]
pub enum EngineError {
    #[error("command not valid in current phase: {0}")]
    InvalidPhase(String),
    #[error("seat {0} does not exist")]
    InvalidSeat(usize),
    #[error("action not allowed: {0}")]
    ActionNotAllowed(String),
    #[error("shoe exhausted")]
    ShoeExhausted,
    #[error("bet out of range: {0}")]
    BetOutOfRange(String),
}
