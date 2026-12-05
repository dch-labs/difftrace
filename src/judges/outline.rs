//! Language recipes behind one seam: the outline of a file at the
//! pinned head, one line per symbol — kind, name, span — so a judge
//! sees structure the way `ast-grep outline` showed it to the reviewer.
//! Rust has a recipe; a language without one answers `recipe_for` with
//! `None` and the round continues. Tree-sitter can slot in behind the
//! same seam when a grammar is wanted; the Rust recipe here is a
//! hand-rolled scanner so the crate keeps its dependency floor.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Symbol {
    pub kind: String,
    pub name: String,
    pub start: u32,
    pub end: u32,
}

pub const RUST: &str = "rust";

#[must_use]
pub fn recipe_for(path: &str) -> Option<&'static str> {
    match std::path::Path::new(path)
        .extension()
        .and_then(|ext| ext.to_str())
    {
        Some("rs") => Some(RUST),
        _ => None,
    }
}

#[must_use]
pub fn outline(recipe: &str, source: &str) -> Vec<Symbol> {
    match recipe {
        RUST => rust_outline(source),
        _ => Vec::new(),
    }
}

#[must_use]
pub fn render(symbols: &[Symbol]) -> String {
    symbols
        .iter()
        .map(|symbol| {
            format!(
                "{} {} {}-{}",
                symbol.kind, symbol.name, symbol.start, symbol.end
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[derive(Debug, PartialEq, Eq)]
enum Token {
    Word(String),
    Punct(char),
}

struct Tok {
    token: Token,
    line: u32,
}

const ITEM_KINDS: [&str; 6] = ["fn", "struct", "enum", "trait", "mod", "type"];

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn at(chars: &[char], k: usize) -> Option<char> {
    chars.get(k).copied()
}

fn ahead(chars: &[char], k: usize, offset: usize) -> Option<char> {
    chars.get(k.saturating_add(offset)).copied()
}

fn word_chars(start: usize, end: usize, chars: &[char]) -> String {
    chars.get(start..end).unwrap_or_default().iter().collect()
}

fn lex(source: &str) -> Vec<Tok> {
    let chars: Vec<char> = source.chars().collect();
    let mut toks = Vec::new();
    let mut line = 1u32;
    let mut k = 0usize;
    while let Some(c) = at(&chars, k) {
        match c {
            '\n' => {
                line = line.saturating_add(1);
                k = k.saturating_add(1);
            }
            c if c.is_whitespace() => k = k.saturating_add(1),
            '/' if ahead(&chars, k, 1) == Some('/') => {
                while let Some(next) = at(&chars, k) {
                    k = k.saturating_add(1);
                    if next == '\n' {
                        line = line.saturating_add(1);
                        break;
                    }
                }
            }
            '/' if ahead(&chars, k, 1) == Some('*') => {
                let mut depth = 1u32;
                k = k.saturating_add(2);
                while depth > 0 {
                    let Some(next) = at(&chars, k) else { break };
                    if next == '/' && ahead(&chars, k, 1) == Some('*') {
                        depth = depth.saturating_add(1);
                        k = k.saturating_add(2);
                    } else if next == '*' && ahead(&chars, k, 1) == Some('/') {
                        depth = depth.saturating_sub(1);
                        k = k.saturating_add(2);
                    } else {
                        if next == '\n' {
                            line = line.saturating_add(1);
                        }
                        k = k.saturating_add(1);
                    }
                }
            }
            '"' => {
                k = k.saturating_add(1);
                while let Some(next) = at(&chars, k) {
                    k = k.saturating_add(1);
                    match next {
                        '\\' => {
                            if at(&chars, k) == Some('\n') {
                                line = line.saturating_add(1);
                            }
                            k = k.saturating_add(1);
                        }
                        '\n' => line = line.saturating_add(1),
                        '"' => break,
                        _ => {}
                    }
                }
            }
            'r' | 'b' if raw_string_ahead(&chars, k) => {
                let hashes = hashes_after(
                    &chars,
                    k.saturating_add(usize::from(c == 'b')).saturating_add(1),
                );
                k = k
                    .saturating_add(usize::from(c == 'b'))
                    .saturating_add(hashes)
                    .saturating_add(2);
                while let Some(next) = at(&chars, k) {
                    if next == '\n' {
                        line = line.saturating_add(1);
                    }
                    k = k.saturating_add(1);
                    if next == '"'
                        && (0..hashes).all(|offset| ahead(&chars, k, offset) == Some('#'))
                    {
                        k = k.saturating_add(hashes);
                        break;
                    }
                }
            }
            '\'' => {
                let literal =
                    matches!(ahead(&chars, k, 1), Some('\\')) || ahead(&chars, k, 2) == Some('\'');
                if literal {
                    k = k.saturating_add(1);
                    while let Some(next) = at(&chars, k) {
                        k = k.saturating_add(1);
                        match next {
                            '\\' => k = k.saturating_add(1),
                            '\'' => break,
                            _ => {}
                        }
                    }
                } else {
                    k = k.saturating_add(1);
                }
            }
            'r' if ahead(&chars, k, 1) == Some('#')
                && ahead(&chars, k, 2).is_some_and(is_word_char) =>
            {
                let start = k;
                k = k.saturating_add(2);
                while at(&chars, k).is_some_and(is_word_char) {
                    k = k.saturating_add(1);
                }
                toks.push(Tok {
                    token: Token::Word(word_chars(start, k, &chars)),
                    line,
                });
            }
            c if is_word_char(c) => {
                let start = k;
                while at(&chars, k).is_some_and(is_word_char) {
                    k = k.saturating_add(1);
                }
                toks.push(Tok {
                    token: Token::Word(word_chars(start, k, &chars)),
                    line,
                });
            }
            c => {
                toks.push(Tok {
                    token: Token::Punct(c),
                    line,
                });
                k = k.saturating_add(1);
            }
        }
    }
    toks
}

fn hashes_after(chars: &[char], k: usize) -> usize {
    let mut hashes = 0usize;
    while ahead(chars, k, hashes) == Some('#') {
        hashes = hashes.saturating_add(1);
    }
    hashes
}

fn raw_string_ahead(chars: &[char], k: usize) -> bool {
    let after_b = match at(chars, k) {
        Some('r') => k,
        Some('b') => k.saturating_add(1),
        _ => return false,
    };
    if at(chars, after_b) != Some('r') {
        return false;
    }
    let hashes = hashes_after(chars, after_b.saturating_add(1));
    ahead(chars, after_b, hashes.saturating_add(1)) == Some('"')
}

fn word_at(toks: &[Tok], index: usize) -> Option<&str> {
    match toks.get(index).map(|tok| &tok.token) {
        Some(Token::Word(word)) => Some(word),
        _ => None,
    }
}

fn is_punct(toks: &[Tok], index: usize, punct: char) -> bool {
    matches!(toks.get(index).map(|tok| &tok.token), Some(Token::Punct(p)) if *p == punct)
}

fn item_header(toks: &[Tok], index: usize) -> Option<(&'static str, String)> {
    let kind = word_at(toks, index)?;
    let named = |offset: usize| word_at(toks, index.saturating_add(offset)).map(str::to_owned);
    match kind {
        "fn" => named(1).map(|name| ("fn", name)),
        "union" => named(1)
            .filter(|_| {
                is_punct(
                    toks,
                    skip_where_clause(toks, skip_generics(toks, index.saturating_add(2))),
                    '{',
                )
            })
            .map(|name| ("union", name)),
        "const" => {
            let mut cursor = index.saturating_add(1);
            while matches!(
                word_at(toks, cursor),
                Some("unsafe" | "extern" | "async" | "const")
            ) {
                cursor = cursor.saturating_add(1);
            }
            let generic_parameter = matches!(
                toks.get(index.saturating_sub(1)).map(|tok| &tok.token),
                Some(Token::Punct('<' | ','))
            );
            match word_at(toks, cursor) {
                Some("fn") => None,
                Some(_)
                    if !generic_parameter
                        && cursor == index.saturating_add(1)
                        && is_punct(toks, cursor.saturating_add(1), ':') =>
                {
                    named(1).map(|name| ("const", name))
                }
                _ => None,
            }
        }
        "static" => {
            let (name_at, colon_at) = match named(1) {
                Some(name) if name == "mut" => (2, 3),
                Some(_) => (1, 2),
                None => return None,
            };
            is_punct(toks, index.saturating_add(colon_at), ':')
                .then(|| named(name_at).map(|name| ("static", name)))?
        }
        "macro_rules" if is_punct(toks, index.saturating_add(1), '!') => {
            named(2).map(|name| ("macro_rules", name))
        }
        "impl" if opens_item(toks, index) => {
            Some(("impl", impl_name(toks, index.saturating_add(1))))
        }
        other => {
            let kind = ITEM_KINDS.iter().copied().find(|item| *item == other)?;
            named(1).map(|name| (kind, name))
        }
    }
}

fn skip_generics(toks: &[Tok], index: usize) -> usize {
    if !is_punct(toks, index, '<') {
        return index;
    }
    let mut depth = 0u32;
    let mut groups = 0u32;
    let mut cursor = index;
    while let Some(tok) = toks.get(cursor) {
        match tok.token {
            Token::Punct('(' | '[' | '{') => groups = groups.saturating_add(1),
            Token::Punct(')' | ']' | '}') => groups = groups.saturating_sub(1),
            Token::Punct('<') if groups == 0 => depth = depth.saturating_add(1),
            Token::Punct('>') if groups == 0 && !is_punct(toks, cursor.saturating_sub(1), '-') => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return cursor.saturating_add(1);
                }
            }
            _ => {}
        }
        cursor = cursor.saturating_add(1);
    }
    cursor
}

fn skip_where_clause(toks: &[Tok], index: usize) -> usize {
    if word_at(toks, index) != Some("where") {
        return index;
    }
    let mut groups = 0u32;
    let mut cursor = index.saturating_add(1);
    while let Some(tok) = toks.get(cursor) {
        match tok.token {
            Token::Punct('(' | '[') => groups = groups.saturating_add(1),
            Token::Punct(')' | ']') => groups = groups.saturating_sub(1),
            Token::Punct('{' | ';') if groups == 0 => return cursor,
            _ => {}
        }
        cursor = cursor.saturating_add(1);
    }
    cursor
}

fn opens_item(toks: &[Tok], index: usize) -> bool {
    if index == 0 {
        return true;
    }
    match toks.get(index.saturating_sub(1)).map(|tok| &tok.token) {
        None | Some(Token::Punct('{' | '}' | ';' | ']')) => true,
        Some(Token::Word(word)) => matches!(word.as_str(), "unsafe" | "default"),
        _ => false,
    }
}

fn impl_name(toks: &[Tok], index: usize) -> String {
    let mut index = skip_generics(toks, index);
    let mut name = String::new();
    let mut previous_was_word = false;
    while let Some(tok) = toks.get(index) {
        match &tok.token {
            Token::Word(word) if word == "where" => break,
            Token::Word(word) => {
                if previous_was_word {
                    name.push(' ');
                }
                name.push_str(word);
                previous_was_word = true;
            }
            Token::Punct('{' | ';') => break,
            Token::Punct(punct) => {
                name.push(*punct);
                previous_was_word = false;
            }
        }
        index = index.saturating_add(1);
    }
    name
}

fn item_end(toks: &[Tok], index: usize, kind: &str) -> u32 {
    let own_line = toks.get(index).map_or(0, |tok| tok.line);
    let last_line = toks.last().map_or(own_line, |tok| tok.line);
    if matches!(kind, "const" | "static") {
        let (mut braces, mut parens, mut brackets) = (0u32, 0u32, 0u32);
        for tok in toks.get(index.saturating_add(1)..).unwrap_or_default() {
            match tok.token {
                Token::Punct('{') => braces = braces.saturating_add(1),
                Token::Punct('}') => braces = braces.saturating_sub(1),
                Token::Punct('(') => parens = parens.saturating_add(1),
                Token::Punct(')') => parens = parens.saturating_sub(1),
                Token::Punct('[') => brackets = brackets.saturating_add(1),
                Token::Punct(']') => brackets = brackets.saturating_sub(1),
                Token::Punct(';') if braces == 0 && parens == 0 && brackets == 0 => {
                    return tok.line;
                }
                _ => {}
            }
        }
        return last_line;
    }
    let mut groups = 0u32;
    let mut cursor = index.saturating_add(1);
    while let Some(tok) = toks.get(cursor) {
        match tok.token {
            Token::Punct('(' | '[') => groups = groups.saturating_add(1),
            Token::Punct(')' | ']') => groups = groups.saturating_sub(1),
            Token::Punct('<') if groups == 0 => {
                cursor = skip_generics(toks, cursor);
                continue;
            }
            Token::Punct('{') if groups == 0 => {
                let mut depth = 0u32;
                for tok in toks.get(cursor..).unwrap_or_default() {
                    match tok.token {
                        Token::Punct('{') => depth = depth.saturating_add(1),
                        Token::Punct('}') => {
                            depth = depth.saturating_sub(1);
                            if depth == 0 {
                                return tok.line;
                            }
                        }
                        _ => {}
                    }
                }
                return last_line;
            }
            Token::Punct(';') if groups == 0 => return tok.line,
            _ => {}
        }
        cursor = cursor.saturating_add(1);
    }
    own_line
}

#[must_use]
pub fn rust_outline(source: &str) -> Vec<Symbol> {
    let toks = lex(source);
    let mut symbols = Vec::new();
    for (index, tok) in toks.iter().enumerate() {
        let Token::Word(_) = tok.token else {
            continue;
        };
        let Some((kind, name)) = item_header(&toks, index) else {
            continue;
        };
        symbols.push(Symbol {
            kind: kind.to_owned(),
            name,
            start: tok.line,
            end: item_end(&toks, index, kind),
        });
    }
    symbols
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
//! module docs with a brace }
use std::fmt;

pub(crate) const MAX: u32 = 3;
static mut COUNTER: u32 = 0;

#[derive(Debug)]
pub struct Widget<T: Clone> {
    cb: fn(i32) -> i32,
    name: &'static str,
}

impl<T: Clone> Widget<T> {
    // a comment with { and }
    pub fn new(name: &'static str) -> Self {
        let text = \"brace { inside a string }\";
        let ch = '{';
        Self { cb: pass, name }
    }
    async fn refresh(&self) -> u32 { /* { */ 1 }
}

trait Shape {
    fn area(&self) -> u32;
    fn named(&self) -> String { String::from(\"shape\") }
}

mod tests {
    #[test]
    fn a_test() { assert_eq!(1, 1); }
}

type Callback = fn(i32) -> i32;
macro_rules! shout { ($e:expr) => { $e }; }
fn pass(x: i32) -> i32 { x }
";

    fn lines(source: &str, recipe: &str) -> Vec<String> {
        render(&outline(recipe, source))
            .lines()
            .map(str::to_owned)
            .collect()
    }

    #[test]
    fn the_rust_recipe_lists_symbols_with_kinds_and_spans() {
        assert_eq!(
            lines(SAMPLE, RUST),
            vec![
                "const MAX 4-4",
                "static COUNTER 5-5",
                "struct Widget 8-11",
                "impl Widget<T> 13-21",
                "fn new 15-19",
                "fn refresh 20-20",
                "trait Shape 23-26",
                "fn area 24-24",
                "fn named 25-25",
                "mod tests 28-31",
                "fn a_test 30-30",
                "type Callback 33-33",
                "macro_rules shout 34-34",
                "fn pass 35-35",
            ]
        );
    }

    #[test]
    fn a_type_position_fn_is_not_a_symbol() {
        let outline = rust_outline(SAMPLE);
        assert!(
            !outline.iter().any(|symbol| symbol.name.starts_with('(')),
            "fn in a field or alias type position names no item: {outline:?}"
        );
    }

    #[test]
    fn qualifiers_generics_and_where_clauses_do_not_hide_the_name() {
        let source = "\
impl<T: Clone + Send> Trait for Vec<T> where T: Debug {
    pub(crate) const unsafe extern \"C\" fn hook<T: Copy>(x: [u8; 4]) -> u8 { 0 }
    default fn provisional(&self) {}
}
";
        assert_eq!(
            lines(source, RUST),
            vec![
                "impl Trait for Vec<T> 1-4",
                "fn hook 2-2",
                "fn provisional 3-3",
            ]
        );
    }

    #[test]
    fn braces_inside_comments_strings_and_char_literals_never_move_a_span() {
        let source = "fn held() {\n    let s = \"}\", c = '{', r#\"} \"#;\n    // }\n    /* } { */\n}\nfn after() {}\n";
        assert_eq!(lines(source, RUST), vec!["fn held 1-5", "fn after 6-6"]);
    }

    #[test]
    fn a_byte_raw_string_with_hashes_keeps_its_braces_to_itself() {
        let source = "fn held() {\n    let s = br#\"} {\"#;\n}\nfn after() {}\n";
        assert_eq!(
            lines(source, RUST),
            vec!["fn held 1-3", "fn after 4-4"],
            "the hashes are counted after the br, so the body is skipped whole"
        );
        let plain = "fn held() {\n    let s = r#\"} {\"#;\n}\nfn after() {}\n";
        assert_eq!(lines(plain, RUST), vec!["fn held 1-3", "fn after 4-4"]);
        let unhashed = "fn held() {\n    let s = br\"} {\";\n}\nfn after() {}\n";
        assert_eq!(lines(unhashed, RUST), vec!["fn held 1-3", "fn after 4-4"]);
    }

    #[test]
    fn a_raw_identifier_is_one_name_and_never_opens_a_string() {
        let source =
            "fn pick(r#match: u8) -> u8 { r#match }\nfn next() { let r#type = 3; }\nfn last() {}\n";
        let outline = rust_outline(source);
        assert_eq!(
            lines(source, RUST),
            vec!["fn pick 1-1", "fn next 2-2", "fn last 3-3"]
        );
        assert!(
            !outline.iter().any(|symbol| symbol.name == "r"),
            "r#match lexes as one identifier, not as a dangling r: {outline:?}"
        );
    }

    #[test]
    fn an_escaped_newline_inside_a_string_still_counts_its_line() {
        let source = "fn a() {
    let s = \"x\
y\";
}
fn b() {}
";
        assert_eq!(
            lines(source, RUST),
            vec!["fn a 1-3", "fn b 4-4"],
            "the continuation line is a line"
        );
    }

    #[test]
    fn a_generic_union_is_a_symbol_and_a_raw_pointer_is_not_a_const() {
        let source = "union Slot<T: Copy> { value: T }\nfn read(p: *const u8) {}\nconst N: usize = 1;\nfn bind(p: *mut u8, q: &'static u8) {}\n";
        assert_eq!(
            lines(source, RUST),
            vec![
                "union Slot 1-1",
                "fn read 2-2",
                "const N 3-3",
                "fn bind 4-4"
            ],
            "generics before the body keep the union; pointer and lifetime tokens name no item"
        );
        let arrow = "impl<T: Fn() -> u8> Wrap<T> {\n    fn call(&self) {}\n}\n";
        assert_eq!(
            lines(arrow, RUST),
            vec!["impl Wrap<T> 1-3", "fn call 2-2"],
            "an arrow inside generic bounds does not close the generics"
        );
    }

    #[test]
    fn a_const_or_static_ends_at_its_own_semicolon_not_an_initializer_block() {
        let source = "const N: usize = {\n    1\n} + {\n    2\n};\nconst M: usize = {\n    let x = 1;\n    x\n};\nstatic S: Vec<u8> = {\n    let v = Vec::new();\n    v\n};\nconst K: u8 = 0;\n";
        assert_eq!(
            lines(source, RUST),
            vec![
                "const N 1-5",
                "const M 6-9",
                "static S 10-13",
                "const K 14-14"
            ],
            "a const or static closes on its own `;` at zero depth, never inside an initializer block"
        );
    }

    #[test]
    fn a_generic_parameter_is_not_a_const_item() {
        let source = "struct S<const N: usize> { a: [u8; N] }\nimpl<const N: usize> S<N> {\n    fn f<const M: usize>(&self) {}\n}\nconst REAL: usize = 1;\n";
        assert_eq!(
            lines(source, RUST),
            vec![
                "struct S 1-1",
                "impl S<N> 2-4",
                "fn f 3-3",
                "const REAL 5-5"
            ],
            "only the real constant is an item"
        );
    }

    #[test]
    fn a_comparison_inside_a_const_expression_block_does_not_close_the_generics() {
        let source = "struct S<const N: usize = { (1 > 0) as usize }> {\n    a: [u8; N],\n}\nunion U<T: Copy = { (2 > 1) as usize }> where T: Send { v: T }\nfn after() {}\n";
        assert_eq!(
            lines(source, RUST),
            vec!["struct S 1-3", "union U 4-4", "fn after 5-5"],
            "the block's `>` is a comparison, so the generics close at their own bracket"
        );
    }

    #[test]
    fn a_union_with_a_where_clause_is_a_symbol() {
        let source = "union Slot<T: Copy> where T: Send { value: T }\nfn after() {}\n";
        assert_eq!(lines(source, RUST), vec!["union Slot 1-1", "fn after 2-2"]);
    }

    #[test]
    fn impl_trait_in_type_position_is_not_an_item() {
        let source = "fn make() -> impl Iterator<Item = u8> {\n    std::iter::empty()\n}\ntype Provider = impl Fn() -> u32;\nstruct Wrapper;\nunsafe impl Send for Wrapper {}\nimpl Trait for Wrapper { fn m(&self) {} }\n";
        assert_eq!(
            lines(source, RUST),
            vec![
                "fn make 1-3",
                "type Provider 4-4",
                "struct Wrapper 5-5",
                "impl Send for Wrapper 6-6",
                "impl Trait for Wrapper 7-7",
                "fn m 7-7"
            ],
            "only impl blocks in item position are items; their methods stay"
        );
    }

    #[test]
    fn a_declaration_without_a_body_ends_at_its_semicolon() {
        let source = "trait T {\n    fn required(&self) -> u32;\n    const LIMIT: u8 = 1;\n    type Out;\n}\n";
        assert_eq!(
            lines(source, RUST),
            vec![
                "trait T 1-5",
                "fn required 2-2",
                "const LIMIT 3-3",
                "type Out 4-4",
            ]
        );
    }

    #[test]
    fn a_language_without_a_recipe_answers_unavailable() {
        assert_eq!(recipe_for("src/lib.rs"), Some(RUST));
        assert_eq!(
            recipe_for("src.v2/lib.rs"),
            Some(RUST),
            "a dot in a directory name is not the extension"
        );
        assert_eq!(recipe_for("src/lib.py"), None);
        assert_eq!(recipe_for("Makefile"), None);
        assert_eq!(recipe_for("src.v2/Makefile"), None);
        assert_eq!(outline("python", "def f(): pass"), Vec::new());
    }

    #[test]
    fn the_recipe_outlines_this_crate_without_panicking() {
        let source = include_str!("../contracts.rs");
        let outline = rust_outline(source);
        let validate = outline
            .iter()
            .find(|symbol| symbol.kind == "fn" && symbol.name == "validate_finding");
        assert!(
            validate.is_some_and(|symbol| symbol.end > symbol.start),
            "validate_finding is listed with a span: {validate:?}"
        );
        assert!(
            outline
                .iter()
                .any(|symbol| symbol.kind == "struct" && symbol.name == "Finding"),
            "struct Finding is listed"
        );
    }
}
