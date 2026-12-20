//! Bounded expression subset for New API v1 pricing. Costs are in micro-USD
//! until the database applies the channel multiplier and rounds once.
pub(super) use crate::entities::prices::{Context, Tokens};
use crate::error::{bad, Error, Result};
use chrono::{Datelike, Timelike, Utc};
use logos::Logos;
use serde_json::{json, Value as Data};
use std::collections::HashMap;
mod description;
pub(super) use description::{describe, describe_rows};

#[derive(Logos, PartialEq)]
#[logos(skip r"[ \t\r\n]+")]
enum Token {
    #[regex(r"[0-9]+(\.[0-9]+)?([eE][+-]?[0-9]+)?")]
    Number,
    #[regex(r#""([^"\\]|\\.)*"|'([^'\\]|\\.)*'"#)]
    Text,
    #[regex(r"[a-zA-Z_][a-zA-Z_0-9]*")]
    Name,
    #[regex(r"==|!=|<=|>=|&&|\|\||[+*/%(),?:<>!-]")]
    Op,
}

const INVALID: Error = bad("计价表达式无效，请检查变量、函数、括号及 tier 分支");
const RANGE: Error = bad("计价结果超出范围，请检查负数、除数和参数类型");
const VARS: &[&str] = &[
    "p",
    "c",
    "len",
    "cr",
    "cc",
    "cc1h",
    "cc12h",
    "img",
    "img_cr",
    "img_o",
    "ai",
    "ao",
    "image_count",
];

enum Node {
    Literal(Data),
    Var(String),
    Call(String, Vec<Node>),
    If(Box<[Node; 3]>),
}

struct Parser<'a> {
    tokens: Vec<(&'a str, Token)>,
    used: Vec<&'a str>,
}

impl Parser<'_> {
    fn peek(&self) -> &str {
        self.tokens.last().map_or("", |t| t.0)
    }
    fn eat(&mut self, s: &str) -> bool {
        if self.peek() == s {
            self.tokens.pop();
            true
        } else {
            false
        }
    }
    fn expect(&mut self, s: &str) -> Result<()> {
        self.eat(s).then_some(()).ok_or(INVALID)
    }
    fn parse(&mut self, min: u8, depth: u8) -> Result<Node> {
        if depth > 32 {
            return Err(INVALID);
        }
        let (s, token) = self.tokens.pop().ok_or(INVALID)?;
        let mut left = match token {
            Token::Number => Node::Literal(serde_json::from_str(s).map_err(|_| INVALID)?),
            Token::Text => {
                let value = if s.starts_with('"') {
                    serde_json::from_str::<String>(s).map_err(|_| INVALID)?
                } else {
                    s[1..s.len() - 1].replace("\\'", "'")
                };
                if value.contains('\0') {
                    return Err(INVALID);
                }
                Node::Literal(json!(value))
            }
            Token::Name if self.eat("(") => {
                let n = match s {
                    "max" | "min" | "has" | "tier" => 2,
                    "abs" | "ceil" | "floor" | "fixed" | "param" | "header" | "hour"
                    | "weekday" | "month" | "minute" | "day" => 1,
                    _ => return Err(INVALID),
                };
                let mut args = vec![self.parse(0, depth + 1)?];
                if n == 2 {
                    self.expect(",")?;
                    args.push(self.parse(0, depth + 1)?)
                }
                self.expect(")")?;
                Node::Call(s.into(), args)
            }
            Token::Name if VARS.contains(&s) => {
                self.used.push(s);
                Node::Var(s.into())
            }
            Token::Name if matches!(s, "true" | "false" | "nil") => Node::Literal(match s {
                "nil" => Data::Null,
                _ => json!(s == "true"),
            }),
            Token::Op if s == "(" => {
                let inner = self.parse(0, depth + 1)?;
                self.expect(")")?;
                inner
            }
            Token::Op if s == "-" || s == "!" => Node::Call(
                if s == "-" { "neg" } else { "!" }.into(),
                vec![self.parse(7, depth + 1)?],
            ),
            _ => return Err(INVALID),
        };
        loop {
            let prec = match self.peek() {
                "||" | "or" => 1,
                "&&" | "and" => 2,
                "==" | "!=" => 3,
                "<" | ">" | "<=" | ">=" => 4,
                "+" | "-" => 5,
                "*" | "/" | "%" => 6,
                _ => break,
            };
            if prec < min {
                break;
            }
            let op = self.tokens.pop().ok_or(INVALID)?.0;
            left = Node::Call(op.into(), vec![left, self.parse(prec + 1, depth + 1)?]);
        }
        if min == 0 && self.eat("?") {
            let yes = self.parse(0, depth + 1)?;
            self.expect(":")?;
            left = Node::If(Box::new([left, yes, self.parse(0, depth + 1)?]));
        }
        Ok(left)
    }
}

fn number(v: &Data) -> Result<f64> {
    v.as_f64().filter(|n| n.is_finite()).ok_or(RANGE)
}

fn boolean(v: &Data) -> Result<bool> {
    v.as_bool().ok_or(INVALID)
}

fn string(v: &Data) -> Result<&str> {
    v.as_str().ok_or(INVALID)
}

impl Node {
    // Validate both branches, including those not reached by a sample request.
    fn validate(&self, price: bool, depth: u8) -> Result<()> {
        if depth > 36 {
            return Err(INVALID);
        }
        match self {
            Self::If(parts) => {
                parts[0].validate(false, depth + 1)?;
                for item in &parts[1..] {
                    item.validate(price, depth + 1)?
                }
            }
            Self::Call(name, args) if name == "tier" && price => {
                if !matches!(&args[0],Self::Literal(Data::String(s)) if !s.is_empty() && s.len()<=128)
                {
                    return Err(INVALID);
                }
                if let Self::Call(f, a) = &args[1] {
                    if f == "fixed" {
                        return match &a[0] {
                            Self::Literal(v) if number(v)? >= 0. => Ok(()),
                            _ => Err(INVALID),
                        };
                    }
                }
                args[1].validate(false, depth + 1)?;
            }
            Self::Call(name, args) if price && name == "*" => {
                args[0].validate(true, depth + 1)?;
                args[1].validate(false, depth + 1)?;
            }
            Self::Call(name, args) if !price && name != "tier" && name != "fixed" => {
                for item in args {
                    item.validate(false, depth + 1)?
                }
            }
            Self::Literal(_) | Self::Var(_) if !price => {}
            _ => return Err(INVALID),
        }
        Ok(())
    }

    fn eval(&self, ctx: &Context, vars: &HashMap<&str, f64>, tier: &mut String) -> Result<Data> {
        let (name, args) = match self {
            Self::Var(s) => return Ok(json!(vars[s.as_str()])),
            Self::Literal(v) => return Ok(v.clone()),
            Self::If(parts) => {
                let yes = boolean(&parts[0].eval(ctx, vars, tier)?)?;
                return parts[if yes { 1 } else { 2 }].eval(ctx, vars, tier);
            }
            Self::Call(name, args) => (name.as_str(), args),
        };
        let a = args[0].eval(ctx, vars, tier)?;
        let right = |tier: &mut String| args[1].eval(ctx, vars, tier);
        let value = match name {
            "tier" => {
                *tier = string(&a)?.to_owned();
                return right(tier);
            }
            "hour" | "minute" | "weekday" | "month" | "day" => {
                let tz = string(&a)?
                    .trim()
                    .parse::<chrono_tz::Tz>()
                    .unwrap_or(chrono_tz::UTC);
                let date = ctx.now.with_timezone(&tz);
                (match name {
                    "hour" => date.hour(),
                    "minute" => date.minute(),
                    "weekday" => date.weekday().num_days_from_sunday(),
                    "month" => date.month(),
                    _ => date.day(),
                }) as f64
            }
            "param" => {
                let mut val = &ctx.body;
                for key in string(&a)?.split('.') {
                    if key == "#" && val.is_array() {
                        return Ok(json!(val.as_array().unwrap().len()));
                    }
                    val = if val.is_array() {
                        &val[key.parse::<usize>().map_err(|_| INVALID)?]
                    } else {
                        &val[key]
                    };
                }
                return Ok(if val.is_object() || val.is_array() {
                    Data::Null
                } else {
                    val.clone()
                });
            }
            "header" => {
                return Ok(json!(ctx
                    .headers
                    .get(&string(&a)?.to_ascii_lowercase())
                    .map_or("", String::as_str)))
            }
            "has" => return Ok(json!(string(&a)?.contains(string(&right(tier)?)?))),
            "!" => return Ok(json!(!boolean(&a)?)),
            "and" | "&&" => return Ok(json!(boolean(&a)? && boolean(&right(tier)?)?)),
            "or" | "||" => return Ok(json!(boolean(&a)? || boolean(&right(tier)?)?)),
            "==" | "!=" => {
                let b = right(tier)?;
                let eq = if a.is_number() && b.is_number() {
                    number(&a)? == number(&b)?
                } else {
                    a == b
                };
                return Ok(json!(eq == (name == "==")));
            }
            "neg" => -number(&a)?,
            "fixed" => number(&a)? * 1e6,
            "ceil" => number(&a)?.ceil(),
            "floor" => number(&a)?.floor(),
            "abs" => number(&a)?.abs(),
            _ => {
                let (x, y) = (number(&a)?, number(&right(tier)?)?);
                match name {
                    "+" => x + y,
                    "-" => x - y,
                    "*" => x * y,
                    "/" => x / y,
                    "%" => x % y,
                    "max" => x.max(y),
                    "min" => x.min(y),
                    "<" => return Ok(json!(x < y)),
                    ">" => return Ok(json!(x > y)),
                    "<=" => return Ok(json!(x <= y)),
                    ">=" => return Ok(json!(x >= y)),
                    _ => return Err(INVALID),
                }
            }
        };
        if !value.is_finite() {
            return Err(RANGE);
        }
        Ok(json!(value))
    }
}

pub struct Rule {
    root: Node,
    used: Vec<String>,
    ctx: Context,
}

impl Rule {
    pub fn new(source: &str, mut ctx: Context) -> Result<Self> {
        if source.len() > 4096 {
            return Err(INVALID);
        }
        ctx.now = Utc::now();
        let source = source.strip_prefix("v1:").unwrap_or(source);
        let mut tokens = Vec::new();
        for (token, span) in Token::lexer(source).spanned() {
            tokens.push((&source[span], token.map_err(|_| INVALID)?));
            if tokens.len() > 256 {
                return Err(INVALID);
            }
        }
        tokens.reverse();
        let mut parser = Parser {
            tokens,
            used: vec![],
        };
        let root = parser.parse(0, 0)?;
        if !parser.tokens.is_empty() {
            return Err(INVALID);
        }
        root.validate(true, 0)?;
        Ok(Self {
            root,
            used: parser.used.into_iter().map(String::from).collect(),
            ctx,
        })
    }
    pub fn quote(&self, t: &Tokens) -> Result<(f64, String)> {
        let used = |key: &str| self.used.iter().any(|s| s == key);
        let mut vars = HashMap::new();
        let mut input = t.p as f64;
        let mut output = t.c as f64;
        let overlap = t.img_cr.min(t.img).min(t.cr).max(0);
        for (key, count) in [
            ("cr", t.cr),
            ("cc", t.cc),
            ("cc1h", t.cc1h),
            ("cc12h", t.cc12h),
            ("img", t.img),
            ("img_cr", overlap),
            ("ai", t.ai),
            ("ao", t.ao),
            ("img_o", t.img_o),
            ("image_count", t.image_count),
        ] {
            if count < 0 {
                return Err(RANGE);
            }
            let n = if used("img_cr") && matches!(key, "cr" | "img") {
                count - overlap
            } else {
                count
            } as f64;
            vars.insert(key, n);
            if used(key) {
                match key {
                    "ao" | "img_o" => output -= n,
                    "image_count" => {}
                    _ => input -= n,
                }
            }
        }
        if t.p < 0 || t.c < 0 || t.cr > t.p {
            return Err(RANGE);
        }
        vars.extend([
            ("p", input.max(0.)),
            ("len", t.p as f64),
            ("c", output.max(0.)),
        ]);
        let mut tier = String::new();
        let usd = number(&self.root.eval(&self.ctx, &vars, &mut tier)?)? / 1e6;
        if !(0.0..1e9).contains(&usd) {
            return Err(RANGE);
        }
        Ok((usd, tier))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rule(source: &str) -> Rule {
        Rule::new(source, Context::default()).unwrap()
    }

    #[test]
    fn complete_context_and_subcategories() {
        let r = rule(
            r#"len <= 100 ? tier("base",p*2+c*8+cr+img*3+img_cr*0.5+ao*4) : tier("long",p*5)"#,
        );
        let mut t = Tokens {
            p: 100,
            c: 10,
            cr: 20,
            img: 30,
            img_cr: 10,
            ao: 2,
            ..Default::default()
        };
        assert_eq!(r.quote(&t).unwrap(), (267. / 1e6, "base".to_string()));
        t.p += 1;
        assert_eq!(r.quote(&t).unwrap().1, "long");
        assert_eq!(rule("tier('base',p+c)").quote(&t).unwrap().0, 111. / 1e6);
    }
    #[test]
    fn request_rules_and_short_circuit() {
        let r = rule(
            r#"v1:tier("base",fixed(0.04)) * image_count * (hour("Asia/Shanghai") < 24 && (true || 1/0 > 1) ? 2 : 1)"#,
        );
        assert_eq!(
            r.quote(&Tokens {
                image_count: 3,
                ..Default::default()
            })
            .unwrap()
            .0,
            0.24
        );
    }
    #[test]
    fn rejects_invalid_or_excessive_rules() {
        for source in [
            "p*2",
            "tier('a',p) + tier('b',c)",
            "tier('x',fixed(1)*p)",
            "true?tier('x',p):c",
            "tier('x',bad)",
            "tier('a',p) junk",
            &"(".repeat(300),
        ] {
            assert!(Rule::new(source, Context::default()).is_err(), "{source}");
        }
        for source in ["tier('x',-1)", "tier('x',1/0)", "tier('x',1e100)"] {
            assert!(rule(source).quote(&Tokens::default()).is_err());
        }
    }
}
