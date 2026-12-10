use logos::Logos;
use std::ops::Range;

#[derive(Debug, Clone, PartialEq, Eq, Logos)]
// ascii + unicode whitespace: U+00A0 NBSP, U+3000 ideographic space
#[logos(skip r"[ \t\r\n\f\x{00A0}\x{3000}]+")]
// line comments: `--` until the end of the line.
// greedy matching is fine here: inputs are small programs.
#[logos(skip(r"--[^\n]*", allow_greedy = true))]
pub enum Token {
    #[token("let")]
    Let,
    #[token("if")]
    If,
    #[token("then")]
    Then,
    #[token("else")]
    Else,
    #[token("true")]
    True,
    #[token("false")]
    False,
    #[token("not")]
    Not,
    #[token("and")]
    And,
    #[token("or")]
    Or,
    #[token("(")]
    LeftParen,
    #[token(")")]
    RightParen,
    #[token("=")]
    Equals,
    #[token(",")]
    Comma,
    /// output/debug marker: `let @ f(x) = ...` or `let @a f(x) = ...`
    #[token("@")]
    At,
    /// copy-set separator in the output decorator: `let @a:2 f(x) = ...`
    #[token(":")]
    Colon,
    /// copy index after `:` in the output decorator: one or more ascii digits.
    /// ids like `a2` still lex as a single ident (longer match wins), so this
    /// token only appears where an ident can't start.
    #[regex(r"[0-9]+", |lex| lex.slice().to_string())]
    Number(String),
    /// identifiers start with an alphabetical char (unicode letters count),
    /// then can be any string of alphanumeric + underscore + prime
    #[regex(r"[\p{L}_][\p{L}\p{N}_']*", |lex| lex.slice().to_string())]
    Ident(String),
    /// this variant is never produced by the lexer.
    /// `tokenize` appends it at the end of the input,
    /// so the parser can treat EOF as a lookahead token.
    EOF,
}

#[derive(Debug)]
pub struct LexError {
    pub span: Range<usize>,
    pub found: String,
}

/// a token paired with its byte range in the source text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpannedToken {
    pub token: Token,
    pub span: Range<usize>,
}

/// tokenizes program source code `src` into a vec of tokens.
/// appends `Token::EOF` to the end of the stream.
pub fn tokenize(src: &str) -> Result<Vec<SpannedToken>, LexError> {
    let mut toks = Vec::new();
    let mut lexer = Token::lexer(src);
    while let Some(result) = lexer.next() {
        let span = lexer.span();
        match result {
            Ok(token) => toks.push(SpannedToken { token, span }),
            Err(_) => {
                return Err(LexError {
                    span: span.clone(),
                    found: src[span].to_string(),
                });
            }
        }
    }
    toks.push(SpannedToken {
        token: Token::EOF,
        span: src.len()..src.len(),
    });
    Ok(toks)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Token::*;

    /// lexes `src` and returns just the token sequence (always ends with EOF).
    fn toks(src: &str) -> Vec<Token> {
        tokenize(src)
            .expect("lex error")
            .into_iter()
            .map(|s| s.token)
            .collect()
    }

    #[test]
    fn empty_program() {
        assert_eq!(toks(""), [EOF]);
    }

    #[test]
    fn full_program() {
        assert_eq!(
            toks("let f(x, y) = if x then f(y, false) else true"),
            [
                Let,
                Ident("f".into()),
                LeftParen,
                Ident("x".into()),
                Comma,
                Ident("y".into()),
                RightParen,
                Equals,
                If,
                Ident("x".into()),
                Then,
                Ident("f".into()),
                LeftParen,
                Ident("y".into()),
                Comma,
                False,
                RightParen,
                Else,
                True,
                EOF,
            ]
        );
    }

    #[test]
    fn nested_if() {
        assert_eq!(
            toks("if true then if false then true else false else true"),
            [
                If, True, Then, If, False, Then, True, Else, False, Else, True, EOF
            ]
        );
    }

    #[test]
    fn keyword_prefixes_lex_as_ident() {
        // the identifier regex always wins when it matches more characters
        assert_eq!(toks("letter"), [Ident("letter".into()), EOF]);
        assert_eq!(
            toks("iffy then true"),
            [Ident("iffy".into()), Then, True, EOF]
        );
        assert_eq!(toks("truest"), [Ident("truest".into()), EOF]);
        assert_eq!(toks("elsewhere"), [Ident("elsewhere".into()), EOF]);
    }

    #[test]
    fn valid_idents() {
        assert_eq!(toks("_x1"), [Ident("_x1".into()), EOF]);
        assert_eq!(toks("Foo9_bar"), [Ident("Foo9_bar".into()), EOF]);
    }

    #[test]
    fn punctuation_needs_no_whitespace() {
        assert_eq!(
            toks("f(x)"),
            [
                Ident("f".into()),
                LeftParen,
                Ident("x".into()),
                RightParen,
                EOF
            ]
        );
        assert_eq!(
            toks("((x))"),
            [
                LeftParen,
                LeftParen,
                Ident("x".into()),
                RightParen,
                RightParen,
                EOF
            ]
        );
    }

    #[test]
    fn at_lexes_as_its_own_token() {
        assert_eq!(toks("@"), [At, EOF]);
        // no `@ident` token — the decorator is always a separate token
        assert_eq!(toks("@a"), [At, Ident("a".into()), EOF]);
        assert_eq!(
            toks("let @a a'(x) = a(x)"),
            [
                Let,
                At,
                Ident("a".into()),
                Ident("a'".into()),
                LeftParen,
                Ident("x".into()),
                RightParen,
                Equals,
                Ident("a".into()),
                LeftParen,
                Ident("x".into()),
                RightParen,
                EOF,
            ]
        );
    }

    // --- copy-set decorator syntax: `@a:2` ---

    #[test]
    fn copy_suffix_lexes_as_colon_and_number() {
        assert_eq!(
            toks("a:2"),
            [Ident("a".into()), Colon, Number("2".into()), EOF]
        );
        // whitespace around the colon is irrelevant
        assert_eq!(
            toks("a : 12"),
            [Ident("a".into()), Colon, Number("12".into()), EOF]
        );
    }

    #[test]
    fn decorator_with_copy_suffix_lexes() {
        assert_eq!(
            toks("let @a:2 a2(x) = a(x)"),
            [
                Let,
                At,
                Ident("a".into()),
                Colon,
                Number("2".into()),
                Ident("a2".into()),
                LeftParen,
                Ident("x".into()),
                RightParen,
                Equals,
                Ident("a".into()),
                LeftParen,
                Ident("x".into()),
                RightParen,
                EOF,
            ]
        );
    }

    #[test]
    fn digits_inside_idents_still_win_over_number() {
        // the ident regex matches `a2` as one token (longer match)
        assert_eq!(toks("a2"), [Ident("a2".into()), EOF]);
        assert_eq!(toks("Foo9_bar"), [Ident("Foo9_bar".into()), EOF]);
    }

    #[test]
    fn leading_digits_lex_as_number_then_ident() {
        // an ident can't start with a digit, so `2abc` splits
        assert_eq!(toks("2abc"), [Number("2".into()), Ident("abc".into()), EOF]);
        // multi-digit runs stay together
        assert_eq!(toks("123"), [Number("123".into()), EOF]);
    }

    #[test]
    fn whitespace_kinds_are_skipped() {
        assert_eq!(
            toks("let\t\r\n\x0C f = true"),
            [Let, Ident("f".into()), Equals, True, EOF]
        );
    }

    #[test]
    fn comment_only_program() {
        assert_eq!(toks("-- hello"), [EOF]);
        assert_eq!(toks("--\n"), [EOF]);
        assert_eq!(toks("--\n\n-- another\n"), [EOF]);
    }

    #[test]
    fn trailing_comment_after_code() {
        assert_eq!(
            toks("let f(x) = true -- done"),
            [
                Let,
                Ident("f".into()),
                LeftParen,
                Ident("x".into()),
                RightParen,
                Equals,
                True,
                EOF
            ]
        );
        // no whitespace needed before the comment
        assert_eq!(toks("true--x"), [True, EOF]);
    }

    #[test]
    fn comment_between_tokens() {
        assert_eq!(
            toks("let f(x) = -- c\n  true"),
            [
                Let,
                Ident("f".into()),
                LeftParen,
                Ident("x".into()),
                RightParen,
                Equals,
                True,
                EOF
            ]
        );
    }

    #[test]
    fn comment_at_eof_without_newline() {
        assert_eq!(toks("true --"), [True, EOF]);
    }

    #[test]
    fn single_dash_is_lex_error() {
        let err = tokenize("-").expect_err("expected lex error");
        assert_eq!(err.found, "-");
        assert_eq!(err.span, 0..1);
    }

    #[test]
    fn reports_lex_error_with_absolute_span() {
        let err = tokenize("let f(x) = !").expect_err("expected lex error");
        assert_eq!(err.found, "!");
        assert_eq!(err.span, 11..12);
    }

    #[test]
    fn reports_lex_error_after_valid_tokens() {
        let err = tokenize("let f(x) = true\nlet g = %").expect_err("expected lex error");
        assert_eq!(err.found, "%");
        assert_eq!(err.span, 24..25);
    }

    #[test]
    fn spans_are_increasing_and_only_skip_whitespace() {
        let src = "let f ( x , y ) = if x then f ( y , false ) else true";
        let lexed = tokenize(src).expect("lex error");

        let mut prev_end = 0;
        for s in &lexed {
            assert!(s.span.start >= prev_end, "spans overlap: {:?}", s.span);
            // the skipped text between consecutive tokens must be whitespace only
            assert!(
                src[prev_end..s.span.start]
                    .bytes()
                    .all(|b| b.is_ascii_whitespace()),
                "non-whitespace skipped before {:?} at {:?}",
                s.token,
                s.span
            );
            prev_end = s.span.end;
        }
    }

    #[test]
    fn spans_slice_back_to_source_text() {
        let src = "let @a f(x) = if not b and a(x) or true then true else false";
        for st in tokenize(src).expect("lex error") {
            let text = &src[st.span.clone()];
            match st.token {
                Let => assert_eq!(text, "let"),
                If => assert_eq!(text, "if"),
                Then => assert_eq!(text, "then"),
                Else => assert_eq!(text, "else"),
                True => assert_eq!(text, "true"),
                False => assert_eq!(text, "false"),
                Not => assert_eq!(text, "not"),
                And => assert_eq!(text, "and"),
                Or => assert_eq!(text, "or"),
                LeftParen => assert_eq!(text, "("),
                RightParen => assert_eq!(text, ")"),
                Equals => assert_eq!(text, "="),
                Comma => assert_eq!(text, ","),
                At => assert_eq!(text, "@"),
                Colon => assert_eq!(text, ":"),
                Number(s) => assert_eq!(text, s),
                Ident(s) => assert_eq!(text, s),
                EOF => assert!(text.is_empty(), "EOF span at {:?} is not empty", st.span),
            }
        }
    }

    #[test]
    fn logical_connectives_lex_as_keywords() {
        assert_eq!(
            toks("not a and b or true"),
            [
                Not,
                Ident("a".into()),
                And,
                Ident("b".into()),
                Or,
                True,
                EOF
            ]
        );
    }

    #[test]
    fn connective_prefixes_lex_as_ident() {
        // like the other keywords, the identifier regex wins when it matches more chars
        assert_eq!(toks("andy"), [Ident("andy".into()), EOF]);
        assert_eq!(toks("orange"), [Ident("orange".into()), EOF]);
        assert_eq!(toks("nothing"), [Ident("nothing".into()), EOF]);
    }

    #[test]
    fn chained_not_lexes_as_separate_keywords() {
        assert_eq!(toks("not not x"), [Not, Not, Ident("x".into()), EOF]);
    }

    #[test]
    fn connectives_need_whitespace_only_before_an_ident() {
        // punctuation delimits a connective with no space, but `and`/`or`/`not`
        // still need a boundary before a following identifier (`andg` is one ident)
        assert_eq!(
            toks("f(x)and g(y)or h(z)"),
            [
                Ident("f".into()),
                LeftParen,
                Ident("x".into()),
                RightParen,
                And,
                Ident("g".into()),
                LeftParen,
                Ident("y".into()),
                RightParen,
                Or,
                Ident("h".into()),
                LeftParen,
                Ident("z".into()),
                RightParen,
                EOF,
            ]
        );
    }

    // --- unicode identifiers ---

    #[test]
    fn unicode_ident_lexes() {
        assert_eq!(
            toks("let 変数(x) = true"),
            [
                Let,
                Ident("変数".into()),
                LeftParen,
                Ident("x".into()),
                RightParen,
                Equals,
                True,
                EOF,
            ]
        );
    }

    #[test]
    fn keywords_still_win_over_unicode_ident() {
        // like ascii keywords, a keyword followed by a unicode letter is a
        // LONGER ident match, so it lexes as one ident (`letter` behaves the
        // same); a whitespace boundary keeps them separate
        assert_eq!(toks("let真"), [Ident("let真".into()), EOF]);
        assert_eq!(
            toks("ifあ then 変数"),
            [Ident("ifあ".into()), Then, Ident("変数".into()), EOF]
        );
        assert_eq!(
            toks("if あ then 変数"),
            [If, Ident("あ".into()), Then, Ident("変数".into()), EOF]
        );
    }

    #[test]
    fn unicode_ident_with_prime() {
        assert_eq!(toks("音'"), [Ident("音'".into()), EOF]);
    }

    #[test]
    fn mixed_script_ident() {
        // ascii letter + kanji + digit is a single identifier
        assert_eq!(toks("a変数1"), [Ident("a変数1".into()), EOF]);
        assert_eq!(toks("_x'変"), [Ident("_x'変".into()), EOF]);
    }

    #[test]
    fn ideographic_whitespace_is_skipped() {
        // U+3000 ideographic space, common in Japanese text
        assert_eq!(
            toks("let\u{3000}f(x)\u{3000}=\u{3000}true"),
            [
                Let,
                Ident("f".into()),
                LeftParen,
                Ident("x".into()),
                RightParen,
                Equals,
                True,
                EOF
            ]
        );
        // U+00A0 non-breaking space
        assert_eq!(
            toks("a\u{00A0}and\u{00A0}b"),
            [Ident("a".into()), And, Ident("b".into()), EOF]
        );
    }

    #[test]
    fn multibyte_lex_error_uses_byte_spans() {
        // U+FF1D FULLWIDTH EQUALS SIGN is 3 bytes in UTF-8; a classic IME
        // mistake. the span must be a byte range (9..12), not a char range
        let err = tokenize("let f(x) ＝ true").expect_err("expected lex error");
        assert_eq!(err.found, "＝");
        assert_eq!(err.span, 9..12);
    }

    #[test]
    fn spans_slice_back_with_unicode_source() {
        let src = "let 変数(x) = if 変数 then true else false";
        for st in tokenize(src).expect("lex error") {
            let text = &src[st.span.clone()];
            match st.token {
                Ident(s) => assert_eq!(text, s, "ident span misaligned: {text:?} vs {s:?}"),
                Let => assert_eq!(text, "let"),
                _ => {}
            }
        }
    }
}
