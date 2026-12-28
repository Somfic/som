//! The names the language itself gives meaning to: built-in types and `@` words, and what
//! the compiler looks for in the standard library. A pass never spells one out on its own.

#[macro_use]
mod items;
mod builtins;
mod c_type;
mod names;
mod primitives;

pub use builtins::{Builtin, BuiltinFunc, Stage};
pub use c_type::{CFunctionType, c_function_type, c_struct_tags};
pub use items::{FailureField, LangFunc, LangStruct, LangTrait, LocationField};
pub use names::*;
pub use primitives::{FloatTy, IntTy, Primitive};
