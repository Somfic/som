use som_base::Source;
use som_lexer::{Token, TokenKind, lex};
use std::sync::Arc;

fn test_lex(source: &str) -> Vec<Token> {
    lex(Arc::new(Source::from_raw(source)))
}

fn filter_whitespace(tokens: &[Token]) -> Vec<&Token> {
    tokens
        .iter()
        .filter(|t| t.kind != TokenKind::Whitespace)
        .collect()
}

#[test]
fn test_lex_keywords() {
    let tokens = test_lex("fn let if else");
    let non_ws = filter_whitespace(&tokens);
    assert_eq!(non_ws[0].kind, TokenKind::Fn);
    assert_eq!(non_ws[1].kind, TokenKind::Let);
    assert_eq!(non_ws[2].kind, TokenKind::If);
    assert_eq!(non_ws[3].kind, TokenKind::Else);
}

#[test]
fn test_lex_identifiers() {
    let tokens = test_lex("foo bar_baz x123");
    let non_ws = filter_whitespace(&tokens);
    assert_eq!(non_ws[0].kind, TokenKind::Ident);
    assert_eq!(&*non_ws[0].text, "foo");
    assert_eq!(non_ws[1].kind, TokenKind::Ident);
    assert_eq!(&*non_ws[1].text, "bar_baz");
}

#[test]
fn test_lex_integers() {
    let tokens = test_lex("123 456");
    let non_ws = filter_whitespace(&tokens);
    assert_eq!(non_ws[0].kind, TokenKind::Int);
    assert_eq!(&*non_ws[0].text, "123");
    assert_eq!(non_ws[1].kind, TokenKind::Int);
    assert_eq!(&*non_ws[1].text, "456");
}

#[test]
fn test_lex_operators() {
    let tokens = test_lex("+ - * / == != < >");
    let non_ws = filter_whitespace(&tokens);
    assert_eq!(non_ws[0].kind, TokenKind::Plus);
    assert_eq!(non_ws[1].kind, TokenKind::Minus);
    assert_eq!(non_ws[2].kind, TokenKind::Star);
    assert_eq!(non_ws[3].kind, TokenKind::Slash);
    assert_eq!(non_ws[4].kind, TokenKind::DoubleEquals);
    assert_eq!(non_ws[5].kind, TokenKind::NotEquals);
    assert_eq!(non_ws[6].kind, TokenKind::LessThan);
    assert_eq!(non_ws[7].kind, TokenKind::GreaterThan);
}

#[test]
fn test_spans() {
    let tokens = test_lex("fn add");
    assert_eq!(tokens[0].span.start_offset, 0);
    assert_eq!(tokens[0].span.length, 2); // "fn"
    assert_eq!(tokens[2].span.start_offset, 3);
    assert_eq!(tokens[2].span.length, 3); // "add"
}

#[test]
fn test_lex_float_literal() {
    let tokens = test_lex("3.14");
    let non_ws = filter_whitespace(&tokens);
    assert_eq!(non_ws[0].kind, TokenKind::Float);
    assert_eq!(&*non_ws[0].text, "3.14");
}

#[test]
fn test_lex_string_literal() {
    let tokens = test_lex("\"hello\"");
    let non_ws = filter_whitespace(&tokens);
    assert_eq!(non_ws[0].kind, TokenKind::Text);
    assert_eq!(&*non_ws[0].text, "\"hello\"");
}

#[test]
fn test_lex_less_equal() {
    let tokens = test_lex("<=");
    let non_ws = filter_whitespace(&tokens);
    assert_eq!(non_ws[0].kind, TokenKind::LessThanOrEqual);
}

#[test]
fn test_lex_greater_equal() {
    let tokens = test_lex(">=");
    let non_ws = filter_whitespace(&tokens);
    assert_eq!(non_ws[0].kind, TokenKind::GreaterThanOrEqual);
}

#[test]
fn test_lex_comments() {
    let tokens = test_lex("x // comment\ny");
    let non_ws = filter_whitespace(&tokens);
    assert_eq!(non_ws[0].kind, TokenKind::Ident);
    assert_eq!(&*non_ws[0].text, "x");
    assert_eq!(non_ws[1].kind, TokenKind::Comment);
    assert_eq!(non_ws[2].kind, TokenKind::Ident);
    assert_eq!(&*non_ws[2].text, "y");
}

#[test]
fn test_lex_empty_input() {
    let tokens = test_lex("");
    let non_ws = filter_whitespace(&tokens);
    assert_eq!(non_ws.len(), 1);
    assert_eq!(non_ws[0].kind, TokenKind::Eof);
}

#[test]
fn test_lex_keyword_prefix_ident() {
    let tokens = test_lex("letter");
    let non_ws = filter_whitespace(&tokens);
    assert_eq!(non_ws.len(), 2); // Ident + Eof
    assert_eq!(non_ws[0].kind, TokenKind::Ident);
    assert_eq!(&*non_ws[0].text, "letter");
}

#[test]
fn test_lex_modulo_operator() {
    let tokens = test_lex("%");
    let non_ws = filter_whitespace(&tokens);
    assert_eq!(non_ws[0].kind, TokenKind::Percentage);
}

#[test]
fn test_lex_arrow() {
    let tokens = test_lex("->");
    let non_ws = filter_whitespace(&tokens);
    assert_eq!(non_ws[0].kind, TokenKind::Arrow);
}

#[test]
fn test_lex_double_colon() {
    let tokens = test_lex("::");
    let non_ws = filter_whitespace(&tokens);
    assert_eq!(non_ws[0].kind, TokenKind::DoubleColon);
}

#[test]
fn test_lex_struct_keyword() {
    let tokens = test_lex("struct impl");
    let non_ws = filter_whitespace(&tokens);
    assert_eq!(non_ws[0].kind, TokenKind::Struct);
    assert_eq!(non_ws[1].kind, TokenKind::Impl);
}

#[test]
fn test_lex_while_keyword() {
    let tokens = test_lex("while for loop");
    let non_ws = filter_whitespace(&tokens);
    assert_eq!(non_ws[0].kind, TokenKind::While);
    assert_eq!(non_ws[1].kind, TokenKind::For);
    assert_eq!(non_ws[2].kind, TokenKind::Loop);
}

#[test]
fn test_lex_bool_literals() {
    let tokens = test_lex("true false");
    let non_ws = filter_whitespace(&tokens);
    assert_eq!(non_ws[0].kind, TokenKind::True);
    assert_eq!(non_ws[1].kind, TokenKind::False);
}

#[test]
fn test_lex_ampersand() {
    let tokens = test_lex("&");
    let non_ws = filter_whitespace(&tokens);
    assert_eq!(non_ws[0].kind, TokenKind::Ampersand);
}

#[test]
fn test_lex_all_delimiters() {
    let tokens = test_lex("( ) { } , ; : .");
    let non_ws = filter_whitespace(&tokens);
    assert_eq!(non_ws[0].kind, TokenKind::OpenParen);
    assert_eq!(non_ws[1].kind, TokenKind::CloseParen);
    assert_eq!(non_ws[2].kind, TokenKind::OpenBrace);
    assert_eq!(non_ws[3].kind, TokenKind::CloseBrace);
    assert_eq!(non_ws[4].kind, TokenKind::Comma);
    assert_eq!(non_ws[5].kind, TokenKind::Semicolon);
    assert_eq!(non_ws[6].kind, TokenKind::Colon);
    assert_eq!(non_ws[7].kind, TokenKind::Dot);
}

#[test]
fn positions_count_lines_and_characters() {
    let tokens = filter_whitespace(&test_lex("a\n  é b\nc"))
        .into_iter()
        .map(|t| (t.span.start.line, t.span.start.col))
        .collect::<Vec<_>>();
    // `é` is one character but two bytes; `b` is still in column 5.
    assert_eq!(&tokens[..4], [(1, 1), (2, 3), (2, 5), (3, 1)]);
}

#[test]
fn self_is_a_keyword_but_names_starting_with_it_are_not() {
    let tokens = test_lex("self selfish self_ prop Self Selfie");
    let kinds: Vec<TokenKind> = filter_whitespace(&tokens).iter().map(|t| t.kind).collect();
    assert_eq!(
        kinds,
        [
            TokenKind::SelfValue,
            TokenKind::Ident,
            TokenKind::Ident,
            TokenKind::Prop,
            TokenKind::SelfType,
            TokenKind::Ident,
            TokenKind::Eof
        ]
    );
}

#[test]
fn a_dot_after_no_value_is_short_for_self() {
    use TokenKind as K;
    let name = Some(K::Ident);
    assert!(K::is_self_dot(None, name));
    assert!(K::is_self_dot(Some(K::Equals), name));
    assert!(K::is_self_dot(Some(K::Star), name));
    assert!(K::is_self_dot(Some(K::CloseBrace), name));
    assert!(!K::is_self_dot(Some(K::Ident), name));
    assert!(!K::is_self_dot(Some(K::SelfValue), name));
    assert!(!K::is_self_dot(Some(K::CloseParen), name));
    assert!(!K::is_self_dot(Some(K::Equals), Some(K::Int)));
}

#[test]
fn keywords_are_tokens() {
    for &keyword in som_lexer::KEYWORDS {
        let tokens = som_lexer::lex(std::sync::Arc::new(som_base::Source::from_raw(keyword)));
        assert_ne!(
            tokens[0].kind,
            som_lexer::TokenKind::Ident,
            "{keyword} isn't a keyword"
        );
        assert_eq!(&*tokens[0].text, keyword);
    }
}

fn kinds_of(source: &str) -> Vec<(som_lexer::TokenKind, String)> {
    let tokens = som_lexer::lex(std::sync::Arc::new(som_base::Source::from_raw(source)));
    (tokens.iter())
        .filter(|t| !t.kind.is_trivia() && t.kind != som_lexer::TokenKind::Whitespace)
        .map(|t| (t.kind, t.text.to_string()))
        .collect()
}

fn is_keyword(source: &str, word: &str) -> bool {
    use som_lexer::TokenKind::{Any, Out, Type};
    let found = kinds_of(source);
    let (kind, _) = found.iter().find(|(_, text)| text == word).expect("the word is there");
    matches!(kind, Any | Out | Type)
}

#[test]
fn type_is_a_keyword_before_an_aliass_name() {
    assert!(is_keyword("type Meters = f32", "type"));
    assert!(is_keyword("pub type Meters = distinct f32", "type"));
    assert!(is_keyword("impl Iterator for Lines { type Item = string }", "type"));
    assert!(is_keyword("type @ident(name) = f32", "type"));
    assert!(is_keyword("type string = f32", "type"));
}

#[test]
fn type_is_a_name_elsewhere() {
    assert!(!is_keyword("fn socket(domain: i32, type: i32) {}", "type"));
    assert!(!is_keyword("fn type(x: i32) {}", "type"));
    assert!(!is_keyword("let type = 1", "type"));
    assert!(!is_keyword("event.type", "type"));
    assert!(!is_keyword("Event { type }", "type"));
    assert!(!is_keyword("type = 2", "type"));
    assert!(!is_keyword("type as i64", "type"));
    assert!(!is_keyword("type and other", "type"));
    assert!(!is_keyword("let y = type\nfoo()", "type"));
}

#[test]
fn any_and_out_are_keywords_before_a_name() {
    assert!(is_keyword("let x: any Shape = y", "any"));
    assert!(is_keyword("fn f(shape: &any Shape) {}", "any"));
    assert!(is_keyword("f(out total)", "out"));
    assert!(is_keyword("fn f(out total: i32) {}", "out"));
}

#[test]
fn any_and_out_are_names_elsewhere() {
    assert!(!is_keyword("let any = 1", "any"));
    assert!(!is_keyword("numbers.any(x => x > 2)", "any"));
    assert!(!is_keyword("flags.any()", "any"));
    assert!(!is_keyword("pub fn any<P>(self) {}", "any"));
    assert!(!is_keyword("let out = 1", "out"));
    assert!(!is_keyword("f(out)", "out"));
    assert!(!is_keyword("f(out, x)", "out"));
    assert!(!is_keyword("x = out + 1", "out"));
    // At the end of a line, so the name on the next one is a statement of its own.
    assert!(!is_keyword("let y = any\nfoo()", "any"));
    // `and`, `or` and the like are keywords, not names.
    assert!(!is_keyword("a.any and b", "any"));
}
