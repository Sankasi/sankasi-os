//! BL2675: Calculator expression evaluator with inline error handling.
//!
//! Division by zero, overflow (>1e100), and invalid expressions show inline
//! error messages in danger token 14 px below the display without clearing input.
//! Error clears on next valid keystroke. Error text uses human-readable messages
//! with no error codes: "Cannot divide by zero", "Result too large", "Invalid expression".

/// Maximum absolute value before overflow is reported.
pub const OVERFLOW_THRESHOLD: f64 = 1e100;

/// Error state for the calculator display.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CalcError {
    /// Division by zero attempted.
    DivideByZero,
    /// Result exceeds OVERFLOW_THRESHOLD.
    Overflow,
    /// Expression could not be parsed or evaluated.
    InvalidExpression,
}

impl CalcError {
    /// Human-readable error message for display (no codes).
    pub fn message(&self) -> &'static str {
        match self {
            CalcError::DivideByZero => "Cannot divide by zero",
            CalcError::Overflow => "Result too large",
            CalcError::InvalidExpression => "Invalid expression",
        }
    }
}

/// Result of evaluating a calculator expression.
#[derive(Clone, Debug, PartialEq)]
pub enum EvalResult {
    /// Successful evaluation with numeric result.
    Ok(f64),
    /// Evaluation failed with an error.
    Err(CalcError),
}

/// The calculator state machine: tracks input buffer, display value, and error state.
#[derive(Clone, Debug)]
pub struct CalculatorState {
    /// The current input expression being built by keystrokes.
    pub input: String,
    /// The last successfully computed result (displayed when no error).
    pub display: Option<f64>,
    /// Current error state (None when no error).
    pub error: Option<CalcError>,
}

impl CalculatorState {
    pub fn new() -> Self {
        Self {
            input: String::new(),
            display: None,
            error: None,
        }
    }

    /// Whether an error is currently displayed.
    pub fn has_error(&self) -> bool {
        self.error.is_some()
    }

    /// The current error message, if any.
    pub fn error_message(&self) -> Option<&'static str> {
        self.error.as_ref().map(|e| e.message())
    }

    /// Process a keystroke. Valid keystrokes clear any active error.
    /// Returns true if the keystroke was accepted.
    pub fn keypress(&mut self, key: char) -> bool {
        // Valid calculator keys: digits, operators, decimal point, parentheses, equals.
        let valid = key.is_ascii_digit()
            || matches!(key, '+' | '-' | '*' | '/' | '.' | '(' | ')' | '=' | ' ')
            || key == '\u{00D7}' // × multiplication sign
            || key == '\u{00F7}'; // ÷ division sign

        if !valid {
            return false;
        }

        // BL2675: error clears on next valid keystroke.
        if self.error.is_some() {
            self.error = None;
            // If the user types a digit after an error, start fresh input.
            if key.is_ascii_digit() || key == '.' {
                self.input.clear();
            }
        }

        if key == '=' {
            self.evaluate();
        } else {
            // Normalize Unicode operators to ASCII.
            let normalized = match key {
                '\u{00D7}' => '*',
                '\u{00F7}' => '/',
                c => c,
            };
            self.input.push(normalized);
        }

        true
    }

    /// Evaluate the current input expression.
    pub fn evaluate(&mut self) {
        if self.input.trim().is_empty() {
            return;
        }

        match eval_expression(&self.input) {
            EvalResult::Ok(value) => {
                self.display = Some(value);
                self.error = None;
            }
            EvalResult::Err(e) => {
                // BL2675: error shown without clearing input.
                self.error = Some(e);
            }
        }
    }

    /// Set the input directly (for testing).
    pub fn set_input(&mut self, input: &str) {
        self.input = input.to_string();
        self.error = None;
    }
}

impl Default for CalculatorState {
    fn default() -> Self {
        Self::new()
    }
}

/// Evaluate a simple arithmetic expression string.
/// Supports: +, -, *, /, parentheses, decimal numbers, unary minus.
/// Returns EvalResult::Err for division by zero, overflow, or parse errors.
pub fn eval_expression(expr: &str) -> EvalResult {
    let tokens = match tokenize(expr) {
        Ok(t) => t,
        Err(_) => return EvalResult::Err(CalcError::InvalidExpression),
    };

    if tokens.is_empty() {
        return EvalResult::Err(CalcError::InvalidExpression);
    }

    let mut pos = 0;
    match parse_expr(&tokens, &mut pos) {
        Ok(value) => {
            if pos != tokens.len() {
                return EvalResult::Err(CalcError::InvalidExpression);
            }
            if value.is_nan() || value.is_infinite() {
                return EvalResult::Err(CalcError::DivideByZero);
            }
            if value.abs() > OVERFLOW_THRESHOLD {
                return EvalResult::Err(CalcError::Overflow);
            }
            EvalResult::Ok(value)
        }
        Err(e) => EvalResult::Err(e),
    }
}

/// BL2671: scientific function names recognized by the tokenizer.
const SCIENTIFIC_FUNCTIONS: &[&str] = &["sin", "cos", "tan", "log", "ln", "sqrt"];

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Number(f64),
    Op(char),
    LParen,
    RParen,
    /// BL2671: a scientific function name (sin, cos, tan, log, ln, sqrt).
    Func(String),
    /// BL2671: exponentiation operator (^).
    Caret,
}

fn tokenize(expr: &str) -> Result<Vec<Token>, ()> {
    let mut tokens = Vec::new();
    let mut chars = expr.chars().peekable();

    while let Some(&c) = chars.peek() {
        match c {
            ' ' | '\t' => {
                chars.next();
            }
            '+' | '*' | '/' => {
                tokens.push(Token::Op(c));
                chars.next();
            }
            '-' => {
                // Unary minus: at start, after operator, or after open paren.
                let is_unary = tokens.is_empty()
                    || matches!(tokens.last(), Some(Token::Op(_)) | Some(Token::LParen));
                if is_unary {
                    chars.next();
                    // Parse the number after unary minus.
                    let num = parse_number(&mut chars)?;
                    tokens.push(Token::Number(-num));
                } else {
                    tokens.push(Token::Op('-'));
                    chars.next();
                }
            }
            '(' => {
                tokens.push(Token::LParen);
                chars.next();
            }
            ')' => {
                tokens.push(Token::RParen);
                chars.next();
            }
            '0'..='9' | '.' => {
                let num = parse_number(&mut chars)?;
                tokens.push(Token::Number(num));
            }
            '^' => {
                tokens.push(Token::Caret);
                chars.next();
            }
            // BL2671: identifiers — scientific functions (sin, cos, tan, log, ln, sqrt)
            // and constants (pi, e). Must be checked before the catch-all error case.
            'a'..='z' | 'A'..='Z' => {
                let mut ident = String::new();
                while let Some(&c) = chars.peek() {
                    if c.is_ascii_alphabetic() {
                        ident.push(c);
                        chars.next();
                    } else {
                        break;
                    }
                }
                let lower = ident.to_lowercase();
                match lower.as_str() {
                    "sin" | "cos" | "tan" | "log" | "ln" | "sqrt" => {
                        tokens.push(Token::Func(lower));
                    }
                    "pi" => {
                        tokens.push(Token::Number(std::f64::consts::PI));
                    }
                    "e" => {
                        tokens.push(Token::Number(std::f64::consts::E));
                    }
                    _ => return Err(()),
                }
            }
            _ => return Err(()),
        }
    }

    Ok(tokens)
}

fn parse_number(chars: &mut std::iter::Peekable<std::str::Chars>) -> Result<f64, ()> {
    let mut s = String::new();
    let mut has_dot = false;
    let mut has_exp = false;

    while let Some(&c) = chars.peek() {
        if c.is_ascii_digit() {
            s.push(c);
            chars.next();
        } else if c == '.' && !has_dot && !has_exp {
            has_dot = true;
            s.push(c);
            chars.next();
        } else if (c == 'e' || c == 'E') && !has_exp && !s.is_empty() {
            has_exp = true;
            s.push(c);
            chars.next();
            // Optional sign after exponent.
            if let Some(&sc) = chars.peek() {
                if sc == '+' || sc == '-' {
                    s.push(sc);
                    chars.next();
                }
            }
        } else {
            break;
        }
    }

    if s.is_empty() || s == "." {
        return Err(());
    }

    s.parse::<f64>().map_err(|_| ())
}

fn parse_expr(tokens: &[Token], pos: &mut usize) -> Result<f64, CalcError> {
    let mut left = parse_term(tokens, pos)?;

    while *pos < tokens.len() {
        match &tokens[*pos] {
            Token::Op('+') => {
                *pos += 1;
                let right = parse_term(tokens, pos)?;
                left += right;
            }
            Token::Op('-') => {
                *pos += 1;
                let right = parse_term(tokens, pos)?;
                left -= right;
            }
            _ => break,
        }
    }

    Ok(left)
}

fn parse_term(tokens: &[Token], pos: &mut usize) -> Result<f64, CalcError> {
    let mut left = parse_factor(tokens, pos)?;

    while *pos < tokens.len() {
        match &tokens[*pos] {
            Token::Op('*') => {
                *pos += 1;
                let right = parse_factor(tokens, pos)?;
                left *= right;
            }
            Token::Op('/') => {
                *pos += 1;
                let right = parse_factor(tokens, pos)?;
                if right == 0.0 {
                    return Err(CalcError::DivideByZero);
                }
                left /= right;
            }
            _ => break,
        }
    }

    Ok(left)
}

fn parse_factor(tokens: &[Token], pos: &mut usize) -> Result<f64, CalcError> {
    if *pos >= tokens.len() {
        return Err(CalcError::InvalidExpression);
    }

    let base = match &tokens[*pos] {
        Token::Number(n) => {
            *pos += 1;
            *n
        }
        Token::LParen => {
            *pos += 1;
            let value = parse_expr(tokens, pos)?;
            if *pos >= tokens.len() || tokens[*pos] != Token::RParen {
                return Err(CalcError::InvalidExpression);
            }
            *pos += 1;
            value
        }
        // BL2671: scientific function call — func(expr)
        Token::Func(name) => {
            *pos += 1;
            // Expect opening parenthesis after function name.
            if *pos >= tokens.len() || tokens[*pos] != Token::LParen {
                return Err(CalcError::InvalidExpression);
            }
            *pos += 1;
            let arg = parse_expr(tokens, pos)?;
            if *pos >= tokens.len() || tokens[*pos] != Token::RParen {
                return Err(CalcError::InvalidExpression);
            }
            *pos += 1;
            apply_func(name, arg)?
        }
        _ => return Err(CalcError::InvalidExpression),
    };

    // BL2671: exponentiation — base^exponent (right-associative via recursion).
    if *pos < tokens.len() && tokens[*pos] == Token::Caret {
        *pos += 1;
        let exp = parse_factor(tokens, pos)?;
        let result = base.powf(exp);
        if result.is_nan() || result.is_infinite() {
            return Err(CalcError::Overflow);
        }
        Ok(result)
    } else {
        Ok(base)
    }
}

/// BL2671: apply a scientific function to its argument.
fn apply_func(name: &str, arg: f64) -> Result<f64, CalcError> {
    let result = match name {
        "sin" => arg.sin(),
        "cos" => arg.cos(),
        "tan" => arg.tan(),
        "log" => {
            if arg <= 0.0 {
                return Err(CalcError::InvalidExpression);
            }
            arg.log10()
        }
        "ln" => {
            if arg <= 0.0 {
                return Err(CalcError::InvalidExpression);
            }
            arg.ln()
        }
        "sqrt" => {
            if arg < 0.0 {
                return Err(CalcError::InvalidExpression);
            }
            arg.sqrt()
        }
        _ => return Err(CalcError::InvalidExpression),
    };
    if result.is_nan() || result.is_infinite() {
        return Err(CalcError::Overflow);
    }
    Ok(result)
}

#[cfg(test)]
mod bl2675_tests {
    use super::*;

    /// BL2675: division by zero shows "Cannot divide by zero" error.
    #[test]
    fn bl2675_division_by_zero_shows_correct_error() {
        let result = eval_expression("5/0");
        assert_eq!(result, EvalResult::Err(CalcError::DivideByZero));
        assert_eq!(CalcError::DivideByZero.message(), "Cannot divide by zero");
    }

    /// BL2675: overflow (>1e100) shows "Result too large" error.
    #[test]
    fn bl2675_overflow_shows_correct_error() {
        // 1e50 * 1e51 = 1e101 > 1e100
        let result = eval_expression("1e50*1e51");
        assert_eq!(result, EvalResult::Err(CalcError::Overflow));
        assert_eq!(CalcError::Overflow.message(), "Result too large");
    }

    /// BL2675: invalid expression shows "Invalid expression" error.
    #[test]
    fn bl2675_invalid_expression_shows_correct_error() {
        for expr in &["5++3", "**2", "5/", "/5", "(", ")", "5 5", "abc"] {
            let result = eval_expression(expr);
            assert_eq!(
                result,
                EvalResult::Err(CalcError::InvalidExpression),
                "BL2675: '{}' must produce InvalidExpression",
                expr
            );
        }
        assert_eq!(
            CalcError::InvalidExpression.message(),
            "Invalid expression"
        );
    }

    /// BL2675: headless test — enter "5/0", assert error visible and input preserved.
    #[test]
    fn bl2675_divide_by_zero_preserves_input_and_shows_error() {
        let mut calc = CalculatorState::new();

        // Type "5/0=" character by character.
        for c in "5/0=".chars() {
            calc.keypress(c);
        }

        assert!(calc.has_error(), "BL2675: error must be visible after 5/0=");
        assert_eq!(
            calc.error_message(),
            Some("Cannot divide by zero"),
            "BL2675: error message must be 'Cannot divide by zero'"
        );
        assert_eq!(
            calc.input, "5/0",
            "BL2675: input must be preserved after error (not cleared)"
        );
    }

    /// BL2675: typing "3" after error clears error and display shows "3".
    #[test]
    fn bl2675_valid_keystroke_clears_error() {
        let mut calc = CalculatorState::new();

        // Trigger error.
        for c in "5/0=".chars() {
            calc.keypress(c);
        }
        assert!(calc.has_error());

        // Type "3" — valid keystroke clears error.
        assert!(calc.keypress('3'), "BL2675: '3' must be accepted as valid key");
        assert!(
            !calc.has_error(),
            "BL2675: error must be cleared after valid keystroke"
        );
        assert_eq!(
            calc.input, "3",
            "BL2675: input must be '3' after error cleared and digit typed"
        );
    }

    /// BL2675: overflow case shows correct message via state machine.
    #[test]
    fn bl2675_overflow_via_state_machine() {
        let mut calc = CalculatorState::new();
        calc.set_input("1e50*1e51");
        calc.evaluate();

        assert!(calc.has_error(), "BL2675: overflow must set error");
        assert_eq!(
            calc.error_message(),
            Some("Result too large"),
            "BL2675: overflow error message must be 'Result too large'"
        );
        assert_eq!(
            calc.input, "1e50*1e51",
            "BL2675: input must be preserved after overflow error"
        );
    }

    /// BL2675: valid expressions evaluate correctly.
    #[test]
    fn bl2675_valid_expressions_evaluate_correctly() {
        assert_eq!(eval_expression("2+3"), EvalResult::Ok(5.0));
        assert_eq!(eval_expression("10-4"), EvalResult::Ok(6.0));
        assert_eq!(eval_expression("6*7"), EvalResult::Ok(42.0));
        assert_eq!(eval_expression("15/3"), EvalResult::Ok(5.0));
        assert_eq!(eval_expression("2+3*4"), EvalResult::Ok(14.0));
        assert_eq!(eval_expression("(2+3)*4"), EvalResult::Ok(20.0));
        assert_eq!(eval_expression("-5+3"), EvalResult::Ok(-2.0));
        assert_eq!(eval_expression("3.14*2"), EvalResult::Ok(6.28));
    }

    /// BL2675: error messages contain no error codes (human-readable only).
    #[test]
    fn bl2675_error_messages_contain_no_codes() {
        for error in &[
            CalcError::DivideByZero,
            CalcError::Overflow,
            CalcError::InvalidExpression,
        ] {
            let msg = error.message();
            assert!(
                !msg.contains("E") || msg.contains("zero") || msg.contains("large") || msg.contains("expression"),
                "BL2675: error message must not contain error codes: '{}'",
                msg
            );
            // No numeric codes like E001, ERR_42, etc.
            assert!(
                !msg.chars().any(|c| c.is_ascii_digit()),
                "BL2675: error message must not contain digits (no codes): '{}'",
                msg
            );
        }
    }

    /// BL2675: invalid keystrokes are rejected and don't affect state.
    #[test]
    fn bl2675_invalid_keystrokes_rejected() {
        let mut calc = CalculatorState::new();
        calc.set_input("5");

        assert!(!calc.keypress('a'), "BL2675: letter must be rejected");
        assert!(!calc.keypress('@'), "BL2675: special char must be rejected");
        assert_eq!(calc.input, "5", "BL2675: input unchanged after invalid key");
    }

    /// BL2675: error clears on operator keystroke too (not just digits).
    #[test]
    fn bl2675_error_clears_on_operator_keystroke() {
        let mut calc = CalculatorState::new();
        for c in "5/0=".chars() {
            calc.keypress(c);
        }
        assert!(calc.has_error());

        // Typing "+" should clear the error.
        calc.keypress('+');
        assert!(!calc.has_error(), "BL2675: error must clear on operator keystroke");
    }

    /// BL2675: multiple consecutive errors work correctly.
    #[test]
    fn bl2675_consecutive_errors() {
        let mut calc = CalculatorState::new();

        // First error: divide by zero.
        calc.set_input("5/0");
        calc.evaluate();
        assert_eq!(calc.error, Some(CalcError::DivideByZero));

        // Clear and trigger overflow.
        calc.error = None;
        calc.set_input("1e50*1e51");
        calc.evaluate();
        assert_eq!(calc.error, Some(CalcError::Overflow));

        // Clear and trigger invalid expression.
        calc.error = None;
        calc.set_input("5++3");
        calc.evaluate();
        assert_eq!(calc.error, Some(CalcError::InvalidExpression));
    }

    /// BL2675: boundary value — exactly 1e100 does NOT overflow.
    #[test]
    fn bl2675_boundary_1e100_does_not_overflow() {
        let result = eval_expression("1e100");
        assert_eq!(result, EvalResult::Ok(1e100), "BL2675: 1e100 must not overflow");
    }

    /// BL2675: just above threshold overflows.
    #[test]
    fn bl2675_above_threshold_overflows() {
        let result = eval_expression("1.01e100");
        assert_eq!(
            result,
            EvalResult::Err(CalcError::Overflow),
            "BL2675: 1.01e100 must overflow"
        );
    }
}

#[cfg(test)]
mod bl2671_tests {
    use super::*;

    /// BL2671: sin(π/2) evaluates to 1.0.
    #[test]
    fn bl2671_sin_pi_over_2_equals_one() {
        match eval_expression("sin(pi/2)") {
            EvalResult::Ok(v) => assert!(
                (v - 1.0).abs() < 1e-10,
                "BL2671: sin(pi/2) must equal 1.0, got {}",
                v
            ),
            EvalResult::Err(e) => panic!("BL2671: sin(pi/2) must not error: {:?}", e),
        }
    }

    /// BL2671: cos(0) evaluates to 1.0.
    #[test]
    fn bl2671_cos_zero_equals_one() {
        match eval_expression("cos(0)") {
            EvalResult::Ok(v) => assert!(
                (v - 1.0).abs() < 1e-10,
                "BL2671: cos(0) must equal 1.0, got {}",
                v
            ),
            EvalResult::Err(e) => panic!("BL2671: cos(0) must not error: {:?}", e),
        }
    }

    /// BL2671: tan(0) evaluates to 0.0.
    #[test]
    fn bl2671_tan_zero_equals_zero() {
        match eval_expression("tan(0)") {
            EvalResult::Ok(v) => assert!(
                v.abs() < 1e-10,
                "BL2671: tan(0) must equal 0.0, got {}",
                v
            ),
            EvalResult::Err(e) => panic!("BL2671: tan(0) must not error: {:?}", e),
        }
    }

    /// BL2671: log(100) evaluates to 2.0 (base-10 logarithm).
    #[test]
    fn bl2671_log_100_equals_two() {
        match eval_expression("log(100)") {
            EvalResult::Ok(v) => assert!(
                (v - 2.0).abs() < 1e-10,
                "BL2671: log(100) must equal 2.0, got {}",
                v
            ),
            EvalResult::Err(e) => panic!("BL2671: log(100) must not error: {:?}", e),
        }
    }

    /// BL2671: ln(e) evaluates to 1.0.
    #[test]
    fn bl2671_ln_e_equals_one() {
        match eval_expression("ln(e)") {
            EvalResult::Ok(v) => assert!(
                (v - 1.0).abs() < 1e-10,
                "BL2671: ln(e) must equal 1.0, got {}",
                v
            ),
            EvalResult::Err(e) => panic!("BL2671: ln(e) must not error: {:?}", e),
        }
    }

    /// BL2671: sqrt(144) evaluates to 12.0.
    #[test]
    fn bl2671_sqrt_144_equals_twelve() {
        match eval_expression("sqrt(144)") {
            EvalResult::Ok(v) => assert!(
                (v - 12.0).abs() < 1e-10,
                "BL2671: sqrt(144) must equal 12.0, got {}",
                v
            ),
            EvalResult::Err(e) => panic!("BL2671: sqrt(144) must not error: {:?}", e),
        }
    }

    /// BL2671: exponentiation — 2^10 evaluates to 1024.
    #[test]
    fn bl2671_exponentiation_two_pow_ten() {
        match eval_expression("2^10") {
            EvalResult::Ok(v) => assert!(
                (v - 1024.0).abs() < 1e-10,
                "BL2671: 2^10 must equal 1024.0, got {}",
                v
            ),
            EvalResult::Err(e) => panic!("BL2671: 2^10 must not error: {:?}", e),
        }
    }

    /// BL2671: pi constant evaluates to approximately 3.14159.
    #[test]
    fn bl2671_pi_constant_value() {
        match eval_expression("pi") {
            EvalResult::Ok(v) => assert!(
                (v - std::f64::consts::PI).abs() < 1e-10,
                "BL2671: pi must equal π, got {}",
                v
            ),
            EvalResult::Err(e) => panic!("BL2671: pi must not error: {:?}", e),
        }
    }

    /// BL2671: e constant evaluates to approximately 2.71828.
    #[test]
    fn bl2671_e_constant_value() {
        match eval_expression("e") {
            EvalResult::Ok(v) => assert!(
                (v - std::f64::consts::E).abs() < 1e-10,
                "BL2671: e must equal e, got {}",
                v
            ),
            EvalResult::Err(e) => panic!("BL2671: e must not error: {:?}", e),
        }
    }

    /// BL2671: nested scientific functions — sin(sqrt(pi^2/4)).
    #[test]
    fn bl2671_nested_scientific_functions() {
        // sin(sqrt(pi^2/4)) = sin(pi/2) = 1.0
        match eval_expression("sin(sqrt(pi^2/4))") {
            EvalResult::Ok(v) => assert!(
                (v - 1.0).abs() < 1e-10,
                "BL2671: sin(sqrt(pi^2/4)) must equal 1.0, got {}",
                v
            ),
            EvalResult::Err(e) => panic!("BL2671: nested expression must not error: {:?}", e),
        }
    }

    /// BL2671: log of negative number produces InvalidExpression.
    #[test]
    fn bl2671_log_negative_is_error() {
        assert_eq!(
            eval_expression("log(-1)"),
            EvalResult::Err(CalcError::InvalidExpression),
            "BL2671: log(-1) must produce InvalidExpression"
        );
    }

    /// BL2671: sqrt of negative number produces InvalidExpression.
    #[test]
    fn bl2671_sqrt_negative_is_error() {
        assert_eq!(
            eval_expression("sqrt(-4)"),
            EvalResult::Err(CalcError::InvalidExpression),
            "BL2671: sqrt(-4) must produce InvalidExpression"
        );
    }

    /// BL2671: combined arithmetic with scientific — 2*sin(pi/6)+1 ≈ 2.0.
    #[test]
    fn bl2671_arithmetic_with_scientific() {
        // 2*sin(pi/6)+1 = 2*0.5+1 = 2.0
        match eval_expression("2*sin(pi/6)+1") {
            EvalResult::Ok(v) => assert!(
                (v - 2.0).abs() < 1e-10,
                "BL2671: 2*sin(pi/6)+1 must equal 2.0, got {}",
                v
            ),
            EvalResult::Err(e) => panic!("BL2671: mixed expression must not error: {:?}", e),
        }
    }
}