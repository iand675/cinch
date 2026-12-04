//! Small regular lexical language: no groups, lookarounds, backreferences or nested repeats.
use crate::engine::Failure;
#[derive(Clone, Debug)]
enum Class {
    Range(char, char),
    Category(char),
}
impl Class {
    fn accepts(&self, c: char) -> bool {
        match self {
            Self::Range(a, b) => *a <= c && c <= *b,
            Self::Category(k) => {
                let yes = match k.to_ascii_lowercase() {
                    'w' => c.is_alphanumeric() || c == '_',
                    's' => c.is_whitespace(),
                    'd' => c.is_numeric(),
                    _ => false,
                };
                yes == k.is_ascii_lowercase()
            }
        }
    }
}
#[derive(Clone, Debug)]
enum Atom {
    Literal(char),
    Any,
    Class(bool, Vec<Class>),
    Assert(char),
}
impl Atom {
    fn accepts(&self, c: char) -> bool {
        match self {
            Self::Literal(a) => *a == c,
            Self::Any => c != '\n',
            Self::Class(neg, items) => items.iter().any(|a| a.accepts(c)) != *neg,
            Self::Assert(_) => false,
        }
    }
}
#[derive(Clone, Debug)]
struct Piece {
    atom: Atom,
    quant: char,
}
#[derive(Clone, Debug)]
pub struct Lexical(Vec<Vec<Piece>>);
fn error(s: &str) -> Failure {
    Failure::new(0, s)
}
fn escape(chars: &[char], p: &mut usize, in_class: bool) -> Result<Atom, Failure> {
    let c = *chars
        .get(*p)
        .ok_or_else(|| error("unfinished lexical escape"))?;
    *p += 1;
    Ok(match c {
        'w' | 'W' | 's' | 'S' | 'd' | 'D' => Atom::Class(false, vec![Class::Category(c)]),
        'b' if in_class => Atom::Literal('\u{8}'),
        'b' | 'B' | 'A' | 'Z' => Atom::Assert(c),
        'n' => Atom::Literal('\n'),
        'r' => Atom::Literal('\r'),
        't' => Atom::Literal('\t'),
        'a' => Atom::Literal('\u{7}'),
        'f' => Atom::Literal('\u{c}'),
        'v' => Atom::Literal('\u{b}'),
        'x' | 'u' | 'U' => {
            let n = match c {
                'x' => 2,
                'u' => 4,
                _ => 8,
            };
            let end = *p + n;
            let digits: String = chars
                .get(*p..end)
                .ok_or_else(|| error("unfinished hexadecimal lexical escape"))?
                .iter()
                .collect();
            let scalar = u32::from_str_radix(&digits, 16)
                .ok()
                .and_then(char::from_u32)
                .ok_or_else(|| error("invalid hexadecimal lexical escape"))?;
            *p = end;
            Atom::Literal(scalar)
        }
        c if c.is_ascii_alphanumeric() => {
            return Err(error("lexical regex uses an unsupported escape"))
        }
        c => Atom::Literal(c),
    })
}
impl Lexical {
    pub fn compile(regex: &str) -> Result<Self, Failure> {
        let chars: Vec<_> = regex.chars().collect();
        let (mut p, mut repeats) = (0, 0);
        let (mut alternatives, mut parts) = (vec![], vec![]);
        while p < chars.len() {
            let c = chars[p];
            p += 1;
            if c == '|' {
                alternatives.push(parts);
                parts = vec![];
                repeats = 0;
                continue;
            }
            let atom = match c {
                '[' => {
                    let neg = chars.get(p) == Some(&'^');
                    if neg {
                        p += 1
                    }
                    let mut items = vec![];
                    let mut first = true;
                    while p < chars.len() && (chars[p] != ']' || first) {
                        first = false;
                        let a = if chars[p] == '\\' {
                            p += 1;
                            escape(&chars, &mut p, true)?
                        } else {
                            let c = chars[p];
                            p += 1;
                            Atom::Literal(c)
                        };
                        if chars.get(p) == Some(&'-') && chars.get(p + 1).is_some_and(|c| *c != ']')
                        {
                            p += 1;
                            let b = if chars[p] == '\\' {
                                p += 1;
                                escape(&chars, &mut p, true)?
                            } else {
                                let c = chars[p];
                                p += 1;
                                Atom::Literal(c)
                            };
                            let (Atom::Literal(a), Atom::Literal(b)) = (a, b) else {
                                return Err(error("invalid lexical range"));
                            };
                            if a > b {
                                return Err(error("invalid lexical range"));
                            }
                            items.push(Class::Range(a, b));
                        } else {
                            match a {
                                Atom::Literal(c) => items.push(Class::Range(c, c)),
                                Atom::Class(false, a) => items.extend(a),
                                _ => return Err(error("invalid lexical class")),
                            }
                        }
                    }
                    if chars.get(p) != Some(&']') {
                        return Err(error("unfinished lexical character class"));
                    }
                    p += 1;
                    Atom::Class(neg, items)
                }
                '\\' => escape(&chars, &mut p, false)?,
                '.' => Atom::Any,
                '^' | '$' => Atom::Assert(c),
                c if "(){}?*+".contains(c) => {
                    return Err(error("lexical regex uses an unsupported operation"))
                }
                c => Atom::Literal(c),
            };
            let quant = if chars.get(p).is_some_and(|c| matches!(c, '*' | '+')) {
                let c = chars[p];
                p += 1;
                repeats += 1;
                c
            } else {
                '1'
            };
            if repeats > 1 {
                return Err(error("lexical regex has multiple unbounded repeats"));
            }
            if matches!(atom, Atom::Assert(_)) && quant != '1' {
                return Err(error("cannot repeat lexical assertion"));
            }
            parts.push(Piece { atom, quant });
        }
        alternatives.push(parts);
        let result = Self(alternatives);
        if result.matches(&[], 0).is_some() {
            return Err(error("lexical patterns must consume input"));
        }
        Ok(result)
    }
    pub fn matches(&self, text: &[char], position: usize) -> Option<usize> {
        fn run(parts: &[Piece], t: &[char], p: usize) -> Option<usize> {
            let Some(piece) = parts.first() else {
                return Some(p);
            };
            if let Atom::Assert(a) = piece.atom {
                let word = |c: Option<&char>| c.is_some_and(|c| c.is_alphanumeric() || *c == '_');
                let boundary = word(p.checked_sub(1).and_then(|i| t.get(i))) != word(t.get(p));
                let yes = match a {
                    '^' | 'A' => p == 0,
                    '$' => p == t.len() || (p + 1 == t.len() && t[p] == '\n'),
                    'Z' => p == t.len(),
                    'b' => boundary,
                    'B' => !boundary,
                    _ => false,
                };
                return if yes { run(&parts[1..], t, p) } else { None };
            }
            if piece.quant == '1' {
                return t
                    .get(p)
                    .filter(|c| piece.atom.accepts(**c))
                    .and_then(|_| run(&parts[1..], t, p + 1));
            }
            let mut end = p;
            while t.get(end).is_some_and(|c| piece.atom.accepts(*c)) {
                end += 1
            }
            let min = p + usize::from(piece.quant == '+');
            for n in (min..=end).rev() {
                if let Some(e) = run(&parts[1..], t, n) {
                    return Some(e);
                }
            }
            None
        }
        self.0.iter().find_map(|parts| run(parts, text, position))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lexical_subset_is_greedy_and_bounded() {
        for (pattern, text, end) in [
            ("[a-z][a-zA-Z0-9-]*", "thing-12!", 8),
            ("\"[^\"\\n]*\"", "\"fox\"x", 5),
            ("a*b", "aaab", 4),
            ("\\w+!", "é_!", 3),
            ("[\\s]x", "\nx", 2),
            ("cat|dog", "dog!", 3),
        ] {
            let p = Lexical::compile(pattern).unwrap();
            assert_eq!(
                p.matches(&text.chars().collect::<Vec<_>>(), 0),
                Some(end),
                "{pattern}"
            )
        }
        for pattern in ["(a+)+", "a*b*", "a?", "\\1", "a*", ""] {
            assert!(Lexical::compile(pattern).is_err(), "{pattern}")
        }
    }
}
