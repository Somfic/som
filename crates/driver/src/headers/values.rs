//! C's constant values that aren't `#define`d numbers, read from clang's syntax tree: an
//! enum's constants, `static const`s, and the macros that make a struct (`WGPU_BUFFER_
//! DESCRIPTOR_INIT`), which clang reads from a probe file (see [`super::clang::probe`]).

use serde_json::Value;
use std::collections::HashMap;

/// A value C works out while compiling.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum CValue {
    Int(i128),
    Float(f64),
    /// `NULL`, `(void *)0`.
    Null,
    /// What a field left out of an initializer is: all zeros.
    Zero,
    /// A struct's fields, in order.
    Fields(Vec<CValue>),
    /// A constant som has a name for: an enum's, or a `static const`. `text` is that name,
    /// `WGPUTextureFormat::Undefined`.
    Named {
        text: String,
        value: i128,
    },
}

impl CValue {
    /// The integer it is, if it's one.
    pub fn int(&self) -> Option<i128> {
        match self {
            CValue::Int(n) | CValue::Named { value: n, .. } => Some(*n),
            CValue::Zero | CValue::Null => Some(0),
            CValue::Float(_) | CValue::Fields(_) => None,
        }
    }
}

/// C's names for constants, each with its value and som's name for it.
pub(super) type Known = HashMap<String, (i128, String)>;

/// What `node`, an expression in clang's syntax tree, works out to, if it's a constant this
/// can work out.
pub(super) fn eval(node: &Value, known: &Known) -> Option<CValue> {
    let inner = |i: usize| node["inner"].get(i);
    match node["kind"].as_str()? {
        "IntegerLiteral" | "CharacterLiteral" => {
            let value = &node["value"];
            value
                .as_str()
                .and_then(|v| v.parse().ok())
                .or_else(|| value.as_i64().map(i128::from))
                .map(CValue::Int)
        }
        "FloatingLiteral" => node["value"].as_str()?.parse().ok().map(CValue::Float),
        "ImplicitValueInitExpr" => Some(CValue::Zero),
        "InitListExpr" => {
            let items = node["inner"]
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_default();
            items
                .iter()
                .map(|item| eval(item, known))
                .collect::<Option<_>>()
                .map(CValue::Fields)
        }
        "ParenExpr" | "CompoundLiteralExpr" | "ConstantExpr" | "FullExpr" => eval(inner(0)?, known),
        "ImplicitCastExpr" | "CStyleCastExpr" => {
            let value = eval(inner(0)?, known)?;
            let to = node["type"]["qualType"].as_str().unwrap_or_default();
            // `(void *)0`: a null pointer.
            if to.ends_with('*') || node["castKind"] == "NullToPointer" {
                return (value.int() == Some(0)).then_some(CValue::Null);
            }
            Some(match (node["castKind"].as_str(), value) {
                (Some("IntegralToFloating"), v) => CValue::Float(v.int()? as f64),
                (Some("FloatingToIntegral"), CValue::Float(x)) => CValue::Int(x as i128),
                // A cast between integers keeps the name: `(WGPUBufferUsage)WGPUBufferUsage_None`.
                (_, v) => v,
            })
        }
        "UnaryOperator" => {
            let value = eval(inner(0)?, known)?;
            match node["opcode"].as_str()? {
                "-" => match value {
                    CValue::Float(x) => Some(CValue::Float(-x)),
                    v => Some(CValue::Int(-v.int()?)),
                },
                "+" => Some(value),
                _ => None,
            }
        }
        "BinaryOperator" => {
            let (lhs, rhs) = (
                eval(inner(0)?, known)?.int()?,
                eval(inner(1)?, known)?.int()?,
            );
            let value = match node["opcode"].as_str()? {
                "|" => lhs | rhs,
                "&" => lhs & rhs,
                "^" => lhs ^ rhs,
                "+" => lhs + rhs,
                "-" => lhs - rhs,
                "*" => lhs * rhs,
                "<<" => lhs.checked_shl(u32::try_from(rhs).ok()?)?,
                ">>" => lhs >> u32::try_from(rhs).ok()?,
                _ => return None,
            };
            Some(CValue::Int(value))
        }
        // `NAN` and `INFINITY`, which `math.h` makes with the compiler's own.
        "CallExpr" => {
            let callee = callee_name(inner(0)?)?;
            match callee.trim_end_matches(['f', 'l']) {
                "__builtin_nan" | "__builtin_nans" => Some(CValue::Float(f64::NAN)),
                "__builtin_inf" | "__builtin_huge_val" => Some(CValue::Float(f64::INFINITY)),
                _ => None,
            }
        }
        "DeclRefExpr" => {
            let name = node["referencedDecl"]["name"].as_str()?;
            let (value, text) = known.get(name)?;
            Some(CValue::Named {
                text: text.clone(),
                value: *value,
            })
        }
        _ => None,
    }
}

/// The name of the function a call's callee names, through the casts clang puts around it.
fn callee_name(node: &Value) -> Option<&str> {
    match node["kind"].as_str()? {
        "DeclRefExpr" => node["referencedDecl"]["name"].as_str(),
        _ => callee_name(node["inner"].get(0)?),
    }
}
