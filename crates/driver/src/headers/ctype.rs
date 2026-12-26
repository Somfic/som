//! C types as som's:
//!
//! | C                                   | som            |
//! |-------------------------------------|----------------|
//! | `char`, `short`, `int`, `long`, …   | `i8` … `u64`   |
//! | `float`, `double`, `bool`           | `f32`, `f64`, `bool` |
//! | `const char *`                      | `cstr`         |
//! | parameter `const T *`, `T *`        | `&T`, `&mut T` |
//! | `sqlite3 *`, a struct never defined | `Sqlite3`, an `extern struct` handle |
//! | any other pointer                   | `*`            |
//! | `struct Color` (by value)           | `Color`, with the same fields |
//! | field `T x[4]`                      | `[T; 4]`       |
//! | field `union { … } x`               | its member as big and as aligned as it |
//! | `enum …`                            | `i32`          |

use crate::toolchain::Target;
use serde_json::Value;
use som_base::diagnostics::{pascal_case, snake_case};
use som_lang::Primitive;
use std::collections::{BTreeMap, HashMap};

use super::identifier;
use super::names::ParamNames;

pub(super) const UNIT: &str = "()";
pub(super) const POINTER: &str = "*";
pub(super) const CSTR: &str = "cstr";

/// C's arithmetic types, each as clang spells it.
const PRIMITIVES: &[(Primitive, &[&str])] = &[
    (Primitive::Bool, &["_Bool", "bool"]),
    (Primitive::I8, &["char", "signed char"]),
    (Primitive::U8, &["unsigned char"]),
    (Primitive::I16, &["short", "short int", "signed short"]),
    (Primitive::U16, &["unsigned short", "unsigned short int"]),
    (Primitive::I32, &["int", "signed", "signed int"]),
    (Primitive::U32, &["unsigned", "unsigned int"]),
    (
        Primitive::I64,
        &["long long", "long long int", "signed long long"],
    ),
    (
        Primitive::U64,
        &["unsigned long long", "unsigned long long int"],
    ),
    (Primitive::F32, &["float"]),
    (Primitive::F64, &["double"]),
];

/// `long`, whose width depends on the target.
const LONG: &[&str] = &["long", "long int", "signed long", "signed long int"];
const UNSIGNED_LONG: &[&str] = &["unsigned long", "unsigned long int"];

/// A C `long` on `target`, signed or not.
pub(super) fn long(target: &Target, signed: bool) -> Primitive {
    match (target.long_bits(), signed) {
        (32, true) => Primitive::I32,
        (32, false) => Primitive::U32,
        (_, true) => Primitive::I64,
        (_, false) => Primitive::U64,
    }
}

/// The typedefs as wide as a pointer: `usize` and `isize`, rather than whatever they
/// happen to be on the target, so the declarations are the same on 32- and 64-bit systems.
/// glibc declares some functions with its own names for them: `getline`'s `__ssize_t`.
fn pointer_sized(c: &str) -> Option<Primitive> {
    match c {
        "size_t" | "uintptr_t" | "__uintptr_t" => Some(Primitive::USize),
        "ssize_t" | "ptrdiff_t" | "intptr_t" | "__ssize_t" | "__intptr_t" => Some(Primitive::ISize),
        _ => None,
    }
}

fn primitive(c: &str, target: &Target) -> Option<Primitive> {
    if LONG.contains(&c) {
        return Some(long(target, true));
    }
    if UNSIGNED_LONG.contains(&c) {
        return Some(long(target, false));
    }
    (PRIMITIVES.iter())
        .find(|(_, spellings)| spellings.contains(&c))
        .map(|&(primitive, _)| primitive)
}

/// The type a cast in a `#define` names, `(unsigned int)`, if it's one a constant can
/// have: `int`, `unsigned`, `long`, `unsigned long`, `float` or `double`.
pub(super) fn cast_type(words: &[&str], target: &Target) -> Option<Primitive> {
    let has = |w: &str| words.contains(&w);
    if words.iter().any(|w| {
        !matches!(
            *w,
            "int" | "unsigned" | "signed" | "long" | "float" | "double" | "const"
        )
    }) {
        return None;
    }
    Some(if has("double") {
        Primitive::F64
    } else if has("float") {
        Primitive::F32
    } else if words.iter().filter(|w| **w == "long").count() >= 2 {
        if has("unsigned") {
            Primitive::U64
        } else {
            Primitive::I64
        }
    } else if has("long") {
        long(target, !has("unsigned"))
    } else if has("unsigned") {
        Primitive::U32
    } else {
        Primitive::I32
    })
}

/// A C function's signature in som types.
pub(super) struct Signature {
    pub params: Vec<(String, String)>,
    pub variadic: bool,
    /// `()` for `void`.
    pub returns: String,
}

impl Signature {
    /// `fn name(a: i32, b: &str) -> f32`
    pub fn text(&self, name: &str) -> String {
        let mut params: Vec<String> = self
            .params
            .iter()
            .map(|(n, ty)| format!("{n}: {ty}"))
            .collect();
        if self.variadic {
            params.push("...".into());
        }
        let returns = if self.returns == UNIT {
            String::new()
        } else {
            format!(" -> {}", self.returns)
        };
        format!("fn {name}({}){returns}", params.join(", "))
    }
}

/// Converts a header's C types, importing the structs they use as it goes.
#[derive(Default)]
pub(super) struct Converter {
    pub target: Target,
    /// Struct tag → its field declarations, from the header.
    records: HashMap<String, Vec<Value>>,
    /// Union tag → its field declarations.
    unions: HashMap<String, Vec<Value>>,
    /// A path to a union's member, and the name the header has for it: `S_un.S_addr` → `s_addr`.
    pub paths: HashMap<String, String>,
    /// The structs and unions a `#pragma pack(4)` holds for, by tag, each with its number.
    pub packed: HashMap<String, u64>,
    typedefs: HashMap<String, String>,
    /// The structs used so far, converted: som name → fields.
    pub structs: BTreeMap<String, Vec<(String, String)>>,
    /// Each converted struct's C tag, by som name: `MaDevice` → `ma_device`.
    pub tags: HashMap<String, String>,
    /// Structs that can't be converted, and why.
    unsupported: HashMap<String, String>,
    /// Structs the header only declares, used through pointers: som name → C tag.
    /// They become `extern struct`s, whose values are those pointers.
    pub handles: BTreeMap<String, String>,
    /// The header's enums and flags, as distinct types: C's name (a typedef's, or `enum
    /// tag`) → som's. A field or parameter of one is of the distinct type.
    pub distinct: HashMap<String, String>,
    /// Names for the parameters the header leaves unnamed.
    pub param_names: ParamNames,
}

/// The sockets' structs that a parameter pointing to one can't be a reference to: `sockaddr` stands
/// for any kind of address (`sockaddr_in`), `select` takes no `fd_set` as null, and
/// `freeaddrinfo` is given the `addrinfo` C made.
const POINTED_TO: &[&str] = &["sockaddr", "fd_set", "addrinfo"];

/// The names clang (21 and later) gives the types of library builtins, like `strlen`'s
/// `__size_t`, each with the header's own name for it, which says what it is on the target.
const CLANG_BUILTIN_TYPEDEFS: &[(&str, &str)] = &[
    ("__size_t", "size_t"),
    ("__signed_size_t", "ptrdiff_t"),
    ("__ptrdiff_t", "ptrdiff_t"),
];

impl Converter {
    pub fn of(decls: &[Value], target: &Target) -> Converter {
        let mut c = Converter {
            target: target.clone(),
            ..Converter::default()
        };
        for (builtin, named) in CLANG_BUILTIN_TYPEDEFS {
            c.typedefs.insert(builtin.to_string(), named.to_string());
        }
        for decl in decls {
            match decl["kind"].as_str() {
                Some("RecordDecl") if decl["tagUsed"] == "struct" => {
                    if let (Some(name), Some(fields)) =
                        (decl["name"].as_str(), decl["inner"].as_array())
                    {
                        c.records.insert(name.to_string(), fields.clone());
                    }
                }
                Some("RecordDecl") if decl["tagUsed"] == "union" => {
                    if let (Some(name), Some(fields)) =
                        (decl["name"].as_str(), decl["inner"].as_array())
                    {
                        c.unions.insert(name.to_string(), fields.clone());
                    }
                }
                Some("TypedefDecl") => {
                    if let (Some(name), Some(ty)) =
                        (decl["name"].as_str(), decl["type"]["qualType"].as_str())
                    {
                        c.typedefs.insert(name.to_string(), ty.to_string());
                    }
                }
                _ => {}
            }
        }
        c
    }

    pub fn signature(&mut self, decl: &Value) -> Result<Signature, String> {
        let signature = decl["type"]["qualType"].as_str().unwrap_or_default();
        let returns = self.ty(return_type(signature).ok_or("its return type is too complex")?)?;
        let declared: Vec<&Value> = (decl["inner"].as_array().into_iter().flatten())
            .filter(|param| param["kind"] == "ParmVarDecl")
            .collect();
        let types = (declared.iter())
            .map(|param| self.param_ty(self.type_text(&param["type"])))
            .collect::<Result<Vec<_>, _>>()?;
        let params = self
            .param_names(decl, &declared)
            .into_iter()
            .zip(types)
            .collect();
        Ok(Signature {
            params,
            variadic: decl["variadic"] == true,
            returns,
        })
    }

    /// What each of the parameters `declared` by `decl` is called in som: as in the header, or
    /// else as in [`Converter::param_names`], or `arg0`.
    fn param_names(&self, decl: &Value, declared: &[&Value]) -> Vec<String> {
        let own: Vec<Option<&str>> = declared.iter().map(|p| p["name"].as_str()).collect();
        let elsewhere = (own.contains(&None))
            .then(|| self.param_names.get(decl))
            .flatten();
        let mut names: Vec<String> = Vec::new();
        for (i, own) in own.iter().enumerate() {
            let name = own.or_else(|| Some(elsewhere.as_ref()?[i].as_str()));
            // `__fd`, as a C library writes it to stay clear of macros, is `fd`, unless that's
            // another parameter.
            let plain = name
                .map(|n| n.trim_start_matches('_'))
                .filter(|n| n.starts_with(|c: char| c.is_ascii_alphabetic()));
            let name = ([plain, name].into_iter().flatten())
                .map(|n| identifier(&snake_case(n)))
                .find(|n| !names.contains(n))
                .unwrap_or_else(|| format!("arg{i}"));
            names.push(name);
        }
        names
    }

    /// The function's type as C declares it, with no typedefs left, so it can be declared
    /// without the header: `void *(void *, const void *, unsigned long)`. `None` where a
    /// prototype needs more than the C types themselves: a struct, union or enum passed by
    /// value, an array, a function pointer behind a typedef.
    pub fn c_type(&self, decl: &Value) -> Option<String> {
        let signature = decl["type"]["qualType"].as_str()?;
        let returns = self.c_spelling(return_type(signature)?)?;
        let mut params = Vec::new();
        for param in decl["inner"].as_array().into_iter().flatten() {
            if param["kind"] == "ParmVarDecl" {
                params.push(self.c_spelling(param["type"]["qualType"].as_str()?)?);
            }
        }
        if decl["variadic"] == true {
            params.push("...".into());
        }
        let params = match params.is_empty() {
            true => "void".into(),
            false => params.join(", "),
        };
        let text = format!("{returns} ({params})");
        som_lang::c_function_type(&text).is_some().then_some(text)
    }

    /// `text` with each typedef replaced by what it names: `FILE *` is `struct __sFILE *`.
    fn c_spelling(&self, text: &str) -> Option<String> {
        const WORDS: &[&str] = &[
            "const",
            "volatile",
            "signed",
            "unsigned",
            "char",
            "short",
            "int",
            "long",
            "float",
            "double",
            "void",
            "_Bool",
            "struct",
            "__int128",
            "__builtin_va_list",
        ];
        const NULLABILITY: &[&str] = &[
            "_Nonnull",
            "_Nullable",
            "_Nullable_result",
            "_Null_unspecified",
        ];
        let mut text = without_restrict(text);
        for _ in 0..32 {
            let mut changed = false;
            let mut out = String::new();
            let mut rest = text.as_str();
            while let Some(start) = rest.find(|c: char| c.is_ascii_alphabetic() || c == '_') {
                out.push_str(&rest[..start]);
                let word_len = rest[start..]
                    .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                    .unwrap_or(rest.len() - start);
                let word = &rest[start..start + word_len];
                let after_struct = out.trim_end().ends_with("struct");
                // Apple's nullability, which doesn't change the type.
                if NULLABILITY.contains(&word) {
                    rest = &rest[start + word_len..];
                    continue;
                }
                match self.typedefs.get(word).filter(|u| *u != word) {
                    Some(underlying) if !after_struct => {
                        // A typedef of a function pointer or an array only reads right whole.
                        if (underlying.contains('(') || underlying.contains('['))
                            && text.trim() != word
                        {
                            return None;
                        }
                        out.push_str(&without_restrict(underlying));
                        changed = true;
                    }
                    _ if after_struct || WORDS.contains(&word) => out.push_str(word),
                    _ => return None,
                }
                rest = &rest[start + word_len..];
            }
            out.push_str(rest);
            text = out;
            if !changed {
                break;
            }
        }
        // A struct is only declared, `struct tag;`: C can point to it, not pass it.
        let by_value = text.contains("struct ") && !text.contains('*');
        let unsure = text.contains('[') || text.contains("union ") || text.contains("enum ");
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        (!by_value && !unsure).then(|| text.replace("( ", "(").replace(" )", ")"))
    }

    /// `pub fn name(a: i32, b: &str) -> f32;`
    pub fn function(&mut self, decl: &Value, name: &str) -> Result<String, String> {
        // Everything a header declares is there to be used: `pub`.
        Ok(format!("pub {};", self.signature(decl)?.text(name)))
    }

    /// Like [`Converter::ty`], except that a pointer to a struct, a number or another
    /// pointer is a reference, `&mut` unless what it points to is `const`. Return values
    /// and fields stay `*`: C can hand back NULL, or memory the caller now owns.
    pub fn param_ty(&mut self, text: &str) -> Result<String, String> {
        let text = without_restrict(text);
        // `int *const`: a pointer that can't be changed, to something that can.
        let text = text.trim();
        let text = (text.strip_suffix("const").map(str::trim_end))
            .filter(|t| t.ends_with('*'))
            .unwrap_or(text);
        let Some(pointee) = text.strip_suffix('*').map(str::trim) else {
            return self.ty(text);
        };
        if self.ty(text)? == CSTR {
            return Ok(CSTR.into());
        }
        if self.is_internal(pointee) || self.is_pointed_to(pointee) {
            return Ok(POINTER.into());
        }
        // `Callback *`, where `typedef float Callback(void *)` is a function type, not a pointer to one:
        // what C gives a function's address as. It's the function type, `fn(*) -> f32`.
        if let Some(function) = self.function_type(pointee) {
            return Ok(self
                .function_pointer(&function)
                .unwrap_or_else(|| POINTER.into()));
        }
        let constant = pointee.starts_with("const ") || pointee.ends_with(" const");
        match self.ty(pointee) {
            Ok(to)
                if to != UNIT && to != CSTR && !to.starts_with('&') && !pointee.contains('(') =>
            {
                Ok(format!("&{}{to}", if constant { "" } else { "mut " }))
            }
            // `void *`, an opaque struct, a function pointer, `const char *`.
            _ => self.ty(text),
        }
    }

    /// The som type for a C type, importing any struct it names.
    pub fn ty(&mut self, text: &str) -> Result<String, String> {
        let text = without_restrict(text);
        let text = text.trim();
        let constant = text.starts_with("const ") || text.contains(" const");
        let text = text
            .trim_start_matches("const ")
            .trim_start_matches("volatile ")
            .trim_end_matches(" const")
            .trim();

        if let Some(name) = self.distinct.get(text) {
            return Ok(name.clone());
        }
        if is_unnamed(text) {
            return Err("it uses an unnamed struct or union".into());
        }
        if let Some((element, len)) = array(text) {
            return Ok(format!("[{}; {len}]", self.ty(&element)?));
        }
        if text.contains('[') && !text.contains('(') {
            return Err("it uses an array without a length".into());
        }
        // A function pointer, `void (*)(int, void *)`: the function type, `fn(i32, *)`, so
        // what's given is checked; `*` where som can't say what it takes.
        if text.contains('(') {
            return Ok(self
                .function_pointer(text)
                .unwrap_or_else(|| POINTER.into()));
        }
        if let Some(pointee) = text.strip_suffix('*') {
            return Ok(self.pointer(pointee, constant));
        }
        if text == "void" {
            return Ok(UNIT.into());
        }
        if let Some(primitive) = pointer_sized(text) {
            return Ok(primitive.name().into());
        }
        if let Some(primitive) = primitive(text, &self.target) {
            return Ok(primitive.name().into());
        }
        if text == "long double" {
            return Err("it uses `long double`".into());
        }
        if let Some(tag) = text.strip_prefix("struct ") {
            return self.import_struct(tag);
        }
        if text.starts_with("enum ") {
            return Ok(Primitive::I32.name().into());
        }
        if text.starts_with("union ") {
            return Err("it uses a union".into());
        }
        match self.typedefs.get(text).cloned() {
            Some(underlying) if underlying != text => self.ty(&underlying),
            _ => Err(format!("it uses `{text}`, which som can't express yet")),
        }
    }

    /// `ret (*)(params)` as som's `fn(params) -> ret`, if each can be said. What it's given
    /// stays a pointer, as C gives it, maybe NULL.
    fn function_pointer(&mut self, text: &str) -> Option<String> {
        let at = text.find("(*)")?;
        let ret = text[..at].trim();
        let params = text[at + 3..].trim().strip_prefix('(')?.strip_suffix(')')?;
        let mut types = Vec::new();
        let mut depth = 0;
        let mut start = 0;
        let bytes: Vec<char> = params.chars().collect();
        let mut pieces = Vec::new();
        for (i, &c) in bytes.iter().enumerate() {
            match c {
                '(' => depth += 1,
                ')' => depth -= 1,
                ',' if depth == 0 => {
                    pieces.push(bytes[start..i].iter().collect::<String>());
                    start = i + 1;
                }
                _ => {}
            }
        }
        pieces.push(bytes[start..].iter().collect::<String>());
        for piece in pieces.iter().map(|p| p.trim()) {
            if piece.is_empty() || piece == "void" {
                continue;
            }
            if piece == "..." {
                return None;
            }
            types.push(self.ty(piece).ok()?);
        }
        let ret = match ret {
            "void" => String::new(),
            ret => format!(" -> {}", self.ty(ret).ok()?),
        };
        Some(format!("fn({}){ret}", types.join(", ")))
    }

    /// A type with its typedefs resolved, as clang writes it, except one that's a
    /// [`pointer_sized`] typedef: `size_t` rather than `unsigned long`.
    fn type_text<'v>(&self, ty: &'v Value) -> &'v str {
        let written = ty["qualType"].as_str().unwrap_or_default();
        let mut name = written
            .trim_start_matches("const ")
            .trim_end_matches(" const")
            .trim();
        // An enum or flags, which has a distinct type.
        if self.distinct.contains_key(name) {
            return written;
        }
        loop {
            if pointer_sized(name).is_some() {
                return written;
            }
            match self.typedefs.get(name).filter(|u| *u != name) {
                Some(underlying) => name = underlying,
                None => break,
            }
        }
        ty["desugaredQualType"].as_str().unwrap_or(written)
    }

    /// Whether `ty` is a struct only the library looks inside, every field named `_…`, like
    /// Windows' `FILE`, `struct _iobuf`, or only declared under a `_…` name. Not every
    /// system shows its `FILE`, so it's used through pointers everywhere.
    fn is_internal(&self, ty: &str) -> bool {
        let mut ty = ty
            .trim()
            .trim_start_matches("const ")
            .trim_end_matches(" const")
            .trim();
        while let Some(underlying) = self.typedefs.get(ty).filter(|u| **u != ty) {
            ty = underlying.trim();
        }
        let Some(tag) = ty.strip_prefix("struct ") else {
            return false;
        };
        // Only declared, with a name reserved for the C library, like WASI's `FILE`,
        // `struct _IO_FILE`.
        let Some(fields) = self.records.get(tag) else {
            return tag.starts_with('_');
        };
        let names: Vec<&str> = (fields.iter())
            .filter(|f| f["kind"] == "FieldDecl")
            .filter_map(|f| f["name"].as_str())
            .collect();
        !names.is_empty() && names.iter().all(|name| name.starts_with('_'))
    }

    /// Whether a pointer to `ty` is only that, `*`, never a reference: see [`POINTED_TO`].
    fn is_pointed_to(&self, ty: &str) -> bool {
        let ty = ty.trim().trim_start_matches("const ").trim_end_matches(" const");
        let ty = self.resolved(ty);
        POINTED_TO.contains(&ty.strip_prefix("struct ").unwrap_or(ty))
    }

    /// `ty` with the typedefs it is resolved.
    fn resolved<'t>(&'t self, ty: &'t str) -> &'t str {
        let mut ty = ty.trim();
        while let Some(underlying) = self.typedefs.get(ty).filter(|u| *u != ty) {
            ty = underlying.trim();
        }
        ty
    }

    fn pointer(&mut self, pointee: &str, constant: bool) -> String {
        let pointee = pointee.trim().trim_start_matches("const ").trim();
        if constant && pointee == "char" {
            return CSTR.into();
        }
        // `sqlite3 *`, where the header never says what's in a `sqlite3`.
        if self.is_internal(pointee) {
            return POINTER.into();
        }
        let mut pointee = pointee.to_string();
        while let Some(underlying) = self.typedefs.get(&pointee).filter(|u| **u != pointee) {
            pointee = underlying.trim().to_string();
        }
        // `WGPUBindGroupLayout const *`, a typedef of `struct …Impl *`: an array of handles.
        if pointee.trim_end_matches("const").trim_end().ends_with('*') {
            return POINTER.into();
        }
        if let Some(tag) = pointee.strip_prefix("struct ")
            && !self.records.contains_key(tag)
            && let Some(name) = self.handle(tag)
        {
            return name;
        }
        POINTER.into()
    }

    /// `name` as `ret (*)(params)`, if it's a typedef of a function type, `ret (params)`.
    fn function_type(&self, name: &str) -> Option<String> {
        let mut ty = name.trim().trim_start_matches("const ").trim().to_string();
        while let Some(underlying) = self.typedefs.get(&ty).filter(|u| **u != ty) {
            ty = underlying.trim().to_string();
        }
        let at = ty.find('(')?;
        if ty.contains("(*)") || ty.ends_with('*') {
            return None;
        }
        Some(format!("{} (*){}", ty[..at].trim(), &ty[at..]))
    }

    /// The handle type for pointers to the opaque `struct tag`, or `None` if its som name
    /// is taken by another struct.
    fn handle(&mut self, tag: &str) -> Option<String> {
        let name = pascal_case(tag);
        let taken = self.tags.contains_key(&name)
            || self.handles.get(&name).is_some_and(|other| other != tag);
        if taken {
            return None;
        }
        self.handles.insert(name.clone(), tag.to_string());
        Some(name)
    }

    /// A struct, under its som name: `struct ma_device` is `MaDevice`.
    pub fn import_struct(&mut self, tag: &str) -> Result<String, String> {
        let name = pascal_case(tag);
        match self.tags.get(&name) {
            Some(other) if other == tag => return Ok(name),
            Some(other) => {
                return Err(format!(
                    "it uses `{tag}`, which in som would be called `{name}`, like `{other}`"
                ));
            }
            None => {}
        }
        if let Some(reason) = self.unsupported.get(tag) {
            return Err(reason.clone());
        }
        if let Some(other) = self.handles.get(&name) {
            return Err(format!(
                "it uses `{tag}`, which in som would be called `{name}`, like `{other}`"
            ));
        }
        let Some(fields) = self.records.get(tag).cloned() else {
            return Err(format!(
                "it uses `struct {tag}`, which the header doesn't define"
            ));
        };
        let packed = self.packed.contains_key(tag) && self.tagged_layout(tag, &fields, false).is_none();
        if packed || is_laid_out_by_hand(&fields) {
            let reason = format!("it uses `{tag}`, which is packed or aligned in its own way");
            self.unsupported.insert(tag.to_string(), reason.clone());
            return Err(reason);
        }
        let mut converted = Vec::new();
        for (field, unnamed) in fields_of(&fields) {
            let name = field["name"].as_str().unwrap_or("(unnamed)").to_string();
            match self.field(field, unnamed) {
                Ok(field) => converted.push(field),
                Err(reason) => {
                    let reason = format!(
                        "it uses `{tag}`, whose field `{name}` can't be expressed ({reason})"
                    );
                    self.unsupported.insert(tag.to_string(), reason.clone());
                    return Err(reason);
                }
            }
        }
        self.tags.insert(name.clone(), tag.to_string());
        self.structs.insert(name.clone(), converted);
        Ok(name)
    }

    /// A field's name and som type. `unnamed` is the struct or union written in its place, if one is.
    fn field(&mut self, field: &Value, unnamed: Option<&Value>) -> Result<(String, String), String> {
        // `unsigned flag : 1`: a few bits of what C packs together, not a field of its type.
        if field["isBitfield"] == true {
            return Err("it's a bit-field".into());
        }
        let name = field["name"].as_str();
        let text = self.type_text(&field["type"]).to_string();
        let members = match (is_unnamed(&text), unnamed) {
            (true, Some(record)) if record["tagUsed"] == "union" && array(&text).is_none() => {
                record["inner"].as_array().cloned()
            }
            (true, _) => return Err("it uses an unnamed struct".into()),
            (false, _) => (self.resolved(&text).strip_prefix("union "))
                .and_then(|tag| self.unions.get(tag))
                .cloned(),
        };
        let Some(members) = members else {
            let ty = self.ty(&text)?;
            return Ok((name.unwrap_or_default().to_string(), ty));
        };
        let (member, ty) = self.union_member(&members)?;
        let name = match name {
            Some(name) => (self.paths.get(&format!("{name}.{member}"))).map_or(name, String::as_str),
            // `union { int a; float b; };`: its members are used as the struct's own.
            None => &member,
        };
        Ok((name.to_string(), ty))
    }

    /// The member a union is written as: one as big and as aligned as all of it, so what holds the
    /// union is laid out as in C. Not one with a float in it unless they're all floats, as C passes
    /// what can be either as it does whole numbers.
    fn union_member(&mut self, members: &[Value]) -> Result<(String, String), String> {
        let unsupported = || "it uses a union no member of which is laid out as it".to_string();
        if is_laid_out_by_hand(members) {
            return Err(unsupported());
        }
        let (size, align) = self.record_layout(members, true).ok_or_else(unsupported)?;
        let mut candidates = Vec::new();
        let mut all_floats = true;
        for (member, unnamed) in fields_of(members) {
            let converted = self.field(member, unnamed);
            let floats = (converted.as_ref().ok()).map(|(_, ty)| self.floats(ty));
            all_floats &= floats == Some(Floats::Only);
            if let Ok(converted) = converted
                && self.field_layout(member, unnamed) == Some((size, align))
            {
                candidates.push((converted, floats));
            }
        }
        (candidates.into_iter())
            .find(|(_, floats)| all_floats || *floats == Some(Floats::None))
            .map(|(converted, _)| converted)
            .ok_or_else(unsupported)
    }

    /// Whether som type `ty` has floats in it.
    fn floats(&self, ty: &str) -> Floats {
        if let Some(fields) = self.structs.get(ty) {
            let each: Vec<Floats> = fields.iter().map(|(_, ty)| self.floats(ty)).collect();
            return match each.first() {
                Some(first) if each.iter().all(|f| f == first) => *first,
                Some(_) => Floats::Some,
                None => Floats::None,
            };
        }
        if let Some((element, _)) = ty.strip_prefix('[').and_then(|t| t.rsplit_once(';')) {
            return self.floats(element);
        }
        match Primitive::from_name(ty).and_then(Primitive::float) {
            Some(_) => Floats::Only,
            None => Floats::None,
        }
    }

    /// The size and alignment, in bytes, of a struct with `fields`, or a union.
    fn record_layout(&mut self, fields: &[Value], union: bool) -> Option<(u64, u64)> {
        if is_laid_out_by_hand(fields) {
            return None;
        }
        let (mut size, mut align) = (0u64, 1u64);
        // The bit-fields right before: the size of their type, and how many bits are taken.
        let mut bits: Option<(u64, u64)> = None;
        for (field, unnamed) in fields_of(fields) {
            let (field_size, field_align) = self.field_layout(field, unnamed)?;
            align = align.max(field_align);
            if field["isBitfield"] == true {
                let width: u64 = field["inner"][0]["value"].as_str()?.parse().ok()?;
                // Compilers differ on how those of different types, or of no width, share room.
                if union || width == 0 || bits.is_some_and(|(of, _)| of != field_size) {
                    return None;
                }
                bits = match bits {
                    Some((of, taken)) if taken + width <= of * 8 => Some((of, taken + width)),
                    _ => {
                        // Where a bit-field starts after another kind of field differs too.
                        if bits.is_none() && size % field_size != 0 {
                            return None;
                        }
                        size += field_size;
                        Some((field_size, width))
                    }
                };
                continue;
            }
            // What's left of a bit-field's type can hold the next field, on some systems.
            if bits.take().is_some_and(|(of, taken)| taken != of * 8) {
                return None;
            }
            size = match union {
                true => size.max(field_size),
                false => size.next_multiple_of(field_align) + field_size,
            };
        }
        Some((size.next_multiple_of(align), align))
    }

    /// The layout of the struct or union `tag`; `None` too if a `#pragma pack` changes it.
    fn tagged_layout(&mut self, tag: &str, fields: &[Value], union: bool) -> Option<(u64, u64)> {
        let most = self.packed.get(tag).copied();
        self.record_layout(fields, union)
            .filter(|(_, align)| most.is_none_or(|most| *align <= most))
    }

    /// The size and alignment of a field's type, whether or not som can say it.
    fn field_layout(&mut self, field: &Value, unnamed: Option<&Value>) -> Option<(u64, u64)> {
        let text = self.type_text(&field["type"]).to_string();
        self.layout(&text, unnamed)
    }

    fn layout(&mut self, text: &str, unnamed: Option<&Value>) -> Option<(u64, u64)> {
        if let Some((element, len)) = array(text) {
            let (size, align) = self.layout(&element, unnamed)?;
            return Some((size * len, align));
        }
        if is_unnamed(text) {
            let record = unnamed?;
            return self.record_layout(record["inner"].as_array()?, record["tagUsed"] == "union");
        }
        let resolved = self.resolved(text).to_string();
        if resolved != text && array(&resolved).is_some() {
            return self.layout(&resolved, None);
        }
        if let Some(tag) = resolved.strip_prefix("struct ")
            && let Some(fields) = self.records.get(tag).cloned()
        {
            return self.tagged_layout(tag, &fields, false);
        }
        if let Some(tag) = resolved.strip_prefix("union ")
            && let Some(fields) = self.unions.get(tag).cloned()
        {
            return self.tagged_layout(tag, &fields, true);
        }
        let pointer = self.target.pointer_bytes() as u64;
        let ty = self.ty(text).ok()?;
        let size = match Primitive::from_name(&ty) {
            Some(Primitive::Bool) => 1,
            Some(Primitive::USize | Primitive::ISize | Primitive::CStr) => pointer,
            Some(primitive) => match (primitive.int(), primitive.float()) {
                (Some(int), _) => u64::from(int.bits()) / 8,
                (_, Some(float)) => if float == som_lang::FloatTy::F64 { 8 } else { 4 },
                _ => return None,
            },
            None if ty == POINTER || ty.starts_with("fn(") || self.handles.contains_key(&ty) => pointer,
            None => return None,
        };
        Some((size, size))
    }
}

/// What of a type is floats.
#[derive(Clone, Copy, PartialEq)]
enum Floats {
    None,
    Some,
    Only,
}

/// Each field in what a record's declaration holds, with the struct or union written in its place
/// (`union { … } parts;`), which clang lists right before it.
fn fields_of(inner: &[Value]) -> Vec<(&Value, Option<&Value>)> {
    let mut unnamed = None;
    let mut fields = Vec::new();
    for decl in inner {
        if decl["kind"] == "RecordDecl" && decl["name"].is_null() {
            unnamed = Some(decl);
        } else if decl["kind"] == "FieldDecl" {
            fields.push((decl, unnamed));
        }
    }
    fields
}

/// Whether a record, or a field of it, says how it's laid out: `__attribute__((packed))`.
fn is_laid_out_by_hand(inner: &[Value]) -> bool {
    let says = |v: &Value| v["kind"] == "PackedAttr" || v["kind"] == "AlignedAttr";
    (inner.iter()).any(|v| says(v) || v["inner"].as_array().is_some_and(|i| i.iter().any(says)))
}

/// An array type's element type and length: `int[2][3]` is 2 of `int[3]`. `None` for any other
/// type, and for an array of no length or none given.
fn array(text: &str) -> Option<(String, u64)> {
    let text = text.trim();
    if !text.ends_with(']') {
        return None;
    }
    // Past the file an unnamed type is written in, `union (unnamed at a[1].h:2:3)[4]`.
    let from = text.rfind(')').map_or(0, |at| at + 1);
    // An array of function pointers, `void (*[4])(int)`, ends in its parameters instead.
    let open = from + text[from..].find('[')?;
    let close = open + text[open..].find(']')?;
    let len = text[open + 1..close].parse().ok().filter(|&len| len > 0)?;
    let element = format!("{}{}", text[..open].trim_end(), &text[close + 1..]);
    Some((element, len))
}

/// Whether `text` is a struct, union or enum without a name, itself rather than a pointer to it, as
/// clang writes one: `union in_addr::(unnamed at inaddr.h:15:3)`.
fn is_unnamed(text: &str) -> bool {
    (text.contains("(unnamed ") || text.contains("(anonymous ")) && !text.ends_with('*')
}

/// `text` without `restrict`, a promise to the C compiler that pointers don't overlap,
/// which som has no use for: `char *restrict` is `char *`.
fn without_restrict(text: &str) -> String {
    text.replace("__restrict", "restrict")
        .split_inclusive(['*', ' '])
        .filter(|part| part.trim() != "restrict")
        .collect::<String>()
        .replace("*restrict", "*")
        .trim()
        .to_string()
}

/// The return type in a function type like `const char *(int, float)`: everything
/// before the parenthesised parameter list at the end.
fn return_type(signature: &str) -> Option<&str> {
    let mut signature = signature.trim();
    // `int (const char *, int) __attribute__((cdecl))`: Windows' calling convention.
    while let Some(at) = signature.rfind(" __attribute__((")
        && signature[..at].ends_with(')')
    {
        signature = signature[..at].trim_end();
    }
    if !signature.ends_with(')') {
        return None;
    }
    let mut depth = 0;
    for (i, c) in signature.char_indices().rev() {
        match c {
            ')' => depth += 1,
            '(' => {
                depth -= 1;
                if depth == 0 {
                    let returns = signature[..i].trim();
                    // `void (*(int))(int)`, a function returning a function pointer.
                    return (!returns.ends_with(')')).then_some(returns);
                }
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn return_types() {
        assert_eq!(return_type("void (int, int, const char *)"), Some("void"));
        assert_eq!(return_type("const char *(void)"), Some("const char *"));
        assert_eq!(return_type("Color (int, int (*)(int))"), Some("Color"));
        assert_eq!(
            return_type("int (const char *, int) __attribute__((cdecl))"),
            Some("int")
        );
    }

    #[test]
    fn types() {
        let mut c = Converter::default();
        c.typedefs.insert("size_t".into(), "unsigned long".into());
        assert_eq!(c.ty("const char *").unwrap(), "cstr");
        assert_eq!(c.ty("char *").unwrap(), "*");
        assert_eq!(c.ty("size_t").unwrap(), "usize");
        c.typedefs.insert("rsize_t".into(), "size_t".into());
        assert_eq!(c.ty("rsize_t").unwrap(), "usize");
        assert_eq!(c.ty("unsigned long").unwrap(), "u64");
        assert_eq!(c.ty("void (*)(int)").unwrap(), "fn(i32)");
        assert_eq!(
            c.ty("int (*)(const void *, const void *)").unwrap(),
            "fn(*, *) -> i32"
        );
        assert_eq!(c.ty("void (*)(int, ...)").unwrap(), "*");
        assert_eq!(c.ty("enum Mode").unwrap(), "i32");
        c.typedefs.insert("Handle".into(), "struct opaque *".into());
        assert_eq!(c.ty("const Handle *").unwrap(), "*");
        assert_eq!(c.ty("Handle").unwrap(), "Opaque");
        assert_eq!(c.ty("float[4]").unwrap(), "[f32; 4]");
        assert_eq!(c.ty("int[2][3]").unwrap(), "[[i32; 3]; 2]");
        assert_eq!(c.ty("char *[4]").unwrap(), "[*; 4]");
        assert!(c.ty("char[]").is_err());
        let unnamed = "union in_addr::(unnamed at inaddr.h:15:3)";
        assert!(c.ty(unnamed).is_err());
        assert_eq!(c.ty(&format!("{unnamed} *")).unwrap(), "*");
    }

    #[test]
    fn pointer_parameters_are_references() {
        let mut c = Converter::default();
        assert_eq!(c.param_ty("const float *").unwrap(), "&f32");
        assert_eq!(c.param_ty("int *").unwrap(), "&mut i32");
        assert_eq!(c.param_ty("int *const").unwrap(), "&mut i32");
        assert_eq!(c.param_ty("struct opaque **").unwrap(), "&mut Opaque");
        assert_eq!(c.param_ty("const char *").unwrap(), "cstr");
        assert_eq!(c.param_ty("const char *restrict").unwrap(), "cstr");
        assert_eq!(
            c.param_ty("FILE *restrict").unwrap(),
            c.param_ty("FILE *").unwrap()
        );
        assert_eq!(c.param_ty("void *__restrict").unwrap(), "*");
        assert_eq!(c.param_ty("const char **").unwrap(), "*");
        assert_eq!(c.param_ty("void *").unwrap(), "*");
        assert_eq!(c.param_ty("struct opaque *").unwrap(), "Opaque");
        assert_eq!(c.param_ty("void (*)(int)").unwrap(), "fn(i32)");
        assert_eq!(c.param_ty("int").unwrap(), "i32");
    }
}

#[cfg(test)]
mod function_type_tests {
    use super::*;

    #[test]
    fn a_pointer_to_a_function_typedef_is_a_function() {
        let mut c = Converter::default();
        c.typedefs
            .insert("Visit".into(), "float (void *, const int *)".into());
        assert_eq!(c.param_ty("Visit *").unwrap(), "fn(*, *) -> f32");
        assert_eq!(c.param_ty("const Visit *").unwrap(), "fn(*, *) -> f32");
        // A typedef of a pointer to a function was already one.
        c.typedefs.insert("Proc".into(), "void (*)(int)".into());
        assert_eq!(c.param_ty("Proc").unwrap(), "fn(i32)");
    }
}
