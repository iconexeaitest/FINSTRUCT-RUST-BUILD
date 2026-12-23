//! The small formula language of the workings. A formula is data, so an office can write its own, and the same text
//! gives the figure here and the live formula in Excel. Numbers are whole billionths; there is no floating point.
use crate::money::{Paise, LIMIT};
use std::collections::BTreeMap;

/// One rupee, one day or 100 per cent.
pub const ONE: i128 = 1_000_000_000;
const PAISA: i128 = ONE / 100;
/// No result of a formula may go beyond this, so that a sum of them always fits.
const MOST: i128 = 1_000_000_000_000 * ONE * ONE;
/// 31 December 9999, the last day Excel knows.
const LAST_DAY: i128 = 2_958_465;
/// Longer than any built-in formula by far, and short enough to be worked out in one go.
const LONGEST: usize = 2_000;
/// Excel takes a formula of 8,192 characters.
const EXCEL: usize = 8_000;

#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    Num(i128),
    Text(String),
    /// `charge`, or `register.charge` for a whole column.
    Name(String),
    Neg(Box<Expr>),
    Two(char, Box<Expr>, Box<Expr>),
    Call(String, Vec<Expr>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    Num(i128),
    Text(String),
}

impl Val {
    pub fn num(&self) -> i128 {
        match self {
            Val::Num(n) => *n,
            Val::Text(_) => 0,
        }
    }
    pub fn text(&self) -> &str {
        match self {
            Val::Text(t) => t,
            Val::Num(_) => "",
        }
    }
    pub fn paise(&self) -> Paise {
        (half_away(self.num(), PAISA) / PAISA) as Paise
    }
    /// The same amount, or an error when no trial balance could hold it.
    pub fn amount(&self) -> Result<Paise, String> {
        if self.num().abs() > LIMIT * PAISA {
            return Err(LARGE.into());
        }
        Ok(self.paise())
    }
}

pub fn from_paise(p: Paise) -> Val {
    Val::Num(i128::from(p) * PAISA)
}

/// Rounds to a multiple of `unit`, halves away from zero, as Excel does.
fn half_away(v: i128, unit: i128) -> i128 {
    (v.abs() + unit / 2) / unit * unit * v.signum()
}
pub fn to_paise(v: i128) -> i128 {
    half_away(v, PAISA)
}

const LARGE: &str = "A figure is too large to work out";
fn within(v: Option<i128>) -> Result<i128, String> {
    v.filter(|v| (-MOST..=MOST).contains(v)).ok_or_else(|| LARGE.to_string())
}
fn mul(a: i128, b: i128) -> Result<i128, String> {
    within(a.checked_mul(b).filter(|p| p.abs() < i128::MAX - ONE).map(|p| half_away(p, ONE) / ONE))
}
fn div(a: i128, b: i128) -> Result<i128, String> {
    if b == 0 {
        return Ok(0);
    }
    let n = a.checked_mul(ONE).ok_or(LARGE)?;
    within(n.abs().checked_add(b.abs() / 2).map(|x| x / b.abs() * n.signum() * b.signum()))
}

/// Functions a formula may use, with the number of arguments: least and most.
pub const FUNCTIONS: [(&str, usize, usize, &str); 16] = [
    ("sum", 1, 1, "sum(table.column)"),
    ("sumif", 3, 3, "sumif(table.column, table.other, \"text\")"),
    ("min", 2, 6, "min(a, b)"),
    ("max", 2, 6, "max(a, b)"),
    ("abs", 1, 1, "abs(a)"),
    ("round", 2, 2, "round(a, 0) for whole rupees"),
    ("if", 3, 3, "if(a > b, x, y)"),
    ("and", 2, 6, "and(a > b, c > d)"),
    ("or", 2, 6, "or(a > b, c > d)"),
    ("days", 2, 2, "days(from, to), both days counted"),
    ("months", 2, 2, "months(from, to), whole months completed"),
    ("pv", 3, 3, "pv(rate for each period, periods, payment)"),
    ("grow", 2, 2, "grow(rate for each period, periods)"),
    ("wdv", 2, 2, "wdv(residual share, years): the yearly rate on the written down value"),
    ("bal", 1, 1, "bal(ledger): its balance in the trial balance with the posted entries"),
    ("open", 1, 1, "open(ledger): its opening balance, or last year's closing balance"),
];

pub fn parse(text: &str) -> Result<Expr, String> {
    let t: Vec<char> = text.chars().take(LONGEST + 1).collect();
    if t.len() > LONGEST {
        return Err(format!("A formula has at most {LONGEST} characters"));
    }
    let mut p = Parser { t, at: 0, depth: 0 };
    let e = p.compare()?;
    p.space();
    if p.at < p.t.len() {
        return Err(format!("\"{}\" is not understood here", p.t[p.at..].iter().take(12).collect::<String>()));
    }
    Ok(e)
}

struct Parser {
    t: Vec<char>,
    at: usize,
    depth: usize,
}

impl Parser {
    fn space(&mut self) {
        while self.t.get(self.at).is_some_and(|c| c.is_whitespace()) {
            self.at += 1;
        }
    }
    fn eat(&mut self, c: char) -> bool {
        self.space();
        let hit = self.t.get(self.at) == Some(&c);
        self.at += usize::from(hit);
        hit
    }
    /// `>` `<` `=` `#` (not equal) `g` (at least) `l` (at most)
    fn compare(&mut self) -> Result<Expr, String> {
        self.depth += 1;
        if self.depth > 40 {
            return Err("The formula has too many brackets".into());
        }
        let left = self.plus()?;
        let op = if self.eat('>') {
            Some(if self.eat('=') { 'g' } else { '>' })
        } else if self.eat('<') {
            Some(if self.eat('=') {
                'l'
            } else if self.eat('>') {
                '#'
            } else {
                '<'
            })
        } else if self.eat('=') {
            Some('=')
        } else {
            None
        };
        let e = match op {
            Some(o) => Expr::Two(o, Box::new(left), Box::new(self.plus()?)),
            None => left,
        };
        self.depth -= 1;
        Ok(e)
    }
    fn plus(&mut self) -> Result<Expr, String> {
        let mut e = self.times()?;
        loop {
            let op = if self.eat('+') {
                '+'
            } else if self.eat('-') {
                '-'
            } else {
                return Ok(e);
            };
            e = Expr::Two(op, Box::new(e), Box::new(self.times()?));
        }
    }
    fn times(&mut self) -> Result<Expr, String> {
        let mut e = self.one()?;
        loop {
            let op = if self.eat('*') {
                '*'
            } else if self.eat('/') {
                '/'
            } else {
                return Ok(e);
            };
            e = Expr::Two(op, Box::new(e), Box::new(self.one()?));
        }
    }
    fn one(&mut self) -> Result<Expr, String> {
        if self.eat('-') {
            // Two signs in a row cancel, however many there are.
            let mut turned = true;
            while self.eat('-') {
                turned = !turned;
            }
            let e = self.one()?;
            return Ok(if turned { Expr::Neg(Box::new(e)) } else { e });
        }
        if self.eat('(') {
            let e = self.compare()?;
            return if self.eat(')') { Ok(e) } else { Err("A bracket is not closed".into()) };
        }
        self.space();
        let Some(&c) = self.t.get(self.at) else { return Err("The formula ends too early".into()) };
        let start = self.at;
        if c == '"' {
            self.at += 1;
            while self.t.get(self.at).is_some_and(|c| *c != '"') {
                self.at += 1;
            }
            if self.at >= self.t.len() {
                return Err("A quotation mark is not closed".into());
            }
            self.at += 1;
            return Ok(Expr::Text(self.t[start + 1..self.at - 1].iter().collect()));
        }
        if c.is_ascii_digit() {
            while self.t.get(self.at).is_some_and(|c| c.is_ascii_digit() || *c == '.') {
                self.at += 1;
            }
            let n = number(&self.t[start..self.at].iter().collect::<String>())?;
            return Ok(Expr::Num(if self.eat('%') { n / 100 } else { n }));
        }
        if c.is_ascii_alphabetic() {
            while self.t.get(self.at).is_some_and(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '.') {
                self.at += 1;
            }
            let name: String = self.t[start..self.at].iter().collect();
            if !self.eat('(') {
                return Ok(Expr::Name(name));
            }
            let f = FUNCTIONS.iter().find(|f| f.0 == name).ok_or_else(|| format!("There is no function named \"{name}\""))?;
            let mut args = Vec::new();
            loop {
                args.push(self.compare()?);
                if self.eat(')') {
                    break;
                }
                if !self.eat(',') {
                    return Err(format!("{name}( needs a comma or a closing bracket"));
                }
            }
            if !(f.1..=f.2).contains(&args.len()) {
                return Err(format!("Write it as {}", f.3));
            }
            return Ok(Expr::Call(name, args));
        }
        Err(format!("\"{c}\" is not understood in a formula"))
    }
}

/// A plain decimal number, such as `7.5`.
pub fn number(text: &str) -> Result<i128, String> {
    let bad = || format!("\"{}\" is not a number", text.trim());
    let t = text.trim().replace(',', "");
    let (neg, t) = match t.strip_prefix('-') {
        Some(r) => (true, r.to_string()),
        None => (false, t),
    };
    let (w, f) = t.split_once('.').unwrap_or((&t, ""));
    if w.is_empty() && f.is_empty() || !w.chars().chain(f.chars()).all(|c| c.is_ascii_digit()) || w.len() > 15 || f.len() > 9 {
        return Err(bad());
    }
    let v: i128 = format!("{w}{f:0<9}").parse().map_err(|_| bad())?;
    Ok(if neg { -v } else { v })
}

/// Days since 30 December 1899, as Excel counts them.
pub fn day(text: &str) -> Result<i64, String> {
    let bad = || format!("\"{}\" is not a date. Write it as dd-mm-yyyy", text.trim());
    let p: Vec<i64> = text.trim().split(['-', '/', '.']).map(|x| x.parse().map_err(|_| bad())).collect::<Result<_, _>>()?;
    let [a, m, b] = p[..] else { return Err(bad()) };
    let (d, y) = if a > 31 { (b, a) } else { (a, b) };
    if !(1990..=2100).contains(&y) || !(1..=12).contains(&m) || d < 1 || d > month_days(y, m) {
        return Err(bad());
    }
    Ok(serial(y, m, d))
}
fn month_days(y: i64, m: i64) -> i64 {
    match m {
        2 => 28 + i64::from(y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)),
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}
pub fn serial(y: i64, m: i64, d: i64) -> i64 {
    // Counts from 1 March, so that the leap day comes last.
    let (yy, mm) = if m > 2 { (y, m - 3) } else { (y - 1, m + 9) };
    365 * yy + yy.div_euclid(4) - yy.div_euclid(100) + yy.div_euclid(400) + (153 * mm + 2) / 5 + d - 1 - 693_899
}
/// `(year, month, day)` of an Excel day number.
pub fn date_of(n: i64) -> (i64, i64, i64) {
    let mut y = 1900 + n / 366;
    while serial(y + 1, 1, 1) <= n {
        y += 1;
    }
    let mut m = 1;
    while m < 12 && serial(y, m + 1, 1) <= n {
        m += 1;
    }
    (y, m, n - serial(y, m, 1) + 1)
}
/// Day numbers beyond the calendar of Excel stop at its edge.
pub fn show_day(n: i64) -> String {
    let (y, m, d) = date_of(n.clamp(0, LAST_DAY as i64));
    format!("{d:02}-{m:02}-{y}")
}

/// Where a formula finds its names.
pub trait Names {
    fn get(&self, name: &str) -> Option<Val>;
    /// Every value of `table.column`.
    fn column(&self, name: &str) -> Option<Vec<Val>>;
    /// Present and opening balance of one ledger or of several, split by `;`.
    fn balance(&self, ledger: &str, opening: bool) -> i128;
}

pub fn eval(e: &Expr, n: &dyn Names) -> Result<Val, String> {
    let num = |e: &Expr| eval(e, n).map(|v| v.num());
    let yes = |b: bool| Val::Num(if b { ONE } else { 0 });
    Ok(match e {
        Expr::Num(v) => Val::Num(*v),
        Expr::Text(t) => Val::Text(t.clone()),
        Expr::Name(x) => n.get(x).ok_or_else(|| format!("\"{x}\" is not a box or a column of this working"))?,
        Expr::Neg(a) => Val::Num(-num(a)?),
        Expr::Two(op, a, b) => {
            let (x, y) = (eval(a, n)?, eval(b, n)?);
            if matches!((&x, &y), (Val::Text(_), Val::Text(_))) {
                let same = x.text().eq_ignore_ascii_case(y.text());
                return match op {
                    '=' => Ok(yes(same)),
                    '#' => Ok(yes(!same)),
                    _ => Err("Text can only be compared with = or <>".into()),
                };
            }
            let (x, y) = (x.num(), y.num());
            match op {
                '+' => Val::Num(within(x.checked_add(y))?),
                '-' => Val::Num(within(x.checked_sub(y))?),
                '*' => Val::Num(mul(x, y)?),
                '/' => Val::Num(div(x, y)?),
                '>' => yes(x > y),
                '<' => yes(x < y),
                '=' => yes(x == y),
                '#' => yes(x != y),
                'g' => yes(x >= y),
                _ => yes(x <= y),
            }
        }
        Expr::Call(f, a) => {
            let column = |e: &Expr| match e {
                Expr::Name(x) => n.column(x).ok_or_else(|| format!("\"{x}\" is not a column. Write it as table.column")),
                _ => Err("Give a column, as table.column".to_string()),
            };
            match f.as_str() {
                "sum" => Val::Num(column(&a[0])?.iter().map(Val::num).sum()),
                "sumif" => {
                    let want = eval(&a[2], n)?;
                    Val::Num(column(&a[0])?.iter().zip(column(&a[1])?).filter(|(_, k)| k.text().eq_ignore_ascii_case(want.text())).map(|(v, _)| v.num()).sum())
                }
                "min" => Val::Num(a.iter().map(num).collect::<Result<Vec<_>, _>>()?.into_iter().min().unwrap_or(0)),
                "max" => Val::Num(a.iter().map(num).collect::<Result<Vec<_>, _>>()?.into_iter().max().unwrap_or(0)),
                "abs" => Val::Num(num(&a[0])?.abs()),
                "round" => {
                    let places = num(&a[1])? / ONE;
                    let unit = (0..9 - places.clamp(-6, 9)).fold(1i128, |u, _| u * 10);
                    Val::Num(half_away(num(&a[0])?, unit))
                }
                "if" => {
                    if num(&a[0])? != 0 {
                        eval(&a[1], n)?
                    } else {
                        eval(&a[2], n)?
                    }
                }
                "and" => yes(a.iter().map(num).collect::<Result<Vec<_>, _>>()?.iter().all(|v| *v != 0)),
                "or" => yes(a.iter().map(num).collect::<Result<Vec<_>, _>>()?.iter().any(|v| *v != 0)),
                "days" => {
                    let (x, y) = (num(&a[0])?, num(&a[1])?);
                    Val::Num(if x == 0 || y < x { 0 } else { y - x + ONE })
                }
                "months" => {
                    let (x, y) = ((num(&a[0])? / ONE).clamp(0, LAST_DAY), (num(&a[1])? / ONE).clamp(0, LAST_DAY));
                    if x == 0 || y < x {
                        return Ok(Val::Num(0));
                    }
                    // The last day of the period is counted, so a year from 1 April to 31 March is twelve.
                    let ((y1, m1, d1), (y2, m2, d2)) = (date_of(x as i64), date_of(y as i64 + 1));
                    Val::Num(i128::from((y2 - y1) * 12 + m2 - m1 - i64::from(d2 < d1)) * ONE)
                }
                "pv" => {
                    let (r, k, pay) = (num(&a[0])?, num(&a[1])? / ONE, num(&a[2])?);
                    if !(0..=1200).contains(&k) {
                        return Err("The number of periods is between 0 and 1,200".into());
                    }
                    let mut v = 0;
                    for _ in 0..k {
                        v = div(v + pay, ONE + r)?;
                    }
                    Val::Num(v)
                }
                "grow" => {
                    let (r, k) = (num(&a[0])?, num(&a[1])? / ONE);
                    if !(0..=1200).contains(&k) {
                        return Err("The number of periods is between 0 and 1,200".into());
                    }
                    let mut v = ONE;
                    for _ in 0..k {
                        v = mul(v, ONE + r)?;
                    }
                    Val::Num(v)
                }
                "wdv" => Val::Num(wdv(num(&a[0])?, num(&a[1])? / ONE)?),
                "bal" | "open" => Val::Num(n.balance(eval(&a[0], n)?.text(), f == "open")),
                _ => return Err(format!("There is no function named \"{f}\"")),
            }
        }
    })
}

/// The rate that brings 1 down to `residual` in `years` years, found by halving.
fn wdv(residual: i128, years: i128) -> Result<i128, String> {
    if years <= 0 || years > 200 || residual <= 0 || residual >= ONE {
        return Ok(0);
    }
    let left = |keep: i128| (0..years).try_fold(ONE, |v, _| mul(v, keep));
    let (mut lo, mut hi) = (0, ONE);
    while hi - lo > 1 {
        let mid = (lo + hi) / 2;
        if left(mid)? < residual {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    Ok(ONE - hi)
}

/// The same formula for Excel. `at` gives the address of a name; what has no address is written as its value.
pub fn excel(e: &Expr, at: &dyn Fn(&str) -> Option<String>, value: &dyn Fn(&Expr) -> String) -> String {
    // Some functions name an argument more than once, so brackets in brackets grow fast. What Excel cannot take becomes its value.
    let go = |e: &Expr| Some(excel(e, at, value)).filter(|t| t.len() <= EXCEL / 8).unwrap_or_else(|| value(e));
    match e {
        Expr::Num(_) => value(e),
        Expr::Text(t) => format!("\"{}\"", t.replace('"', "\"\"")),
        Expr::Name(x) => at(x).unwrap_or_else(|| value(e)),
        Expr::Neg(a) => format!("-({})", go(a)),
        Expr::Two('/', a, b) => format!("IF({1}=0,0,({0})/({1}))", go(a), go(b)),
        Expr::Two(op, a, b) => {
            let op = match op {
                '#' => "<>",
                'g' => ">=",
                'l' => "<=",
                '+' => "+",
                '-' => "-",
                '*' => "*",
                '>' => ">",
                '<' => "<",
                _ => "=",
            };
            format!("({}{op}{})", go(a), go(b))
        }
        Expr::Call(f, a) => {
            let x: Vec<String> = if matches!(f.as_str(), "bal" | "open") { vec![] } else { a.iter().map(go).collect() };
            match f.as_str() {
                "bal" | "open" => value(e),
                "sumif" => format!("SUMIF({},{},{})", x[1], x[2], x[0]),
                "days" => format!("IF(OR({0}=0,{1}<{0}),0,{1}-{0}+1)", x[0], x[1]),
                "months" => format!("IF(OR({0}=0,{1}<{0}),0,DATEDIF({0},{1}+1,\"m\"))", x[0], x[1]),
                "pv" => format!("-PV({},{},{})", x[0], x[1], x[2]),
                "grow" => format!("(1+{})^{}", x[0], x[1]),
                "wdv" => format!("IF(OR({1}<=0,{0}<=0),0,1-({0})^(1/({1})))", x[0], x[1]),
                _ => format!("{}({})", f.to_uppercase(), x.join(",")),
            }
        }
    }
}

/// Every name a formula uses, and whether it is a whole column.
pub fn names(e: &Expr, out: &mut BTreeMap<String, bool>) {
    match e {
        Expr::Name(x) => {
            out.entry(x.clone()).or_insert(false);
        }
        Expr::Neg(a) => names(a, out),
        Expr::Two(_, a, b) => {
            names(a, out);
            names(b, out);
        }
        Expr::Call(f, a) => {
            for (i, x) in a.iter().enumerate() {
                match x {
                    Expr::Name(c) if f == "sum" || f == "sumif" && i < 2 => {
                        out.insert(c.clone(), true);
                    }
                    _ => names(x, out),
                }
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct No;
    impl Names for No {
        fn get(&self, n: &str) -> Option<Val> {
            (n == "a").then_some(Val::Num(5 * ONE))
        }
        fn column(&self, _: &str) -> Option<Vec<Val>> {
            None
        }
        fn balance(&self, _: &str, _: bool) -> i128 {
            0
        }
    }
    fn at(t: &str) -> i128 {
        eval(&parse(t).unwrap(), &No).unwrap().num()
    }

    #[test]
    fn works_out_formulas() {
        assert_eq!(at("1 + 2 * 3 - (4 - 2) / 4"), 6_500_000_000);
        assert_eq!(at("if(a > 4, max(a, 9), 0)"), 9 * ONE);
        assert_eq!(at("round(1000 * 7.55%, 0)"), 76 * ONE);
        assert_eq!(at("-a + 5"), 0);
        assert!(parse("1 +").is_err() && parse("foo(1)").is_err() && parse("(1").is_err() && parse("min(1)").is_err());
        assert!(eval(&parse("b").unwrap(), &No).is_err());
    }

    #[test]
    fn no_formula_can_stop_the_program() {
        let long = |a: &str, n: usize, z: &str| format!("{}{z}", a.repeat(n));
        assert!(parse(&long("-", 1_000_000, "1")).is_err() && parse(&long("1+", 100_000, "1")).is_err());
        assert_eq!((at(&long("-", 1_501, "1")), at(&long("1+", 999, "1"))), (-ONE, 1_000 * ONE));
        // Dates far beyond the calendar, and figures that no trial balance could hold.
        assert_eq!(at("months(1, 999999999999999)"), at("months(1, 2958465)"));
        assert!(eval(&parse("999999999999999 * 999999999999999 * 999").unwrap(), &No).is_err());
        assert!(eval(&parse("999999999999999 / 0.000000001 / 0.000000001").unwrap(), &No).is_err());
        assert!(Val::Num(at("999999999999999 * 10")).amount().is_err() && Val::Num(5 * ONE).amount() == Ok(500));
        // Each division names its divisor twice in Excel.
        let deep = parse(&format!("{}a{}", "1/(".repeat(35), ")".repeat(35))).unwrap();
        assert!(excel(&deep, &|_| Some("B2".into()), &|_| "1".into()).len() < EXCEL);
    }

    #[test]
    fn a_lease_of_three_years_at_ten_per_cent() {
        assert_eq!(Val::Num(at("pv(10%, 3, 3993000)")).paise(), 993_000_000);
        assert_eq!(Val::Num(at("pv(10%, 2, 3993000)")).paise(), 693_000_000);
    }

    #[test]
    fn the_wdv_rate_follows_from_the_life_and_the_residual_value() {
        // Schedule II: 15 years and 5 per cent give 18.10 per cent.
        assert_eq!(at("round(wdv(5%, 15) * 100, 2)"), 18_100_000_000);
        assert_eq!(at("round(wdv(5%, 3) * 100, 2)"), 63_160_000_000);
    }

    #[test]
    fn days_and_dates() {
        assert_eq!(serial(1900, 3, 1), 61);
        assert_eq!(day("31-03-2026").unwrap() - day("01-04-2025").unwrap(), 364);
        assert_eq!(show_day(day("29-02-2024").unwrap()), "29-02-2024");
        assert_eq!(day("2026-03-31").unwrap(), 46112);
        assert!(day("31-02-2026").is_err() && day("x").is_err());
    }

    #[test]
    fn writes_the_same_formula_for_excel() {
        let e = parse("round(a * 10% / 3, 0)").unwrap();
        let v = |e: &Expr| match e {
            Expr::Num(n) => format!("{}", *n as f64 / ONE as f64),
            _ => "?".into(),
        };
        assert_eq!(excel(&e, &|n| (n == "a").then(|| "B2".into()), &v), "ROUND(IF(3=0,0,((B2*0.1))/(3)),0)");
    }
}
