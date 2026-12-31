// ---- Pure Rust Math Expression Evaluator ----

pub fn eval_math_expression(input: &str) -> Option<f64> {
    let trimmed = input.trim();
    if trimmed.is_empty() || trimmed.len() > 160 {
        return None;
    }
    let has_math_cue = trimmed.contains('+')
        || trimmed.contains('-')
        || trimmed.contains('*')
        || trimmed.contains('/')
        || trimmed.contains('^')
        || trimmed.contains('%')
        || trimmed.contains('(')
        || trimmed.starts_with("0x")
        || trimmed.starts_with("0X");
    if !has_math_cue {
        return None;
    }

    let tokens = tokenize_math(trimmed)?;
    if tokens.is_empty() {
        return None;
    }
    let mut parser = MathParser { tokens, pos: 0 };
    let val = parser.parse_expr()?;
    if parser.pos != parser.tokens.len() || !val.is_finite() {
        return None;
    }
    Some(val)
}

#[derive(Debug, Clone)]
enum MathTok {
    Num(f64),
    Ident(String),
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Caret,
    LParen,
    RParen,
}

fn tokenize_math(s: &str) -> Option<Vec<MathTok>> {
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    let mut out = Vec::new();
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c == '0' && i + 1 < chars.len() && (chars[i + 1] == 'x' || chars[i + 1] == 'X') {
            i += 2;
            let start = i;
            while i < chars.len() && chars[i].is_ascii_hexdigit() {
                i += 1;
            }
            if i == start {
                return None;
            }
            let hex: String = chars[start..i].iter().collect();
            let v = u64::from_str_radix(&hex, 16).ok()? as f64;
            out.push(MathTok::Num(v));
            continue;
        }
        if c.is_ascii_digit() || c == '.' {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            let num_str: String = chars[start..i].iter().collect();
            let v: f64 = num_str.parse().ok()?;
            out.push(MathTok::Num(v));
            continue;
        }
        if c.is_ascii_alphabetic() {
            let start = i;
            while i < chars.len() && chars[i].is_ascii_alphanumeric() {
                i += 1;
            }
            let ident: String = chars[start..i].iter().collect::<String>().to_lowercase();
            out.push(MathTok::Ident(ident));
            continue;
        }
        match c {
            '+' => out.push(MathTok::Plus),
            '-' => out.push(MathTok::Minus),
            '*' => out.push(MathTok::Star),
            '/' => out.push(MathTok::Slash),
            '%' => out.push(MathTok::Percent),
            '^' => out.push(MathTok::Caret),
            '(' => out.push(MathTok::LParen),
            ')' => out.push(MathTok::RParen),
            _ => return None,
        }
        i += 1;
    }
    Some(out)
}

struct MathParser {
    tokens: Vec<MathTok>,
    pos: usize,
}

impl MathParser {
    fn peek(&self) -> Option<&MathTok> {
        self.tokens.get(self.pos)
    }

    fn parse_expr(&mut self) -> Option<f64> {
        let mut left = self.parse_term()?;
        while let Some(tok) = self.peek() {
            match tok {
                MathTok::Plus => {
                    self.pos += 1;
                    left += self.parse_term()?;
                }
                MathTok::Minus => {
                    self.pos += 1;
                    left -= self.parse_term()?;
                }
                _ => break,
            }
        }
        Some(left)
    }

    fn parse_term(&mut self) -> Option<f64> {
        let mut left = self.parse_power()?;
        while let Some(tok) = self.peek() {
            match tok {
                MathTok::Star => {
                    self.pos += 1;
                    left *= self.parse_power()?;
                }
                MathTok::Slash => {
                    self.pos += 1;
                    let right = self.parse_power()?;
                    if right == 0.0 {
                        return None;
                    }
                    left /= right;
                }
                MathTok::Percent => {
                    self.pos += 1;
                    let right = self.parse_power()?;
                    if right == 0.0 {
                        return None;
                    }
                    left %= right;
                }
                _ => break,
            }
        }
        Some(left)
    }

    fn parse_power(&mut self) -> Option<f64> {
        let base = self.parse_unary()?;
        if matches!(self.peek(), Some(MathTok::Caret)) {
            self.pos += 1;
            let exp = self.parse_power()?;
            Some(base.powf(exp))
        } else {
            Some(base)
        }
    }

    fn parse_unary(&mut self) -> Option<f64> {
        match self.peek() {
            Some(MathTok::Plus) => {
                self.pos += 1;
                self.parse_unary()
            }
            Some(MathTok::Minus) => {
                self.pos += 1;
                Some(-self.parse_unary()?)
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Option<f64> {
        match self.peek()?.clone() {
            MathTok::Num(v) => {
                self.pos += 1;
                Some(v)
            }
            MathTok::LParen => {
                self.pos += 1;
                let v = self.parse_expr()?;
                if !matches!(self.peek(), Some(MathTok::RParen)) {
                    return None;
                }
                self.pos += 1;
                Some(v)
            }
            MathTok::Ident(name) => {
                self.pos += 1;
                match name.as_str() {
                    "pi" => Some(std::f64::consts::PI),
                    "e" => Some(std::f64::consts::E),
                    func => {
                        if !matches!(self.peek(), Some(MathTok::LParen)) {
                            return None;
                        }
                        self.pos += 1;
                        let arg = self.parse_expr()?;
                        if !matches!(self.peek(), Some(MathTok::RParen)) {
                            return None;
                        }
                        self.pos += 1;
                        match func {
                            "sqrt" => Some(arg.sqrt()),
                            "abs" => Some(arg.abs()),
                            "round" => Some(arg.round()),
                            "floor" => Some(arg.floor()),
                            "ceil" => Some(arg.ceil()),
                            "sin" => Some(arg.sin()),
                            "cos" => Some(arg.cos()),
                            "ln" => Some(arg.ln()),
                            "log" | "log10" => Some(arg.log10()),
                            _ => None,
                        }
                    }
                }
            }
            _ => None,
        }
    }
}

pub(crate) fn format_number(val: f64) -> String {
    if (val - val.round()).abs() < 1e-10 && val.abs() < 1e15 {
        format!("{}", val.round() as i64)
    } else {
        let s = format!("{:.6}", val);
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}
