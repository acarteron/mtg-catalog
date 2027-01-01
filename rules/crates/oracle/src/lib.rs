//! Oracle text to a typed rules IR.
//!
//! The one invariant: a line is either understood IN FULL or refused. A card misread in silence is
//! worse than a card refused, so no rule may skip a token it does not know.

pub mod ir;
pub mod lexer;
pub mod parser;

pub use parser::{Face, Lexicon, ParseError, is_creature_type, parse_face};
