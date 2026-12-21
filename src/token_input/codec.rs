use crate::inputs::TokenSegment;
use crate::text::Token;

/// Converts an editor value to clipboard text and back.
#[derive(Debug, Clone, Copy)]
pub struct TokenCodec {
    /// Encodes a token.
    pub format: fn(&Token) -> String,
    /// Decodes clipboard text. Identities are normalized by the editor on insert.
    pub parse: fn(&str) -> Vec<TokenSegment>,
    /// Escapes plain text, given the following token when present.
    pub escape: Option<fn(&str, Option<&Token>) -> String>,
}

/// The standard mention codec used for paste, copy and form serialization.
#[doc(alias = "defaultCodec")]
pub const DEFAULT_CODEC: TokenCodec = TokenCodec {
    format,
    parse,
    escape: Some(escape_text),
};
impl Default for TokenCodec {
    fn default() -> Self {
        DEFAULT_CODEC
    }
}

impl TokenCodec {
    /// Encodes a sequence of text and tokens.
    #[must_use]
    pub fn encode(self, value: &[TokenSegment]) -> String {
        value
            .iter()
            .enumerate()
            .map(|(index, segment)| match segment {
                TokenSegment::Token(token) => (self.format)(token),
                TokenSegment::Text(text) => match self.escape {
                    Some(escape) => escape(
                        text,
                        match value.get(index + 1) {
                            Some(TokenSegment::Token(token)) => Some(token),
                            _ => None,
                        },
                    ),
                    None => text.clone(),
                },
            })
            .collect()
    }
}

fn escaped(text: &str, special: &[char]) -> String {
    let mut output = String::new();
    for ch in text.chars() {
        if ch == '\\' || special.contains(&ch) {
            output.push('\\');
        }
        output.push(ch);
    }
    output
}

fn format(token: &Token) -> String {
    format!(
        "[@{}]({}:{})",
        escaped(&token.label, &['[', ']']),
        token.r#type,
        escaped(&token.value, &['(', ')'])
    )
}

fn trailing_slashes(text: &str) -> usize {
    text.bytes().rev().take_while(|&byte| byte == b'\\').count()
}

fn escape_text(text: &str, next: Option<&Token>) -> String {
    let mut output = String::new();
    let mut parts = text.split("[@").peekable();
    while let Some(part) = parts.next() {
        output.push_str(part);
        if parts.peek().is_some() || next.is_some() {
            output.extend(std::iter::repeat_n('\\', trailing_slashes(part)));
        }
        if parts.peek().is_some() {
            output.push_str("\\[@");
        }
    }
    output
}

fn read_escaped(input: &str, close: char, forbidden: Option<char>) -> Option<(String, &str)> {
    let mut iter = input.char_indices();
    let mut text = String::new();
    while let Some((index, ch)) = iter.next() {
        if ch == close {
            return Some((text, &input[index + ch.len_utf8()..]));
        }
        if Some(ch) == forbidden {
            return None;
        }
        text.push(if ch == '\\' { iter.next()?.1 } else { ch });
    }
    None
}

fn read_token(input: &str) -> Option<(Token, &str)> {
    let (label, suffix) = read_escaped(input, ']', None)?;
    let suffix = suffix.strip_prefix('(')?;
    let (kind, suffix) = suffix.split_once(':')?;
    if kind.is_empty()
        || !kind
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
    {
        return None;
    }
    let (value, rest) = read_escaped(suffix, ')', Some('('))?;
    Some((
        Token {
            id: String::new(),
            r#type: kind.into(),
            value,
            label,
            ..Token::default()
        },
        rest,
    ))
}

fn parse(mut text: &str) -> Vec<TokenSegment> {
    let mut value = Vec::new();
    let mut plain = String::new();
    while let Some(at) = text.find("[@") {
        let before = &text[..at];
        let slashes = trailing_slashes(before);
        plain.push_str(&before[..before.len() - slashes]);
        plain.extend(std::iter::repeat_n('\\', slashes / 2));
        text = &text[at + 2..];
        if slashes.is_multiple_of(2)
            && let Some((token, rest)) = read_token(text)
        {
            if !plain.is_empty() {
                value.push(TokenSegment::Text(std::mem::take(&mut plain)));
            }
            value.push(TokenSegment::Token(token));
            text = rest;
        } else {
            plain.push_str("[@");
        }
    }
    plain.push_str(text);
    if !plain.is_empty() {
        value.push(TokenSegment::Text(plain));
    }
    value
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "token_input")))]
mod tests {
    use super::*;

    #[test]
    fn malformed_token_links_are_plain_text() {
        for text in ["[@open](type:val", "[@a](b c:d)"] {
            assert_eq!(parse(text), vec![TokenSegment::Text(text.into())]);
        }
    }

    #[test]
    fn long_backslash_runs_round_trip_before_a_token() {
        let value = vec![
            TokenSegment::Text(format!("{}x[@", "\\".repeat(200_000))),
            TokenSegment::Token(Token {
                id: String::new(),
                r#type: "mention".into(),
                value: "alice".into(),
                label: "Alice".into(),
                ..Token::default()
            }),
        ];
        let codec = TokenCodec::default();
        assert_eq!(parse(&codec.encode(&value)), value);
    }

    #[test]
    fn codec_preserves_literal_markup_escapes_and_unicode_metadata() {
        let value = vec![
            TokenSegment::Text(r"Literal \[@caption](kind:value)\".into()),
            TokenSegment::Token(Token {
                id: String::new(),
                r#type: "mention".into(),
                value: r"å\(one)".into(),
                label: r"新[しい]".into(),
                ..Token::default()
            }),
            TokenSegment::Text(r" trailing\".into()),
        ];
        let codec = TokenCodec::default();
        assert_eq!((codec.parse)(&codec.encode(&value)), value);
    }

    #[test]
    fn arbitrary_text_and_token_boundaries_round_trip_in_the_default_codec() {
        const ALPHABET: [&str; 15] = [
            "a", "b", " ", "\n", "[", "]", "(", ")", "@", "\\", ":", "é", "山", "[@", "\\[@",
        ];
        let mut seed = 42_u32;
        let mut pick = |limit: usize| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345) & 0x7fff_ffff;
            (seed as usize * limit) >> 31
        };
        fn text(pick: &mut impl FnMut(usize) -> usize) -> String {
            (0..pick(8))
                .map(|_| ALPHABET[pick(ALPHABET.len())])
                .collect()
        }
        for _ in 0..3000 {
            let mut document = Vec::new();
            for _ in 0..pick(6) {
                if pick(2) == 0 {
                    let s = text(&mut pick);
                    if let Some(TokenSegment::Text(last)) = document.last_mut() {
                        last.push_str(&s)
                    } else if !s.is_empty() {
                        document.push(TokenSegment::Text(s))
                    }
                } else {
                    let kind = ["mention", "file", "skill-run", "a_b"][pick(4)];
                    document.push(TokenSegment::Token(Token {
                        r#type: kind.into(),
                        value: text(&mut pick),
                        label: text(&mut pick),
                        ..Default::default()
                    }));
                }
            }
            let encoded = DEFAULT_CODEC.encode(&document);
            assert_eq!(parse(&encoded), document, "{encoded:?}");
        }
    }
}
