//! Fragmentos de autocompletado (`foo(${1:arg})$0`) convertidos en texto plano más la
//! parte que queda seleccionada al insertarlos: el primer hueco a rellenar, o el `$0`.
//!
//! El editor no tiene modo de fragmentos (saltar entre huecos con Tab), así que solo se
//! lleva el cursor al primero; el resto de huecos quedan como su texto por defecto.

use std::{collections::BTreeMap, ops::Range};

#[derive(Debug, PartialEq)]
pub struct Expanded {
    pub text: String,
    /// Bytes de `text` que quedan seleccionados (vacío: solo el cursor).
    pub selection: Range<usize>,
}

pub fn expand(snippet: &str) -> Expanded {
    let chars: Vec<char> = snippet.chars().collect();
    let mut parser = Parser { chars: &chars, at: 0, out: String::new(), stops: BTreeMap::new() };
    parser.sequence(false);
    let text = parser.out;
    // El primer hueco por número (1, 2...); el 0 es la posición final.
    let selection = parser
        .stops
        .iter()
        .find(|(number, _)| **number > 0)
        .or_else(|| parser.stops.get_key_value(&0))
        .map(|(_, range)| range.clone())
        .unwrap_or(text.len()..text.len());
    Expanded { text, selection }
}

struct Parser<'a> {
    chars: &'a [char],
    at: usize,
    out: String,
    /// Primera aparición de cada hueco, en bytes de `out`.
    stops: BTreeMap<u32, Range<usize>>,
}

impl Parser<'_> {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    /// Texto hasta el final, o hasta el `}` que cierra un hueco si `nested`.
    fn sequence(&mut self, nested: bool) {
        while let Some(ch) = self.peek() {
            match ch {
                '\\' if matches!(self.chars.get(self.at + 1), Some('$' | '}' | '\\' | ',' | '|')) => {
                    self.out.push(self.chars[self.at + 1]);
                    self.at += 2;
                }
                '}' if nested => return,
                '$' => self.dollar(),
                _ => {
                    self.out.push(ch);
                    self.at += 1;
                }
            }
        }
    }

    fn number(&mut self) -> Option<u32> {
        let start = self.at;
        while self.peek().is_some_and(|ch| ch.is_ascii_digit()) {
            self.at += 1;
        }
        self.chars[start..self.at].iter().collect::<String>().parse().ok()
    }

    fn name(&mut self) -> bool {
        let start = self.at;
        while self.peek().is_some_and(|ch| ch.is_ascii_alphanumeric() || ch == '_') {
            self.at += 1;
        }
        self.at > start
    }

    fn stop(&mut self, number: u32, range: Range<usize>) {
        self.stops.entry(number).or_insert(range);
    }

    fn dollar(&mut self) {
        self.at += 1; // `$`
        let start = self.out.len();
        match self.peek() {
            Some(ch) if ch.is_ascii_digit() => {
                let number = self.number().unwrap_or(0);
                self.stop(number, start..start);
            }
            Some('{') => {
                self.at += 1;
                let number = self.number();
                if number.is_none() && !self.name() {
                    // No era un hueco: se deja tal cual.
                    self.out.push_str("${");
                    return;
                }
                match self.peek() {
                    // `${1:por defecto}` o `${VARIABLE:por defecto}`
                    Some(':') => {
                        self.at += 1;
                        self.sequence(true);
                    }
                    // `${1|uno,dos|}`: se queda la primera opción.
                    Some('|') => {
                        self.at += 1;
                        let mut first = true;
                        while let Some(ch) = self.peek() {
                            self.at += 1;
                            match ch {
                                '|' => break,
                                ',' => first = false,
                                '\\' => {
                                    if let Some(next) = self.peek() {
                                        self.at += 1;
                                        if first {
                                            self.out.push(next);
                                        }
                                    }
                                }
                                _ if first => self.out.push(ch),
                                _ => {}
                            }
                        }
                    }
                    _ => {}
                }
                // Lo que quede hasta el `}` (transformaciones de variables) se ignora.
                while let Some(ch) = self.peek() {
                    self.at += 1;
                    if ch == '}' {
                        break;
                    }
                }
                if let Some(number) = number {
                    let end = self.out.len();
                    self.stop(number, start..end);
                }
            }
            // `$VARIABLE`: sin valor.
            Some(ch) if ch.is_ascii_alphabetic() || ch == '_' => {
                self.name();
            }
            _ => self.out.push('$'),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(snippet: &str, text: &str, selected: &str) {
        let expanded = expand(snippet);
        assert_eq!(expanded.text, text, "{snippet}");
        assert_eq!(&expanded.text[expanded.selection.clone()], selected, "{snippet}");
    }

    #[test]
    fn cursor_lands_in_the_first_stop() {
        check("println!($0)", "println!()", "");
        assert_eq!(expand("println!($0)").selection, 9..9);
        check("foo($1)$0", "foo()", "");
        assert_eq!(expand("foo($1)$0").selection, 4..4);
        check("plain", "plain", "");
        assert_eq!(expand("plain").selection, 5..5);
    }

    #[test]
    fn placeholders_keep_their_text_and_select_it() {
        check("useState(${1:initial})", "useState(initial)", "initial");
        check("for ${1:i} in ${2:iter} {\n\t$0\n}", "for i in iter {\n\t\n}", "i");
        check("${1:outer ${2:inner}}", "outer inner", "outer inner");
    }

    #[test]
    fn choices_variables_and_escapes() {
        check("${1|const,let|} x", "const x", "const");
        check("// $TM_FILENAME ${CLIPBOARD:nada}", "//  nada", "");
        check("cost: \\$5 \\}", "cost: $5 }", "");
        check("a $ b", "a $ b", "");
    }

    #[test]
    fn unicode_is_measured_in_bytes() {
        let expanded = expand("año(${1:ñ})");
        assert_eq!(&expanded.text[expanded.selection], "ñ");
    }
}
