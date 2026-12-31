//! What's said when a name isn't found: a close match, a `use`, or som's way of writing what
//! another language's name was for.

use som_ast::{Expr, Id, Ident, ModuleId, Path};
use som_base::diagnostics::{closest_match, snake_case};
use som_base::foreign;
use som_base::message::{self, Message, code};
use som_base::{Fix, Notes, Span, advice, msg, reason};

use crate::names::{DefId, DefKind};
use crate::{Expect, ResolveError, Resolver};

const PRINTLN: &str = "println";

type Hint = (Notes, Vec<Fix>);

impl Resolver<'_> {
    pub(crate) fn not_found(&self, path: &Path, expect: Expect) -> ResolveError {
        let name = path.to_string();
        let span = path.span();
        let (notes, fixes) = self.suggest(path, expect).unwrap_or_default();
                match expect {
            Expect::Value => ResolveError::UnboundVariable {
                name,
                span,
                notes,
                fixes,
            },
            Expect::Func => ResolveError::UnknownFunction {
                name,
                span,
                notes,
                fixes,
            },
            Expect::Struct => ResolveError::UnknownStruct {
                name,
                span,
                notes,
                fixes,
            },
            Expect::Type => ResolveError::UnknownType {
                name,
                span,
                notes,
                fixes,
            },
            Expect::Trait => ResolveError::UnknownTrait {
                name,
                span,
                notes,
                fixes,
            },
        }
    }

    fn suggest(&self, path: &Path, expect: Expect) -> Option<Hint> {
        if path.segments.len() > 1 {
            return self.suggest_qualified(path, expect);
        }
        let span = path.span();
        let name = &*path.name().name;
        let change_to = |text: String| vec![Fix::change_to(span.clone(), text)];
        let foreign = match expect {
            Expect::Value => self.other_language_hint(name, &change_to),
            Expect::Type => foreign_type_hint(name, &change_to),
            _ => None,
        };
        (self.through_its_module(path.name(), expect, &change_to))
            .or(foreign)
            .or_else(|| {
                matches!(expect, Expect::Value | Expect::Func)
                    .then(|| self.variant_of_several(name, &change_to))
                    .flatten()
            })
            .or_else(|| self.method_hint(name, expect))
            .or_else(|| self.suggest_visible(path.name(), expect, &change_to))
            .or_else(|| self.suggest_import(name, &span, expect, &change_to))
    }

    /// `println` alone after `use som::io`, or `errno` in another file of `som::io`: a function or
    /// constant is written with its module.
    fn through_its_module(&self, name: &Ident, expect: Expect, change_to: &dyn Fn(String) -> Vec<Fix>) -> Option<Hint> {
        let here = self.cx.module;
        let own = self.own_name(here).and_then(|own| match self.imported_as(own) {
            // Something `use`d has its last name: its whole one, which a package's root has none of.
            Some(other) if other != here => {
                Some(&*self.ast.modules[here].name).filter(|n| !n.is_empty()).map(|n| (here, Some(n)))
            }
            _ => Some((here, Some(own))),
        });
        let blocks = (self.cx.block_imports.iter().rev()).map(|b| (b.module, b.alias.as_deref()));
        let uses = (self.modules.imports[here].iter())
            .map(|m| (*m, self.modules.aliases[here].get(m).map(|a| &**a)));
        let file = name.span.source.identifier();
        let (module, def, called) = own.into_iter().chain(blocks).chain(uses).find_map(|(used, called)| {
            // What this module passes on is through the `use` that brings it in.
            let passed = match used == here {
                true => vec![here],
                false => self.modules.with_reexports(std::iter::once(used)),
            };
            let def = (passed.into_iter())
                .find_map(|m| self.modules.items[m].get(&*name.name).copied())
                .filter(|&def| self.needs_module(def, file) && self.fits(def, expect) && !self.never_seen_from_here(def))?;
            Some((used, def, called.or_else(|| self.own_name(used))?))
        })?;
        let written = format!("{called}::{}", name.name);
        let what = match self.names.def(def).kind {
            DefKind::Const(_) => "a constant",
            _ => "a function",
        };
        let other = if module == here { "file" } else { "module" };
        let help = msg![what, " of another ", other, " is written with its module: ", code(&written)];
        Some((reason(help), change_to(written)))
    }

    /// `Red` alone, where more than one enum in scope has a variant of that name: which.
    fn variant_of_several(&self, name: &str, change_to: &dyn Fn(String) -> Vec<Fix>) -> Option<Hint> {
        if !self.is_variant_name(name) {
            return None;
        }
        let mut enums: Vec<String> = (self.visible_modules().collect::<Vec<_>>().into_iter())
            .flat_map(|m| self.modules.items[m].values().copied().collect::<Vec<_>>())
            .filter(|&def| self.names.variant(def, name).is_some())
            .map(|def| self.names.def(def).name.to_string())
            .collect();
        enums.sort();
        enums.dedup();
        if enums.len() < 2 {
            return None;
        }
        let written: Vec<String> = enums.iter().map(|e| format!("{e}::{name}")).collect();
        let mut help = msg!["more than one enum has a variant ", code(name), ": "];
        for (i, w) in written.iter().enumerate() {
            if i > 0 {
                help = msg![help, if i + 1 == written.len() { " or " } else { ", " }];
            }
            help = msg![help, code(w)];
        }
        let fixes = written.into_iter().flat_map(change_to).collect();
        Some((reason(help), fixes))
    }

    /// A close match among what the qualifier names: a module's items, or a struct's variants
    /// and methods.
    fn suggest_qualified(&self, path: &Path, expect: Expect) -> Option<Hint> {
        let name = &*path.name().name;
        let qualifier: Vec<&str> = path.qualifier().iter().map(|s| &*s.name).collect();
        let qualifier = qualifier.join("::");
        // `c::puts` after `use som::c`: the module it calls so.
        let imported = match path.qualifier() {
            [only] => self.imported_as(&only.name),
            _ => None,
        };
        let module = imported.or_else(|| self.module_named(&qualifier));
        let candidates: Vec<String> = if let Some(m) = module {
            (self.modules.items[m].iter())
                .filter(|&(_, &d)| self.fits(d, expect))
                .map(|(n, _)| n.to_string())
                .collect()
        } else if let Some(owner) = self.lookup(&path.segments[0], Expect::Struct)
            && path.segments.len() == 2
        {
            let variants = match self.names.def(owner).kind {
                DefKind::Struct(s) => self.names.variants(s).to_vec(),
                _ => Vec::new(),
            };
            (variants.iter())
                .map(|&v| self.names.def(v).name.to_string())
                .chain((self.names.methods_of(owner).into_iter()).map(|(n, _)| n.to_string()))
                .collect()
        } else {
            return None;
        };
        if module.is_none()
            && let Some(hint) = self.another_of_the_name(path)
        {
            return Some(hint);
        }
        if let Some(m) = best_match(name, &candidates) {
            let text = format!("{qualifier}::{m}");
            let fixes = vec![Fix::change_to(path.span(), text.clone())];
            return Some((advice(msg!["did you mean ", code(&text), "?"]), fixes));
        }
        if let Some(m) = module
            && !self.modules.items[m].contains_key(name)
        {
            let help = msg![message::module(&self.ast.modules[m].name), " has no ", code(name)];
            return Some((reason(help), Vec::new()));
        }
        self.constructors_hint(path, &qualifier, expect)
    }

    /// `Place::Torso` where `Place` is one of `scene`, found first, and `vitals`, in scope too, has a
    /// `Place` with a `Torso`: that one.
    fn another_of_the_name(&self, path: &Path) -> Option<Hint> {
        let [owner, member] = &path.segments[..] else {
            return None;
        };
        let found = self.lookup(owner, Expect::Struct)?;
        let has = |def: DefId| {
            (self.names.variant(def, &member.name)).is_some() || self.names.method(def, &member.name).is_some()
        };
        let other = (self.visible_modules().collect::<Vec<_>>().into_iter())
            .filter_map(|m| self.modules.items[m].get(&*owner.name).copied())
            .find(|&def| def != found && has(def))?;
        let full = |def: DefId| match &*self.ast.modules[self.names.def(def).module].name {
            "" => owner.name.to_string(),
            module => format!("{module}::{}", owner.name),
        };
        let written = format!("{}::{}", full(other), member.name);
        let help = msg![
            code(&*owner.name),
            " here is ",
            code(full(found)),
            ", and ",
            code(full(other)),
            " is the one with a ",
            code(&*member.name)
        ];
        Some((reason(help), vec![Fix::change_to(path.span(), written)]))
    }

    /// `sin(x)` where a number has the method: `x.sin()`, which is the GPU's `sin` in a
    /// shader and C's elsewhere.
    fn method_hint(&self, name: &str, expect: Expect) -> Option<Hint> {
        if expect != Expect::Func {
            return None;
        }
        let ty = ["f32", "f64", "i32", "i64", "u32", "u64", "usize"]
            .into_iter()
            .find(|ty| {
                (self.names.primitives_named(ty))
                    .is_some_and(|owner| self.names.method(owner, name).is_some())
            })?;
        let help = msg![
            code(name),
            " is a method of ",
            code(ty),
            " and the other numbers: ",
            code(format!("x.{name}()")),
            ", not ",
            code(format!("{name}(x)")),
        ];
        Some((reason(help), Vec::new()))
    }

    /// A close match among the names visible here.
    fn suggest_visible(
        &self,
        name: &Ident,
        expect: Expect,
        change_to: &dyn Fn(String) -> Vec<Fix>,
    ) -> Option<Hint> {
        let file = name.span.source.identifier();
        let mut visible: Vec<String> = std::iter::once(self.cx.module)
            .chain(self.modules.imports[self.cx.module].iter().copied())
            .flat_map(|m| self.modules.items[m].iter())
            .filter(|&(_, &def)| self.fits(def, expect) && !self.needs_module(def, file))
            .map(|(name, _)| name.to_string())
            .collect();
        if expect == Expect::Value {
            visible.extend(
                (self.cx.scopes.iter())
                    .flat_map(|s| s.keys())
                    .map(|n| n.to_string()),
            );
        }
        visible.sort();
        visible.dedup();
        let m = best_match(&name.name, &visible)?;
        Some((
            advice(msg!["did you mean ", expect.name(m), "?"]),
            change_to(m.to_string()),
        ))
    }

    /// Defined in a loaded module that isn't in scope here, maybe spelled in snake_case.
    fn suggest_import(
        &self,
        name: &str,
        span: &Span,
        expect: Expect,
        change_to: &dyn Fn(String) -> Vec<Fix>,
    ) -> Option<Hint> {
        let snake = snake_case(name);
        // Those named here already, the prelude's among them, aren't ones to import.
        let visible: Vec<ModuleId> = self.visible_modules().collect();
        let (module, found) = (self.ast.modules.iter_with_ids())
            .map(|(index, module)| (index, (module, &self.modules.items[index])))
            .filter(|&(index, (module, _))| !module.name.is_empty() && !visible.contains(&index))
            .find_map(|(index, (module, items))| {
                [name, snake.as_str()]
                    .into_iter()
                    .find(|n| {
                        items.get(*n).is_some_and(|&d| {
                            self.fits(d, expect) && !self.hidden_foreign(d, index)
                        })
                    })
                    .map(|found| (module, found))
            })?;
        let m = &module.name;
        // A C library's are named by it: `c::puts`, of this file's `extern "c"`.
        if let Some(library) = m.strip_prefix(som_lang::EXTERN_MODULE_PREFIX) {
            let qualified = format!("{library}::{found}");
            let help = msg![
                expect.name(found),
                " is of the C library ",
                code(library),
                ": it's written ",
                code(&qualified)
            ];
            return Some((reason(help), change_to(qualified)));
        }
        let (qualified, import) = (format!("{m}::{found}"), format!("use {m};"));
        let why = msg![
            expect.name(found),
            " is defined in module ",
            message::module(m),
            " but isn't accessible from here"
        ];
        let help = msg![
            "write ",
            code(&qualified),
            " or ",
            code(&import),
        ];
        let mut fixes = change_to(qualified);
        fixes.push(Fix::add_line(
            msg!["add ", code(&import)],
            span.source.clone(),
            &import,
        ));
        Some((reason(why).advice(help), fixes))
    }

    /// Whether `def`, in module `module`, is C's, or another library's, and this module
    /// hasn't asked for it: anything of `som::c` or a library's module, or an `extern`
    /// function. C's `printf` or `EOF` isn't what's meant where `som::c` isn't imported, nor
    /// WGSL's `sin` by `sin`.
    fn hidden_foreign(&self, def: DefId, module: ModuleId) -> bool {
        if self.modules.declared[self.cx.module].contains(&module) {
            return false;
        }
        let library = *self.ast.modules[module].name == *som_lang::LIBC_MODULE
            || self.modules.libraries.contains_key(&module);
        library
            || matches!(self.names.def(def).kind, DefKind::Func(f)
                if self.ast.funcs[f].body.is_none() && !self.ast.funcs[f].in_trait)
    }

    /// For `List::new` where `List` has no `new`: the functions that make one, those not
    /// taking `self`. Only for names other languages give constructors.
    fn constructors_hint(&self, path: &Path, qualifier: &str, expect: Expect) -> Option<Hint> {
        let name = &*path.name().name;
        if expect != Expect::Func
            || path.segments.len() != 2
            || !foreign::CONSTRUCTOR.contains(&name)
        {
            return None;
        }
        let owner = self.lookup(&path.segments[0], Expect::Struct)?;
        // With whether they take nothing at all.
        let constructors: Vec<(String, bool)> = (self.names.methods_of(owner).into_iter())
            .filter_map(|(n, def)| match self.names.def(def).kind {
                DefKind::Func(f) => {
                    let func = &self.ast.funcs[f];
                    let takes_self = (func.params.first())
                        .is_some_and(|p| &*p.name.name == som_lang::SELF_VALUE);
                    (!func.prop && !takes_self)
                        .then(|| (format!("{qualifier}::{n}"), func.params.is_empty()))
                }
                _ => None,
            })
            .collect();
        if constructors.is_empty() {
            return None;
        }
        let why = msg![code(qualifier), " has no ", code(name)];
        let mut help = msg!["to make one, use "];
        for (i, (c, _)) in constructors.iter().enumerate() {
            if i > 0 {
                help.push(if i + 1 == constructors.len() {
                    " or "
                } else {
                    ", "
                });
            }
            help.push(code(c));
        }
        // Only those taking nothing can stand in as they are: `List::new()` → `List::empty()`.
        let fixes = (constructors.iter())
            .filter(|(_, nothing)| *nothing)
            .map(|(c, _)| Fix::change_to(path.span(), c.clone()))
            .collect();
        Some((reason(why).advice(help), fixes))
    }

    /// A value named as another language names it: `null` for `none`, `this` for `self`.
    fn other_language_hint(
        &self,
        name: &str,
        change_to: &dyn Fn(String) -> Vec<Fix>,
    ) -> Option<Hint> {
        let has_self = (self.cx.scopes.iter()).any(|s| s.contains_key(som_lang::SELF_VALUE));
        let found =
            foreign::value(name).or_else(|| foreign::self_word(name).filter(|_| has_self))?;
        let help = msg!["som writes ", code(found.som), ": ", found.hint()];
        Some((reason(help), change_to(found.som.to_string())))
    }

    /// `range(n)` or `range(a, b)`, Python's count, or `puts(x)`, Ruby's print, where
    /// nothing's called that: reported, with som's way. Whether it was.
    pub(crate) fn foreign_call(&mut self, id: Id<Expr>, callee: &Path, args: &[Id<Expr>]) -> bool {
        let [segment] = callee.segments.as_slice() else {
            return false;
        };
        let name = &*segment.name;
        if self.lookup(segment, Expect::Func).is_some() {
            return false;
        }
        let span = self.ast.exprs.span(id).clone();
        let text = |e: Id<Expr>| self.ast.exprs.span(e).get_text().to_string();
        let (help, fix) = if let Some(found) = foreign::len_function(name) {
            let [of] = args else {
                return false;
            };
            let read = format!("{}.{}", text(*of), som_lang::LEN);
            let help = msg!["som writes a length ", code(&read), ": ", found.hint()];
            (help, Fix::change_to(span, read))
        } else if let Some(found) = foreign::range(name) {
            let range = match args {
                [end] => format!("0..{}", text(*end)),
                [start, end] => format!("{}..{}", text(*start), text(*end)),
                _ => return false,
            };
            let help = msg!["som writes a range ", code(&range), ": ", found.hint()];
            (help, Fix::change_to(span, range))
        } else if let Some(found) = foreign::print(name) {
            let fix = Fix::change_to(segment.span.clone(), printing(found));
            let mut fixes = vec![fix];
            fixes.extend(self.import_for(found.som, &segment.span));
            self.errors.push(ResolveError::UnknownFunction {
                name: name.to_string(),
                span: segment.span.clone(),
                notes: reason(println_hint(found)),
                fixes,
            });
            return true;
        } else {
            return false;
        };
        self.errors.push(ResolveError::UnknownFunction {
            name: name.to_string(),
            span: segment.span.clone(),
            notes: reason(help),
            fixes: vec![fix],
        });
        true
    }

    /// The `use` that names function `name` here, if it isn't already: `use som::io;` for
    /// `println`.
    fn import_for(&self, name: &str, span: &Span) -> Option<Fix> {
        let m = (self.modules.items.iter())
            .find(|(m, items)| {
                *m != self.cx.module && items.get(name).is_some_and(|&d| self.fits(d, Expect::Func))
            })
            .map(|(m, _)| m)
            .filter(|&m| !self.visible_modules().any(|seen| seen == m))?;
        let m = &self.ast.modules[m].name;
        let import = format!("use {m};");
        Some(Fix::add_line(
            msg!["add ", code(&import)],
            span.source.clone(),
            &import,
        ))
    }

    /// `console.log(x)`, `System.out.println(x)`: printing as another language does, where
    /// nothing's called its first name. Reported, with som's `println`. Whether it was.
    pub(crate) fn foreign_print(&mut self, receiver: Id<Expr>, method: &Ident) -> bool {
        let mut names = vec![&*method.name];
        let mut at = receiver;
        let root = loop {
            match &self.ast.exprs[at] {
                Expr::Field { object, field } => {
                    names.push(&field.name);
                    at = *object;
                }
                Expr::Var(path) if path.segments.len() == 1 => break &path.segments[0],
                _ => return false,
            }
        };
        names.push(&root.name);
        names.reverse();
        let path = names.join(".");
        let Some(found) = foreign::print(&path) else {
            return false;
        };
        if self.lookup(root, Expect::Value).is_some() {
            return false;
        }
        let span = self.ast.exprs.span(receiver).merge(&method.span);
        let mut fixes = vec![Fix::change_to(span.clone(), printing(found))];
        fixes.extend(self.import_for(found.som, &span));
        self.errors.push(ResolveError::UnknownFunction {
            name: path,
            span,
            notes: reason(println_hint(found)),
            fixes,
        });
        true
    }
}

/// som's function that prints, as it's written: `io::println`.
fn printing(found: &foreign::Foreign) -> String {
    format!("io::{}", found.som)
}

fn println_hint(found: &foreign::Foreign) -> Message {
    if found.som == PRINTLN {
        return msg![
            "som writes a line with ",
            code(format!("{}(…)", printing(found))),
            ": ",
            found.hint()
        ];
    }
    // `printf`'s `%d`s: som puts what's printed in the text, `"{n}"`.
    msg![
        "som writes text with ",
        code(format!("{}(…)", printing(found))),
        ", values written into the text as ",
        code("\"{x}\""),
        ": ",
        found.hint()
    ]
}

/// A type named as another language names it: `int` for `i32`.
fn foreign_type_hint(name: &str, change_to: &dyn Fn(String) -> Vec<Fix>) -> Option<Hint> {
    let found = foreign::type_name(name)?;
    // `float`: `f32` or `f64`, depending on where it's from.
    if found.som.is_empty() {
        let help = msg![
            "som's floats are ",
            code("f32"),
            " and ",
            code("f64"),
            ": ",
            found.hint()
        ];
        return Some((reason(help), Vec::new()));
    }
    let help = msg!["som writes ", code(found.som), ": ", found.hint()];
    Some((reason(help), change_to(found.som.to_string())))
}

/// The best suggestion for a misspelled `name`: its snake_case spelling if that exists
/// (`InitWindow` for `init_window`, as imported C functions are named), otherwise the
/// closest name.
fn best_match<'a>(name: &str, candidates: &'a [String]) -> Option<&'a str> {
    let snake = snake_case(name);
    (candidates.iter())
        .find(|c| snake != name && **c == snake)
        .map(String::as_str)
        .or_else(|| closest_match(name, candidates, 2))
}
