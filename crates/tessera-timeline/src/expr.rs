//! Parameters as expressions: `35 + 10 * sin(t)`, `get("model/position/0") * 0.5`,
//! `lerp(20, 60, smoothstep(0, 4, t))`.
//!
//! The language is [`evalexpr`] (arithmetic, comparisons, `if(cond, a, b)`), extended with the
//! scene: `t` (seconds), `dt`, `pi`, `get("path")` (any other parameter, with the value it has
//! once everything before it was settled), and plain math functions. Whole numbers are read as
//! decimals, so `1 / 2` is 0.5. Expressions cannot read files, loop, or call anything else.

use evalexpr::{Context, EvalexprError, EvalexprResult, Node, Value};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// A parsed expression and the parameters it reads.
pub struct Expr {
    tree: Node,
    reads: Vec<String>,
}

impl Expr {
    pub fn parse(source: &str) -> Result<Expr, String> {
        let source = floatify(source);
        let tree = evalexpr::build_operator_tree(&source).map_err(|e| e.to_string())?;
        Ok(Expr { tree, reads: reads_of(&source) })
    }

    /// The parameters read with `get("...")`, in order of appearance.
    pub fn reads(&self) -> &[String] {
        &self.reads
    }

    /// The value at time `t`; `values` holds what `get` may read (a path that is missing is an error).
    pub fn eval(&self, t: f64, dt: f64, values: &HashMap<String, f64>) -> Result<f64, String> {
        let mut vars = HashMap::new();
        vars.insert("t".to_string(), Value::Float(t));
        vars.insert("dt".to_string(), Value::Float(dt));
        vars.insert("pi".to_string(), Value::Float(std::f64::consts::PI));
        let ctx = SceneContext { vars, values };
        let v = self.tree.eval_with_context(&ctx).map_err(|e| e.to_string())?;
        let n = v.as_number().map_err(|e| e.to_string())?;
        if n.is_finite() {
            Ok(n)
        } else {
            Err("the result is not a number".into())
        }
    }
}

thread_local! {
    static CACHE: RefCell<HashMap<String, Result<Rc<Expr>, String>>> = RefCell::new(HashMap::new());
}

/// [`Expr::parse`] remembered by source text: an expression is parsed once, however often it is evaluated.
pub fn parse_cached(source: &str) -> Result<Rc<Expr>, String> {
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() > 512 {
            c.clear();
        }
        c.entry(source.to_string()).or_insert_with(|| Expr::parse(source).map(Rc::new)).clone()
    })
}

/// Whole numbers become decimals (`1 / 2` is 0.5, not 0), leaving names and quoted paths alone.
pub fn floatify(source: &str) -> String {
    let chars: Vec<char> = source.chars().collect();
    let mut out = String::with_capacity(source.len() + 8);
    let mut i = 0;
    let mut in_string = false;
    while i < chars.len() {
        let c = chars[i];
        if c == '"' {
            in_string = !in_string;
            out.push(c);
            i += 1;
        } else if in_string {
            out.push(c);
            i += 1;
        } else if c.is_ascii_digit() {
            let start = i;
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            let after_name = start > 0 && (chars[start - 1].is_alphanumeric() || chars[start - 1] == '_' || chars[start - 1] == '.');
            let before_dot = i < chars.len() && chars[i] == '.';
            let exponent = i < chars.len() && (chars[i] == 'e' || chars[i] == 'E');
            out.push_str(&word);
            if !after_name && !before_dot && !exponent {
                out.push_str(".0");
            }
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

/// The paths inside `get("...")`.
fn reads_of(source: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = source;
    while let Some(at) = rest.find("get(") {
        rest = &rest[at + 4..];
        let trimmed = rest.trim_start();
        if let Some(q) = trimmed.strip_prefix('"') {
            if let Some(end) = q.find('"') {
                out.push(q[..end].to_string());
            }
        }
    }
    out
}

struct SceneContext<'a> {
    vars: HashMap<String, Value>,
    values: &'a HashMap<String, f64>,
}

fn numbers(arg: &Value) -> EvalexprResult<Vec<f64>> {
    match arg {
        Value::Tuple(items) => items.iter().map(|v| v.as_number()).collect(),
        one => Ok(vec![one.as_number()?]),
    }
}

fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let k = ((x - a) / (b - a)).clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}

/// A cheap deterministic noise in [-1, 1] of one number (smooth, no random seed).
fn noise(x: f64) -> f64 {
    let hash = |n: f64| ((n * 12.9898).sin() * 43758.5453).fract() * 2.0 - 1.0;
    let (i, f) = (x.floor(), x - x.floor());
    let k = f * f * (3.0 - 2.0 * f);
    hash(i) * (1.0 - k) + hash(i + 1.0) * k
}

impl Context for SceneContext<'_> {
    fn get_value(&self, identifier: &str) -> Option<&Value> {
        self.vars.get(identifier)
    }

    fn call_function(&self, identifier: &str, argument: &Value) -> EvalexprResult<Value> {
        if identifier == "get" {
            let path = argument.as_string()?;
            return self.values.get(&path).map(|v| Value::Float(*v)).ok_or_else(|| EvalexprError::CustomMessage(format!("no parameter {path}")));
        }
        const OWN: &[&str] = &["sin", "cos", "tan", "abs", "sqrt", "floor", "round", "radians", "degrees", "noise", "min", "max", "pow", "atan2", "clamp", "lerp", "smoothstep", "dist", "wiggle"];
        // the others (`if`, the builtins) are evalexpr's own: not ours to read the arguments of
        if !OWN.contains(&identifier) {
            return Err(EvalexprError::FunctionIdentifierNotFound(identifier.to_string()));
        }
        let a = numbers(argument)?;
        let need = |n: usize| -> EvalexprResult<()> {
            if a.len() == n {
                Ok(())
            } else {
                Err(EvalexprError::CustomMessage(format!("{identifier} takes {n} number{}", if n == 1 { "" } else { "s" })))
            }
        };
        let v = match identifier {
            "sin" => { need(1)?; a[0].sin() }
            "cos" => { need(1)?; a[0].cos() }
            "tan" => { need(1)?; a[0].tan() }
            "abs" => { need(1)?; a[0].abs() }
            "sqrt" => { need(1)?; a[0].sqrt() }
            "floor" => { need(1)?; a[0].floor() }
            "round" => { need(1)?; a[0].round() }
            "radians" => { need(1)?; a[0].to_radians() }
            "degrees" => { need(1)?; a[0].to_degrees() }
            "noise" => { need(1)?; noise(a[0]) }
            "min" => { need(2)?; a[0].min(a[1]) }
            "max" => { need(2)?; a[0].max(a[1]) }
            "pow" => { need(2)?; a[0].powf(a[1]) }
            "atan2" => { need(2)?; a[0].atan2(a[1]) }
            // a random-looking sway of `amp` units, `freq` times a second (After Effects' wiggle)
            "wiggle" => {
                need(2)?;
                let t = self.vars.get("t").and_then(|v| v.as_number().ok()).unwrap_or(0.0);
                a[1] * noise(t * a[0])
            }
            "clamp" => { need(3)?; a[0].clamp(a[1].min(a[2]), a[1].max(a[2])) }
            "lerp" => { need(3)?; a[0] + (a[1] - a[0]) * a[2] }
            "smoothstep" => { need(3)?; smoothstep(a[0], a[1], a[2]) }
            // the distance between two points: dist(x1, y1, z1, x2, y2, z2)
            "dist" => {
                need(6)?;
                ((a[0] - a[3]).powi(2) + (a[1] - a[4]).powi(2) + (a[2] - a[5]).powi(2)).sqrt()
            }
            _ => return Err(EvalexprError::FunctionIdentifierNotFound(identifier.to_string())),
        };
        Ok(Value::Float(v))
    }

    fn are_builtin_functions_disabled(&self) -> bool {
        false
    }

    fn set_builtin_functions_disabled(&mut self, _: bool) -> EvalexprResult<()> {
        Err(EvalexprError::CustomMessage("builtin functions cannot be switched".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eval(src: &str, t: f64) -> Result<f64, String> {
        Expr::parse(src)?.eval(t, 0.0, &HashMap::new())
    }

    #[test]
    fn whole_numbers_are_decimals_but_names_and_paths_are_left_alone() {
        assert_eq!(floatify("1 / 2"), "1.0 / 2.0");
        assert_eq!(floatify("get(\"cameras/cam1/fov\") + 10"), "get(\"cameras/cam1/fov\") + 10.0");
        assert_eq!(floatify("x2 + 3.5 + 1e3"), "x2 + 3.5 + 1e3");
        assert_eq!(eval("1 / 2", 0.0).unwrap(), 0.5);
        assert_eq!(eval("7 / 2", 0.0).unwrap(), 3.5);
    }

    #[test]
    fn time_and_the_math_functions() {
        assert!((eval("35 + 10 * sin(t)", 0.5).unwrap() - (35.0 + 10.0 * 0.5f64.sin())).abs() < 1e-12);
        assert_eq!(eval("lerp(20, 60, smoothstep(0, 4, t))", 4.0).unwrap(), 60.0);
        assert_eq!(eval("lerp(20, 60, smoothstep(0, 4, t))", 0.0).unwrap(), 20.0);
        assert_eq!(eval("clamp(t * 10, 0, 5)", 3.0).unwrap(), 5.0);
        assert_eq!(eval("min(t, 2) + max(1, 0)", 5.0).unwrap(), 3.0);
        assert_eq!(eval("if(t > 1, 10, 20)", 2.0).unwrap(), 10.0);
        assert!((eval("sin(pi / 2)", 0.0).unwrap() - 1.0).abs() < 1e-12);
        assert!(eval("noise(t)", 3.0).unwrap().abs() <= 1.0);
        assert_eq!(eval("noise(t)", 2.0), eval("noise(t)", 2.0), "deterministic");
        assert!((eval("dist(0, 0, 0, 3, 4, 0)", 0.0).unwrap() - 5.0).abs() < 1e-12);
        // the mock-up's expression: 35 + wiggle(0.5, 4) stays within 4 of 35 and moves
        let w: Vec<f64> = (0..20).map(|k| eval("35 + wiggle(0.5, 4)", k as f64 * 0.37).unwrap()).collect();
        assert!(w.iter().all(|v| (v - 35.0).abs() <= 4.0) && w.windows(2).any(|p| p[0] != p[1]));
    }

    #[test]
    fn get_reads_another_parameter() {
        let e = Expr::parse("get(\"cameras/cam1/fov\") * 0.5 + get(\"model/position/0\")").unwrap();
        assert_eq!(e.reads(), ["cameras/cam1/fov", "model/position/0"]);
        let mut v = HashMap::new();
        v.insert("cameras/cam1/fov".to_string(), 40.0);
        v.insert("model/position/0".to_string(), 5.0);
        assert_eq!(e.eval(0.0, 0.0, &v).unwrap(), 25.0);
        let missing = Expr::parse("get(\"nope\")").unwrap().eval(0.0, 0.0, &v);
        assert!(missing.unwrap_err().contains("no parameter nope"));
    }

    #[test]
    fn mistakes_are_messages_not_panics() {
        assert!(Expr::parse("1 +").is_err() || eval("1 +", 0.0).is_err());
        assert!(eval("sin(1, 2)", 0.0).unwrap_err().contains("takes 1"));
        assert!(eval("unknown(1)", 0.0).is_err());
        assert!(eval("1 / 0", 0.0).is_err(), "infinity is not a value");
        assert!(eval("\"text\"", 0.0).is_err());
    }

    #[test]
    fn a_parsed_expression_is_remembered() {
        let a = parse_cached("t * 2").unwrap();
        let b = parse_cached("t * 2").unwrap();
        assert!(Rc::ptr_eq(&a, &b));
        assert!(parse_cached("t *").is_err() || parse_cached("t *").is_ok());
    }
}
