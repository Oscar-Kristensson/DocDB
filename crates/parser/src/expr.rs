//! Math expression type for `#plot`-style functions.
//!
//! Replaces raw `expr: String` fields with a parsed [`Expr`] tree so that
//! expressions can be validated at lowering time, sampled in Rust (static
//! SVG), translated to pgfplots, or handed to the web viewer.
//!
//! Grammar (lowest to highest precedence):
//!
//! ```text
//!   a + b   a - b          left-assoc
//!   a * b   a / b          left-assoc
//!   -a      +a             prefix           (-x^2 == -(x^2))
//!   a ^ b                  right-assoc      (2^3^2 == 2^(3^2))
//!   num | ident | f(args) | (expr)
//! ```
//!
//! Numbers are plain decimals (`3`, `0.5`, `.5`); there is no scientific
//! notation (so `2e` can never be confused with `2 * e`) and no implicit
//! multiplication (`2x` is an error, write `2*x`).
//! `pi` and `e` are reserved constants.

use crate::ast::ParseError;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::{BTreeSet, HashMap};
use std::f64::consts::{E, PI};
use std::fmt;

/// Maximum nesting depth, so `((((...` cannot overflow the stack.
const MAX_DEPTH: usize = 128;

/// Known functions and their arity.
pub const FUNCS: &[(&str, usize)] = &[
    ("sin", 1),
    ("cos", 1),
    ("tan", 1),
    ("asin", 1),
    ("acos", 1),
    ("atan", 1),
    ("atan2", 2),
    ("sinh", 1),
    ("cosh", 1),
    ("tanh", 1),
    ("exp", 1),
    ("ln", 1),
    ("log10", 1),
    ("log2", 1),
    ("sqrt", 1),
    ("abs", 1),
    ("floor", 1),
    ("ceil", 1),
    ("min", 2),
    ("max", 2),
];

fn arity(name: &str) -> Option<usize> {
    FUNCS.iter().find(|(n, _)| *n == name).map(|(_, a)| *a)
}

fn is_constant(name: &str) -> bool {
    matches!(name, "pi" | "e")
}

// ─────────────────────────────────────────────────────────────────────────────
// Tree
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Num(f64),
    Var(String),
    Unary(char, Box<Expr>),
    Bin(Box<Expr>, char, Box<Expr>),
    Call(String, Vec<Expr>),
}

impl Expr {
    /// Parses `src`. Unknown functions and wrong arities are rejected here;
    /// unknown *variables* are checked separately by [`Expr::validate`],
    /// since only the caller knows which params are in scope.
    pub fn parse(src: &str) -> Result<Expr, ParseError> {
        let toks = lex(src)?;
        let mut p = Parser {
            toks,
            pos: 0,
            depth: 0,
        };
        let expr = p.expr(0)?;
        match p.peek() {
            Tok::End => Ok(expr),
            other => Err(p.err(format!("unexpected {} after expression", describe(other)))),
        }
    }

    /// Evaluates with `env` supplying variables (`x`, `t`, params).
    /// Unbound variables, domain errors etc. yield NaN, never a panic.
    pub fn eval(&self, env: &HashMap<String, f64>) -> f64 {
        match self {
            Expr::Num(n) => *n,
            Expr::Var(v) => match v.as_str() {
                "pi" => PI,
                "e" => E,
                _ => env.get(v).copied().unwrap_or(f64::NAN),
            },
            Expr::Unary(op, a) => {
                let a = a.eval(env);
                if *op == '-' { -a } else { a }
            }
            Expr::Bin(l, op, r) => {
                let (a, b) = (l.eval(env), r.eval(env));
                match op {
                    '+' => a + b,
                    '-' => a - b,
                    '*' => a * b,
                    '/' => a / b,
                    '^' => a.powf(b),
                    _ => f64::NAN,
                }
            }
            Expr::Call(name, args) => {
                let a: Vec<f64> = args.iter().map(|x| x.eval(env)).collect();
                apply(name, &a)
            }
        }
    }

    /// Samples `self` at `n` evenly spaced points (inclusive) of `var` in
    /// `[lo, hi]`, with `base` supplying params. Non-finite results are kept
    /// as NaN so callers can break the polyline there.
    pub fn sample(
        &self,
        var: &str,
        lo: f64,
        hi: f64,
        n: usize,
        base: &HashMap<String, f64>,
    ) -> Vec<(f64, f64)> {
        let mut env = base.clone();
        let n = n.max(2);
        (0..n)
            .map(|i| {
                let x = lo + (hi - lo) * (i as f64) / ((n - 1) as f64);
                env.insert(var.to_string(), x);
                let y = self.eval(&env);
                (x, if y.is_finite() { y } else { f64::NAN })
            })
            .collect()
    }

    /// Free variables (constants `pi`/`e` excluded), sorted.
    pub fn free_vars(&self) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        self.collect_vars(&mut out);
        out
    }

    fn collect_vars(&self, out: &mut BTreeSet<String>) {
        match self {
            Expr::Num(_) => {}
            Expr::Var(v) => {
                if !is_constant(v) {
                    out.insert(v.clone());
                }
            }
            Expr::Unary(_, a) => a.collect_vars(out),
            Expr::Bin(l, _, r) => {
                l.collect_vars(out);
                r.collect_vars(out);
            }
            Expr::Call(_, args) => args.iter().for_each(|a| a.collect_vars(out)),
        }
    }

    /// Errors if the expression uses a variable not in `allowed`.
    /// Call from lowering with e.g. `&["x", "a", "b"]` (the plot variable
    /// plus the names of the declared params).
    pub fn validate(&self, allowed: &[&str]) -> Result<(), ParseError> {
        for v in self.free_vars() {
            if !allowed.contains(&v.as_str()) {
                return Err(ParseError::new(format!(
                    "unknown variable '{}' in expression '{}' (allowed: {})",
                    v,
                    self,
                    if allowed.is_empty() {
                        "none".to_string()
                    } else {
                        allowed.join(", ")
                    }
                )));
            }
        }
        Ok(())
    }

    /// pgfplots syntax. Fully parenthesised. pgf trig works in degrees, so
    /// `sin(a)` becomes `sin(deg(a))` and `asin(a)` becomes `rad(asin(a))`.
    /// Params are emitted by name; the caller must define them as macros.
    pub fn to_pgf(&self) -> String {
        match self {
            Expr::Num(n) => {
                if *n < 0.0 {
                    format!("({})", n)
                } else {
                    format!("{}", n)
                }
            }
            Expr::Var(v) => match v.as_str() {
                "pi" => format!("{}", PI),
                "e" => format!("{}", E),
                _ => v.clone(),
            },
            Expr::Unary(op, a) => format!("({}{})", op, a.to_pgf()),
            Expr::Bin(l, op, r) => format!("({}{}{})", l.to_pgf(), op, r.to_pgf()),
            Expr::Call(name, args) => {
                let a: Vec<String> = args.iter().map(|x| x.to_pgf()).collect();
                let joined = a.join(",");
                match name.as_str() {
                    "sin" | "cos" | "tan" => format!("{}(deg({}))", name, joined),
                    "asin" | "acos" | "atan" | "atan2" => {
                        format!("rad({}({}))", name, joined)
                    }
                    _ => format!("{}({})", name, joined),
                }
            }
        }
    }

    /// Valid JavaScript (`Math.sin(x)`, `Math.pow(a,b)`, `Math.PI`), safe to
    /// feed to `new Function("x","t",...)` or to map onto a tiny evaluator.
    /// This is NOT the serialized form; see the `Serialize` impl.
    pub fn to_js(&self) -> String {
        match self {
            Expr::Num(n) => {
                if *n < 0.0 {
                    format!("({})", n)
                } else {
                    format!("{}", n)
                }
            }
            Expr::Var(v) => match v.as_str() {
                "pi" => "Math.PI".to_string(),
                "e" => "Math.E".to_string(),
                _ => v.clone(),
            },
            Expr::Unary(op, a) => format!("({}{})", op, a.to_js()),
            Expr::Bin(l, '^', r) => format!("Math.pow({},{})", l.to_js(), r.to_js()),
            Expr::Bin(l, op, r) => format!("({}{}{})", l.to_js(), op, r.to_js()),
            Expr::Call(name, args) => {
                let a: Vec<String> = args.iter().map(|x| x.to_js()).collect();
                let f = match name.as_str() {
                    "ln" => "log",
                    other => other,
                };
                format!("Math.{}({})", f, a.join(","))
            }
        }
    }

    /// Tree form for JSON output. See [`ExprTree`].
    pub fn tree(&self) -> ExprTree<'_> {
        ExprTree(self)
    }

    // Binding strength used by Display to decide where parens are required.
    fn prec(&self) -> u8 {
        match self {
            Expr::Num(n) if *n < 0.0 => 3,
            Expr::Num(_) | Expr::Var(_) | Expr::Call(..) => 5,
            Expr::Unary(..) => 3,
            Expr::Bin(_, op, _) => match op {
                '+' | '-' => 1,
                '*' | '/' => 2,
                _ => 4,
            },
        }
    }
}

/// Serializes an [`Expr`] as a JSON-friendly tree (the viewer evaluates this
/// directly, so it never needs `eval`/`new Function`). Obtain via [`Expr::tree`].
///
/// Shapes:
///   {"op":"num","value":2}
///   {"op":"var","name":"x"}
///   {"op":"unary","operator":"-","arg":<node>}
///   {"op":"bin","operator":"+","left":<node>,"right":<node>}
///   {"op":"call","name":"sin","args":[<node>,...]}
pub struct ExprTree<'a>(pub &'a Expr);

impl Serialize for ExprTree<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        match self.0 {
            Expr::Num(n) => {
                let mut m = s.serialize_map(Some(2))?;
                m.serialize_entry("op", "num")?;
                m.serialize_entry("value", n)?;
                m.end()
            }
            Expr::Var(v) => {
                let mut m = s.serialize_map(Some(2))?;
                m.serialize_entry("op", "var")?;
                m.serialize_entry("name", v)?;
                m.end()
            }
            Expr::Unary(op, a) => {
                let mut m = s.serialize_map(Some(3))?;
                m.serialize_entry("op", "unary")?;
                m.serialize_entry("operator", &op.to_string())?;
                m.serialize_entry("arg", &ExprTree(a.as_ref()))?;
                m.end()
            }
            Expr::Bin(l, op, r) => {
                let mut m = s.serialize_map(Some(4))?;
                m.serialize_entry("op", "bin")?;
                m.serialize_entry("operator", &op.to_string())?;
                m.serialize_entry("left", &ExprTree(l.as_ref()))?;
                m.serialize_entry("right", &ExprTree(r.as_ref()))?;
                m.end()
            }
            Expr::Call(name, args) => {
                let args: Vec<ExprTree> = args.iter().map(ExprTree).collect();
                let mut m = s.serialize_map(Some(3))?;
                m.serialize_entry("op", "call")?;
                m.serialize_entry("name", name)?;
                m.serialize_entry("args", &args)?;
                m.end()
            }
        }
    }
}

fn apply(name: &str, a: &[f64]) -> f64 {
    let x = a.first().copied().unwrap_or(f64::NAN);
    let y = a.get(1).copied().unwrap_or(f64::NAN);
    match name {
        "sin" => x.sin(),
        "cos" => x.cos(),
        "tan" => x.tan(),
        "asin" => x.asin(),
        "acos" => x.acos(),
        "atan" => x.atan(),
        "atan2" => x.atan2(y),
        "sinh" => x.sinh(),
        "cosh" => x.cosh(),
        "tanh" => x.tanh(),
        "exp" => x.exp(),
        "ln" => x.ln(),
        "log10" => x.log10(),
        "log2" => x.log2(),
        "sqrt" => x.sqrt(),
        "abs" => x.abs(),
        "floor" => x.floor(),
        "ceil" => x.ceil(),
        "min" => x.min(y),
        "max" => x.max(y),
        _ => f64::NAN,
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Canonical string form (Display / serde)
// ─────────────────────────────────────────────────────────────────────────────
//
// Minimal parentheses, no whitespace, and `Expr::parse(&e.to_string()) == e`
// holds for every tree the parser can produce. That round trip is what makes
// serializing as a string safe.

impl fmt::Display for Expr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fn child(f: &mut fmt::Formatter<'_>, e: &Expr, parens: bool) -> fmt::Result {
            if parens {
                write!(f, "({})", e)
            } else {
                write!(f, "{}", e)
            }
        }
        match self {
            Expr::Num(n) => write!(f, "{}", n),
            Expr::Var(v) => write!(f, "{}", v),
            Expr::Unary(op, a) => {
                write!(f, "{}", op)?;
                child(f, a, a.prec() < 3)
            }
            Expr::Bin(l, op, r) => {
                let p = self.prec();
                let right_assoc = *op == '^';
                let lp = l.prec();
                let rp = r.prec();
                child(f, l, lp < p || (right_assoc && lp == p))?;
                write!(f, "{}", op)?;
                child(f, r, rp < p || (!right_assoc && rp == p))
            }
            Expr::Call(name, args) => {
                write!(f, "{}(", name)?;
                for (i, a) in args.iter().enumerate() {
                    if i > 0 {
                        write!(f, ",")?;
                    }
                    write!(f, "{}", a)?;
                }
                write!(f, ")")
            }
        }
    }
}

impl Serialize for Expr {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for Expr {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Expr::parse(&s).map_err(|e| serde::de::Error::custom(e.message))
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Lexer
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f64),
    Ident(String),
    Op(char),
    LParen,
    RParen,
    Comma,
    End,
}

fn describe(t: &Tok) -> String {
    match t {
        Tok::Num(n) => format!("number {}", n),
        Tok::Ident(s) => format!("'{}'", s),
        Tok::Op(c) => format!("'{}'", c),
        Tok::LParen => "'('".into(),
        Tok::RParen => "')'".into(),
        Tok::Comma => "','".into(),
        Tok::End => "end of expression".into(),
    }
}

/// Tokens paired with the char offset they started at (for error messages).
fn lex(src: &str) -> Result<Vec<(Tok, usize)>, ParseError> {
    let chars: Vec<char> = src.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;

    while i < chars.len() {
        let c = chars[i];
        let start = i;
        match c {
            c if c.is_whitespace() => i += 1,
            '+' | '-' | '*' | '/' | '^' => {
                out.push((Tok::Op(c), start));
                i += 1;
            }
            '(' => {
                out.push((Tok::LParen, start));
                i += 1;
            }
            ')' => {
                out.push((Tok::RParen, start));
                i += 1;
            }
            ',' => {
                out.push((Tok::Comma, start));
                i += 1;
            }
            c if c.is_ascii_digit()
                || (c == '.' && chars.get(i + 1).is_some_and(|d| d.is_ascii_digit())) =>
            {
                let mut dots = 0;
                while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                    if chars[i] == '.' {
                        dots += 1;
                    }
                    i += 1;
                }
                let text: String = chars[start..i].iter().collect();
                if dots > 1 {
                    return Err(ParseError::new(format!(
                        "malformed number '{}' at position {}",
                        text, start
                    )));
                }
                if chars.get(i).is_some_and(|c| c.is_alphabetic() || *c == '_') {
                    return Err(ParseError::new(format!(
                        "unexpected '{}' right after number '{}' at position {} \
                         (implicit multiplication is not supported, write '{}*...')",
                        chars[i], text, i, text
                    )));
                }
                let n = text.parse::<f64>().map_err(|_| {
                    ParseError::new(format!("malformed number '{}' at position {}", text, start))
                })?;
                out.push((Tok::Num(n), start));
            }
            c if c.is_alphabetic() || c == '_' => {
                while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                    i += 1;
                }
                out.push((Tok::Ident(chars[start..i].iter().collect()), start));
            }
            other => {
                return Err(ParseError::new(format!(
                    "unexpected character '{}' at position {}",
                    other, start
                )));
            }
        }
    }

    out.push((Tok::End, chars.len()));
    Ok(out)
}

// ─────────────────────────────────────────────────────────────────────────────
// Pratt parser
// ─────────────────────────────────────────────────────────────────────────────

/// (left, right) binding powers. Left-assoc ops have right = left + 1;
/// `^` has right < left so it groups to the right.
fn infix_bp(op: char) -> (u8, u8) {
    match op {
        '+' | '-' => (1, 2),
        '*' | '/' => (3, 4),
        '^' => (8, 7),
        _ => (0, 0),
    }
}

/// Binds tighter than `* /` but looser than `^`, so -x^2 == -(x^2)
/// while -x*y == (-x)*y.
const PREFIX_BP: u8 = 5;

struct Parser {
    toks: Vec<(Tok, usize)>,
    pos: usize,
    depth: usize,
}

impl Parser {
    fn peek(&self) -> &Tok {
        &self.toks[self.pos.min(self.toks.len() - 1)].0
    }

    fn here(&self) -> usize {
        self.toks[self.pos.min(self.toks.len() - 1)].1
    }

    /// Moves the cursor only. No clone.
    fn advance(&mut self) {
        if self.pos < self.toks.len() - 1 {
            self.pos += 1;
        }
    }

    /// Moves the cursor and hands back the token that was consumed.
    fn bump(&mut self) -> Tok {
        let i = self.pos.min(self.toks.len() - 1);
        // Tokens are consumed exactly once and never revisited (there is no
        // backtracking), so move the token out instead of cloning it.
        let t = std::mem::replace(&mut self.toks[i].0, Tok::End);
        self.advance();
        t
    }

    fn err(&self, msg: String) -> ParseError {
        ParseError::new(format!("{} at position {}", msg, self.here()))
    }

    fn expr(&mut self, min_bp: u8) -> Result<Expr, ParseError> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(self.err("expression nested too deeply".into()));
        }

        let mut lhs = self.prefix()?;

        while let Tok::Op(op) = *self.peek() {
            let (l_bp, r_bp) = infix_bp(op);
            if l_bp < min_bp {
                break;
            }
            self.bump();
            let rhs = self.expr(r_bp)?;
            lhs = Expr::Bin(Box::new(lhs), op, Box::new(rhs));
        }

        self.depth -= 1;
        Ok(lhs)
    }

    fn prefix(&mut self) -> Result<Expr, ParseError> {
        let at = self.here();
        match self.bump() {
            Tok::Num(n) => Ok(Expr::Num(n)),
            Tok::Ident(name) => {
                if *self.peek() == Tok::LParen {
                    self.bump();
                    self.call(name, at)
                } else {
                    Ok(Expr::Var(name))
                }
            }
            Tok::Op('-') => Ok(Expr::Unary('-', Box::new(self.expr(PREFIX_BP)?))),
            Tok::Op('+') => self.expr(PREFIX_BP), // unary plus is a no-op
            Tok::LParen => {
                let inner = self.expr(0)?;
                match self.bump() {
                    Tok::RParen => Ok(inner),
                    other => Err(ParseError::new(format!(
                        "expected ')' but found {} at position {}",
                        describe(&other),
                        self.here()
                    ))),
                }
            }
            other => Err(ParseError::new(format!(
                "unexpected {} at position {}",
                describe(&other),
                at
            ))),
        }
    }

    /// Called after `name(` has been consumed.
    fn call(&mut self, name: String, at: usize) -> Result<Expr, ParseError> {
        let expected = arity(&name).ok_or_else(|| {
            ParseError::new(format!("unknown function '{}' at position {}", name, at))
        })?;

        let mut args = Vec::new();
        if *self.peek() == Tok::RParen {
            self.bump();
        } else {
            loop {
                args.push(self.expr(0)?);
                match self.bump() {
                    Tok::Comma => continue,
                    Tok::RParen => break,
                    other => {
                        return Err(ParseError::new(format!(
                            "expected ',' or ')' in call to '{}' but found {} at position {}",
                            name,
                            describe(&other),
                            self.here()
                        )));
                    }
                }
            }
        }

        if args.len() != expected {
            return Err(ParseError::new(format!(
                "function '{}' takes {} argument(s), got {} (position {})",
                name,
                expected,
                args.len(),
                at
            )));
        }
        Ok(Expr::Call(name, args))
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Tests
// ─────────────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &[(&str, f64)]) -> HashMap<String, f64> {
        pairs.iter().map(|(k, v)| (k.to_string(), *v)).collect()
    }

    fn ev(src: &str, e: &[(&str, f64)]) -> f64 {
        Expr::parse(src).unwrap().eval(&env(e))
    }

    fn canon(src: &str) -> String {
        Expr::parse(src).unwrap().to_string()
    }

    #[test]
    fn precedence_and_associativity() {
        assert_eq!(ev("1+2*3", &[]), 7.0);
        assert_eq!(ev("10-4-3", &[]), 3.0); // left-assoc
        assert_eq!(ev("2^3^2", &[]), 512.0); // right-assoc
        assert_eq!(ev("8/4/2", &[]), 1.0);
        assert_eq!(ev("(1+2)*3", &[]), 9.0);
    }

    #[test]
    fn unary_minus_binds_looser_than_power() {
        assert_eq!(ev("-2^2", &[]), -4.0);
        assert_eq!(ev("(-2)^2", &[]), 4.0);
        assert_eq!(ev("2^-1", &[]), 0.5);
        assert_eq!(ev("-x*3", &[("x", 2.0)]), -6.0);
        assert_eq!(ev("+3", &[]), 3.0);
        assert_eq!(ev("--3", &[]), 3.0);
    }

    #[test]
    fn constants_variables_and_calls() {
        assert!((ev("sin(pi/2)", &[]) - 1.0).abs() < 1e-12);
        assert!((ev("ln(e)", &[]) - 1.0).abs() < 1e-12);
        assert_eq!(ev("x^2 + a*x", &[("x", 3.0), ("a", 2.0)]), 15.0);
        assert_eq!(ev("max(1, min(5, 3))", &[]), 3.0);
        assert!((ev("atan2(1,1)", &[]) - PI / 4.0).abs() < 1e-12);
        assert!(ev("y", &[]).is_nan());
    }

    #[test]
    fn numbers() {
        assert_eq!(ev(".5 + 1.25", &[]), 1.75);
        assert_eq!(ev("5.", &[]), 5.0);
    }

    #[test]
    fn display_round_trips() {
        for src in [
            "sin(x)+2*x^2",
            "-(a*b)",
            "(-x)^2",
            "2^3^2",
            "(2^3)^2",
            "a-(b-c)",
            "a-b-c",
            "a/(b*c)",
            "2^-x",
            "-x^2",
            "max(x,min(1,2))",
            "a+(b+c)",
        ] {
            let e = Expr::parse(src).unwrap();
            let again = Expr::parse(&e.to_string()).unwrap();
            assert_eq!(e, again, "round trip failed for {src} -> {e}");
        }
        assert_eq!(canon("( ( x ) ) + 1"), "x+1");
        assert_eq!(canon("2 * (x + 1)"), "2*(x+1)");
    }

    #[test]
    fn pgf_output() {
        assert_eq!(Expr::parse("sin(x)").unwrap().to_pgf(), "sin(deg(x))");
        assert_eq!(Expr::parse("atan(x)").unwrap().to_pgf(), "rad(atan(x))");
        assert_eq!(Expr::parse("x^2+1").unwrap().to_pgf(), "((x^2)+1)");
        assert_eq!(Expr::parse("-x").unwrap().to_pgf(), "(-x)");
        assert!(Expr::parse("pi").unwrap().to_pgf().starts_with("3.14159"));
    }

    #[test]
    fn js_output() {
        assert_eq!(Expr::parse("x^2").unwrap().to_js(), "Math.pow(x,2)");
        assert_eq!(
            Expr::parse("ln(x)+pi").unwrap().to_js(),
            "(Math.log(x)+Math.PI)"
        );
        assert_eq!(Expr::parse("-x^2").unwrap().to_js(), "(-Math.pow(x,2))");
    }

    #[test]
    fn errors() {
        for bad in [
            "", "1+", "(1+2", "1+2)", "foo(1)", "sin()", "sin(1,2)", "atan2(1)", "2x", "1..2",
            "x $ y", "1 2", "sin(1 2)", "*3",
        ] {
            assert!(Expr::parse(bad).is_err(), "expected error for {bad:?}");
        }
        let deep = "(".repeat(500) + "1" + &")".repeat(500);
        assert!(
            Expr::parse(&deep)
                .unwrap_err()
                .message
                .contains("too deeply")
        );
    }

    #[test]
    fn validate_variables() {
        let e = Expr::parse("a*sin(x) + pi + e").unwrap();
        assert_eq!(
            e.free_vars().into_iter().collect::<Vec<_>>(),
            vec!["a", "x"]
        );
        assert!(e.validate(&["x", "a"]).is_ok());
        let err = e.validate(&["x"]).unwrap_err();
        assert!(err.message.contains("unknown variable 'a'"));
    }

    #[test]
    fn sampling() {
        let e = Expr::parse("x^2").unwrap();
        let pts = e.sample("x", -1.0, 1.0, 3, &HashMap::new());
        assert_eq!(pts, vec![(-1.0, 1.0), (0.0, 0.0), (1.0, 1.0)]);
        let pts = Expr::parse("1/x")
            .unwrap()
            .sample("x", -1.0, 1.0, 3, &HashMap::new());
        assert!(pts[1].1.is_nan());
    }
}
