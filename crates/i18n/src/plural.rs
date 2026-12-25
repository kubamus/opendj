//! gettext `Plural-Forms` rules: the C expression after `plural=`, worked
//! out for a count. Covers the operators the rules in use need
//! (`?:`, `||`, `&&`, comparisons, `%`, `+ - * /`, `!`, brackets).

/// A rule read from a header such as
/// `nplurals=2; plural=(n != 1);`. An unreadable rule counts as
/// English's (`n != 1`).
#[derive(Debug, Clone)]
pub struct Rule {
    tokens: Vec<Tok>,
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(u64),
    N,
    Op(&'static str),
}

const OPS: [&str; 19] = [
    "||", "&&", "==", "!=", "<=", ">=", "<", ">", "?", ":", "%", "+", "-", "*", "/", "!", "(", ")",
    ";",
];

impl Rule {
    pub fn english() -> Self {
        Self::parse("n != 1").expect("the English rule reads")
    }

    /// The rule in a `Plural-Forms` header value.
    pub fn from_header(header: &str) -> Self {
        header
            .split(';')
            .find_map(|part| {
                let (key, expr) = part.split_once('=')?;
                (key.trim() == "plural").then_some(expr)
            })
            .and_then(Self::parse)
            .unwrap_or_else(Self::english)
    }

    pub fn parse(expr: &str) -> Option<Self> {
        let mut tokens = Vec::new();
        let mut rest = expr.trim();
        'next: while !rest.is_empty() {
            if rest.starts_with(char::is_whitespace) {
                rest = rest.trim_start();
                continue;
            }
            if let Some(after) = rest.strip_prefix('n') {
                tokens.push(Tok::N);
                rest = after;
                continue;
            }
            let digits = rest.chars().take_while(char::is_ascii_digit).count();
            if digits > 0 {
                tokens.push(Tok::Num(rest[..digits].parse().ok()?));
                rest = &rest[digits..];
                continue;
            }
            for op in OPS {
                if let Some(after) = rest.strip_prefix(op) {
                    if op != ";" {
                        tokens.push(Tok::Op(op));
                    }
                    rest = after;
                    continue 'next;
                }
            }
            return None;
        }
        let rule = Self { tokens };
        // Reject what does not evaluate, so a typo falls back at load.
        let mut p = Eval {
            t: &rule.tokens,
            i: 0,
            n: 1,
        };
        p.ternary()?;
        (p.i == rule.tokens.len()).then_some(rule)
    }

    /// Which `msgstr[i]` a count takes.
    pub fn form(&self, n: u64) -> usize {
        Eval {
            t: &self.tokens,
            i: 0,
            n,
        }
        .ternary()
        .unwrap_or(0) as usize
    }
}

struct Eval<'a> {
    t: &'a [Tok],
    i: usize,
    n: u64,
}

impl Eval<'_> {
    fn eat(&mut self, op: &str) -> bool {
        let hit = matches!(self.t.get(self.i), Some(Tok::Op(o)) if *o == op);
        if hit {
            self.i += 1;
        }
        hit
    }

    fn ternary(&mut self) -> Option<u64> {
        let cond = self.binary(0)?;
        if !self.eat("?") {
            return Some(cond);
        }
        let yes = self.ternary()?;
        if !self.eat(":") {
            return None;
        }
        let no = self.ternary()?;
        Some(if cond != 0 { yes } else { no })
    }

    fn binary(&mut self, level: usize) -> Option<u64> {
        const LEVELS: [&[&str]; 6] = [
            &["||"],
            &["&&"],
            &["==", "!="],
            &["<=", ">=", "<", ">"],
            &["+", "-"],
            &["*", "/", "%"],
        ];
        let Some(ops) = LEVELS.get(level) else {
            return self.unary();
        };
        let mut left = self.binary(level + 1)?;
        'more: loop {
            for op in ops.iter() {
                if self.eat(op) {
                    let right = self.binary(level + 1)?;
                    left = match *op {
                        "||" => u64::from(left != 0 || right != 0),
                        "&&" => u64::from(left != 0 && right != 0),
                        "==" => u64::from(left == right),
                        "!=" => u64::from(left != right),
                        "<=" => u64::from(left <= right),
                        ">=" => u64::from(left >= right),
                        "<" => u64::from(left < right),
                        ">" => u64::from(left > right),
                        "+" => left.wrapping_add(right),
                        "-" => left.wrapping_sub(right),
                        "*" => left.wrapping_mul(right),
                        "/" => left.checked_div(right).unwrap_or(0),
                        _ => left.checked_rem(right).unwrap_or(0),
                    };
                    continue 'more;
                }
            }
            return Some(left);
        }
    }

    fn unary(&mut self) -> Option<u64> {
        if self.eat("!") {
            return Some(u64::from(self.unary()? == 0));
        }
        if self.eat("(") {
            let v = self.ternary()?;
            return self.eat(")").then_some(v);
        }
        let v = match self.t.get(self.i)? {
            Tok::N => self.n,
            Tok::Num(v) => *v,
            Tok::Op(_) => return None,
        };
        self.i += 1;
        Some(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spanish_and_brazilian() {
        let es = Rule::from_header("nplurals=2; plural=(n != 1);");
        assert_eq!([es.form(0), es.form(1), es.form(2)], [1, 0, 1]);
        let pt = Rule::from_header("nplurals=2; plural=(n > 1);");
        assert_eq!([pt.form(0), pt.form(1), pt.form(2)], [0, 0, 1]);
    }

    #[test]
    fn polish_has_three_forms() {
        let pl = Rule::from_header(
            "nplurals=3; plural=(n==1 ? 0 : n%10>=2 && n%10<=4 && (n%100<10 || n%100>=20) ? 1 : 2);",
        );
        assert_eq!(pl.form(1), 0);
        assert_eq!(pl.form(3), 1);
        assert_eq!(pl.form(5), 2);
        assert_eq!(pl.form(12), 2);
        assert_eq!(pl.form(22), 1);
    }

    #[test]
    fn a_broken_rule_counts_as_english() {
        let r = Rule::from_header("nplurals=2; plural=(n !! 1);");
        assert_eq!([r.form(1), r.form(2)], [0, 1]);
        assert_eq!(Rule::from_header("").form(7), 1);
    }
}
