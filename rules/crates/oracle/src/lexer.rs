//! Tokenizer. It keeps the byte offset of each token, so a refusal can show where it stopped.

use crate::ir::{Amount, Signed};

#[derive(Clone, Debug, PartialEq)]
pub enum Tok {
    /// Lowercased, with its original capitalisation kept as a flag (subtypes are capitalised).
    Word(String, bool),
    Num(i32),
    /// The inside of a `{...}` symbol.
    Sym(String),
    /// `+1/+1`
    Pt(Signed, Signed),
    /// `1/1`
    Stat(Amount, Amount),
    /// The card's own name.
    This,
    Punct(char),
}

pub const DASH: char = '\u{2014}';
pub const BULLET: char = '\u{2022}';

#[derive(Clone, Debug)]
pub struct Token {
    pub tok: Tok,
    pub at: usize,
}

/// Tokenizes `src`, where the card's own name was already replaced by `~`. Err is the offset of the
/// first character that has no place in Oracle text.
pub fn lex(src: &str) -> Result<Vec<Token>, usize> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(c) = src[i..].chars().next() {
        let at = i;
        let rest = &src[i..];
        let (tok, len) = match c {
            c if c.is_whitespace() => {
                i += c.len_utf8();
                continue;
            }
            '~' => (Tok::This, 1),
            '{' => {
                let end = rest.find('}').ok_or(at)?;
                (Tok::Sym(rest[1..end].to_string()), end + 1)
            }
            '+' | '-' | '\u{2212}' => match signed_pair(rest) {
                Some(x) => x,
                None => (Tok::Punct(if c == '+' { '+' } else { '-' }), c.len_utf8()),
            },
            c if c.is_ascii_digit() || c == 'X' => match stat(rest) {
                Some(x) => x,
                None if c == 'X' => word(rest),
                None => {
                    let n = digits(rest);
                    (Tok::Num(rest[..n].parse().map_err(|_| at)?), n)
                }
            },
            c if c.is_alphabetic() || c == '\'' => word(rest),
            ',' | '.' | ':' | ';' | '"' | '/' | DASH | BULLET => (Tok::Punct(c), c.len_utf8()),
            _ => return Err(at),
        };
        out.push(Token { tok, at });
        i += len;
    }
    Ok(out)
}

fn digits(s: &str) -> usize {
    s.bytes().take_while(u8::is_ascii_digit).count()
}

fn word(s: &str) -> (Tok, usize) {
    let len = s
        .char_indices()
        .find(|(_, c)| !(c.is_alphanumeric() || *c == '\'' || *c == '-' || *c == '!'))
        .map_or(s.len(), |(i, _)| i);
    let cap = s.starts_with(char::is_uppercase);
    (Tok::Word(s[..len].to_lowercase(), cap), len)
}

/// A number or X, not followed by more word characters.
fn amount(s: &str) -> Option<(Amount, usize)> {
    let n = digits(s);
    let (a, len) = if n > 0 {
        (Amount::N(s[..n].parse().ok()?), n)
    } else if s.starts_with('X') {
        (Amount::X, 1)
    } else {
        return None;
    };
    (!s[len..].starts_with(char::is_alphanumeric)).then_some((a, len))
}

fn stat(s: &str) -> Option<(Tok, usize)> {
    let (p, a) = amount(s)?;
    let rest = s[a..].strip_prefix('/')?;
    let (t, b) = amount(rest)?;
    Some((Tok::Stat(p, t), a + 1 + b))
}

fn signed(s: &str) -> Option<(Signed, usize)> {
    let c = s.chars().next()?;
    let minus = match c {
        '+' => false,
        '-' | '\u{2212}' => true,
        _ => return None,
    };
    let (a, len) = amount(&s[c.len_utf8()..])?;
    let v = match (a, minus) {
        (Amount::N(n), false) => Signed::N(n),
        (Amount::N(n), true) => Signed::N(-n),
        (Amount::X, false) => Signed::PlusX,
        (Amount::X, true) => Signed::MinusX,
    };
    Some((v, c.len_utf8() + len))
}

fn signed_pair(s: &str) -> Option<(Tok, usize)> {
    let (p, a) = signed(s)?;
    let (t, b) = signed(s[a..].strip_prefix('/')?)?;
    Some((Tok::Pt(p, t), a + 1 + b))
}
