use som_ast::{Expr, Id, Span, Where};

use crate::Parser;

/// Where the parser is, which changes how some tokens read.
#[derive(Default)]
pub(crate) struct Context {
    /// In the condition of an `if` or `while`, where `name {` starts the body, not a
    /// constructor. Cleared again inside parentheses and blocks.
    pub condition: bool,
    /// In an `@if`'s condition, where a type can be compared with another: `T == f32`.
    pub settled: bool,
    /// In an `if`'s branch written without braces, `if c x else y`, where `else` starts the
    /// other branch, not a fallback. Cleared again inside parentheses and blocks.
    pub branch: bool,
    /// Inside `( … )` or `[ … ]`, where a new line doesn't end an expression: `(a⏎ - b)`.
    /// Cleared again inside blocks.
    pub bracketed: bool,
    /// In an `impl` or `trait` block, where methods can take `self`.
    pub impl_block: bool,
    /// In a `@contract`, where `each .places` is said of every element of `.places`.
    pub contract: bool,
    /// In a `@contract` above a variant, where `.register` is the variant's field `register`.
    pub variant_fact: bool,
    /// In an implementation whose parameters these are bound with `@pub_fields`: an `@for`
    /// over one goes through the fields seen from there.
    pub seen_fields_of: Vec<Box<str>>,
    /// In a function's parameter list, where `->` after a parameter means its `)` is missing.
    pub params: bool,
    /// In what an `impl` is for, where a slice's elements can be named bare, `[T]`:
    /// `impl Index<usize> for [T]`, whose `&self` is the slice.
    pub impl_target: bool,
    /// How many bodies written without braces (`then … end`, Python's `:`) this is in, where
    /// a line's missing `;` is noted in `foreign_semicolons`, for the body's fix.
    pub foreign_depth: usize,
    pub foreign_semicolons: Vec<Span>,
    /// In the body of a function that `yields`, where `yield` stops it.
    pub coroutine: Option<crate::coroutine::Coroutine>,
    /// The same, or in a closure or `@parallel for` in it, which can't stop.
    pub in_coroutine: bool,
    /// In `@for T in @Eq { … }`: what its impls are for.
    pub attribute_for: Option<AttributeFor>,
}

/// `@for T in @Eq`, and inside an `@if T is @fields Hash` there, its bounds.
#[derive(Clone)]
pub(crate) struct AttributeFor {
    pub param: som_ast::Ident,
    pub attribute: som_ast::Ident,
    pub optional: Option<Vec<som_ast::Bound>>,
}

/// `@require` conditions and `@test` read, for the function after them, with the
/// `///` comment above them and where they start.
#[derive(Default)]
pub(crate) struct PendingWheres {
    pub conditions: Vec<Where>,
    /// `@contract result < .capacity`.
    pub ensures: Vec<Where>,
    /// `@contract kernel(i) => i < items.len`.
    pub calls: Vec<som_ast::CallFact>,
    pub effects: Vec<som_ast::Effect>,
    /// `@contract .len <= .mem.capacity`, above a struct.
    pub always: Vec<Id<Expr>>,
    pub test: bool,
    pub draft: bool,
    /// Where `@task` is, if the function is one.
    pub task: Option<Span>,
    /// `@Copy`, `@Icon("heart")`, above a struct or enum.
    pub attributes: Vec<som_ast::Attribute>,
    /// `@attribute(Struct | Enum)` above a struct or trait, and where it is.
    pub attribute_on: Option<(som_ast::AttributeTargets, Span)>,
    pub doc: Option<String>,
    pub start: Option<Span>,
}

impl PendingWheres {
    pub fn is_empty(&self) -> bool {
        self.attribute_on.is_none() && self.only_declares_attribute()
    }

    /// Whether there's nothing but, at most, an `@attribute(…)`.
    pub fn only_declares_attribute(&self) -> bool {
        self.conditions.is_empty()
            && self.effects.is_empty()
            && self.ensures.is_empty()
            && self.calls.is_empty()
            && self.always.is_empty()
            && !self.test
            && !self.draft
            && self.task.is_none()
            && self.attributes.is_empty()
    }
}

/// The `@if`s among an impl block's members the parser is inside: what the members after
/// them need to hold.
#[derive(Default)]
pub(crate) struct MemberConditions {
    pub conditions: Vec<Id<Expr>>,
    /// For each `@if`: how many of `conditions` it added (`else @if` adds the earlier
    /// conditions, not holding), and whether the last of them is its own condition, which an
    /// `else` after it turns around.
    pub frames: Vec<(usize, bool)>,
}

impl Parser<'_> {
    /// Runs `f` with the flag `flag` picks set to `value`, then puts it back.
    pub(crate) fn with_flag<T>(
        &mut self,
        flag: fn(&mut Context) -> &mut bool,
        value: bool,
        f: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let outer = std::mem::replace(flag(&mut self.ctx), value);
        let result = f(self);
        *flag(&mut self.ctx) = outer;
        result
    }

    pub(crate) fn with_condition<T>(
        &mut self,
        in_condition: bool,
        f: impl FnOnce(&mut Self) -> T,
    ) -> T {
        self.with_flag(|c| &mut c.condition, in_condition, f)
    }

    /// Outside any condition: inside parentheses, brackets and blocks.
    pub(crate) fn nested<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        self.with_flag(|c| &mut c.bracketed, false, |p| {
            p.with_flag(|c| &mut c.branch, false, |p| p.with_condition(false, f))
        })
    }

    /// Inside parentheses or brackets, where new lines don't end what's in them.
    pub(crate) fn bracketed<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        self.nested(|p| p.with_flag(|c| &mut c.bracketed, true, f))
    }

    /// Runs `f` inside a body written without braces.
    pub(crate) fn in_foreign_body<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        self.ctx.foreign_depth += 1;
        let result = f(self);
        self.ctx.foreign_depth -= 1;
        result
    }
}
