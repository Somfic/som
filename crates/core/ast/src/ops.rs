use crate::{BinOp, Overflow};
use som_lang::LangTrait;

impl BinOp {
    pub fn symbol(self) -> &'static str {
        match self {
            BinOp::Add => "+",
            BinOp::Subtract => "-",
            BinOp::Multiply => "*",
            BinOp::Divide => "/",
            BinOp::Modulo => "%",
            BinOp::LessThan => "<",
            BinOp::GreaterThan => ">",
            BinOp::LessThanOrEqual => "<=",
            BinOp::GreaterThanOrEqual => ">=",
            BinOp::Equals => "==",
            BinOp::NotEquals => "!=",
            BinOp::And => "and",
            BinOp::Or => "or",
            BinOp::BitAnd => "&",
            BinOp::BitOr => "|",
            BinOp::BitXor => "^",
            BinOp::ShiftLeft => "<<",
            BinOp::ShiftRight => ">>",
            BinOp::AddWrapping => "+%",
            BinOp::SubtractWrapping => "-%",
            BinOp::MultiplyWrapping => "*%",
            BinOp::AddSaturating => "+|",
            BinOp::SubtractSaturating => "-|",
            BinOp::MultiplySaturating => "*|",
        }
    }

    /// The operator without what it does past an end: `+` of `+%` and `+|`.
    pub fn plain(self) -> BinOp {
        match self {
            BinOp::AddWrapping | BinOp::AddSaturating => BinOp::Add,
            BinOp::SubtractWrapping | BinOp::SubtractSaturating => BinOp::Subtract,
            BinOp::MultiplyWrapping | BinOp::MultiplySaturating => BinOp::Multiply,
            op => op,
        }
    }

    /// What it does past either end of an integer type, for `+`, `-` and `*` and their
    /// wrapping and saturating forms; `None` for the rest, which can't go past one.
    pub fn overflow(self) -> Option<Overflow> {
        match self {
            BinOp::Add | BinOp::Subtract | BinOp::Multiply => Some(Overflow::Stop),
            BinOp::AddWrapping | BinOp::SubtractWrapping | BinOp::MultiplyWrapping => {
                Some(Overflow::Wrap)
            }
            BinOp::AddSaturating | BinOp::SubtractSaturating | BinOp::MultiplySaturating => {
                Some(Overflow::Saturate)
            }
            _ => None,
        }
    }

    /// `+%` or `+|` and the like: only integers have them.
    pub fn integers_only(self) -> bool {
        self.plain() != self
    }

    pub fn lang_trait(self) -> Option<LangTrait> {
        Some(match self {
            BinOp::Equals | BinOp::NotEquals => LangTrait::Eq,
            BinOp::Add => LangTrait::Add,
            BinOp::Subtract => LangTrait::Subtract,
            BinOp::Multiply => LangTrait::Multiply,
            BinOp::Divide => LangTrait::Divide,
            BinOp::LessThan
            | BinOp::GreaterThan
            | BinOp::LessThanOrEqual
            | BinOp::GreaterThanOrEqual => LangTrait::Compare,
            BinOp::Modulo
            | BinOp::And
            | BinOp::Or
            | BinOp::BitAnd
            | BinOp::BitOr
            | BinOp::BitXor
            | BinOp::ShiftLeft
            | BinOp::ShiftRight
            | BinOp::AddWrapping
            | BinOp::SubtractWrapping
            | BinOp::MultiplyWrapping
            | BinOp::AddSaturating
            | BinOp::SubtractSaturating
            | BinOp::MultiplySaturating => return None,
        })
    }

    pub fn is_arithmetic(self) -> bool {
        matches!(
            self,
            BinOp::Add | BinOp::Subtract | BinOp::Multiply | BinOp::Divide | BinOp::Modulo
        ) || self.integers_only()
            || self.is_bitwise()
    }

    pub fn is_bitwise(self) -> bool {
        matches!(
            self,
            BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor | BinOp::ShiftLeft | BinOp::ShiftRight
        )
    }

    pub fn is_comparison(self) -> bool {
        matches!(
            self,
            BinOp::LessThan
                | BinOp::GreaterThan
                | BinOp::LessThanOrEqual
                | BinOp::GreaterThanOrEqual
                | BinOp::Equals
                | BinOp::NotEquals
        )
    }
}
