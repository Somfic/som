//! A header's declarations, written out as som source.
//!
//! Only functions the library actually exports are written, which leaves out macros,
//! `static inline` helpers, and whatever the header pulls in from other headers. A
//! function using something som can't express yet (bit-fields, `long double`) is
//! skipped, with a comment in the generated source saying why.

use crate::toolchain::{Os, Target};
use serde_json::Value;
use som_base::diagnostics::{pascal_case, snake_case};
use std::collections::{HashMap, HashSet};
use std::fmt::Write;

use super::ctype::Converter;
use super::docs::Docs;
use super::macros::float_text;
use super::names::ParamNames;
use super::values::{CValue, Known, eval};
use super::{LIBC, identifier, macros, top_level};
use som_lang::Primitive;
use std::collections::BTreeMap;

/// The header of all of Windows' own API.
const WINDOWS_HEADER: &str = "windows.h";

/// The header's declarations as som source, and where each is declared: lines of
/// `name\tfile\tline`, for [`super::origins`].
pub(super) fn generate(
    json: &Value,
    library: Option<&str>,
    header: &str,
    own_dirs: &[std::path::PathBuf],
    exported: Option<&HashSet<String>>,
    preprocessed: &str,
    probes: &[(String, Value)],
    target: &Target,
    names: ParamNames,
) -> (String, String) {
    let decls = top_level(json);
    // All of Windows' own API, which its sockets' headers bring in: not the C library's.
    let left_out = match library {
        Some(LIBC) => macros::read_through(preprocessed, WINDOWS_HEADER),
        _ => HashSet::new(),
    };
    let mut emitter = Emitter {
        decls,
        docs: Docs::of(json),
        library,
        header,
        own_dirs,
        left_out,
        origins: String::new(),
    };
    let mut c = Converter::of(decls, target);
    c.param_names = names;
    c.paths = macros::member_paths(preprocessed);
    c.packed = macros::packed(preprocessed);
    // The C library's enums are left out, as they're mostly the system's.
    let own = library != Some(LIBC);
    let mut known = Known::new();
    let (distinct, statics) = match own {
        true => emitter.distinct_types(&mut c, &mut known),
        false => (Vec::new(), Vec::new()),
    };
    let functions = emitter.functions(&mut c, exported);
    // The header's own structs, used or not: one a library takes through a `void *`, like
    // a chained descriptor, or a `struct sockaddr *`, is still filled in by the program.
    emitter.own_structs(&mut c);
    let mut render = Renderer {
        structs: c.structs.clone(),
        distinct: distinct.iter().map(|t| t.name.clone()).collect(),
        usize_max: (1i128 << (8 * target.pointer_bytes())) - 1,
        inits: HashMap::new(),
    };

    let mut out = format!("{}{header} by the som compiler.\n", super::IMPORTED_BANNER);
    out.push_str(&functions.skipped);
    out.push('\n');
    out.push_str(&emitter.structs(&c));
    let (constants, defined) = emitter.constants(&c, &functions.names, preprocessed);
    out.push_str(&constants);
    if own {
        out.push_str(&emitter.distinct_text(&distinct));
        out.push_str(&emitter.other_statics(&mut c, &statics, &known, &render));
        out.push_str(&emitter.probed(&mut c, probes, &defined, &known, &mut render));
    }
    out.push_str(&emitter.handles(&c));
    out.push_str(&emitter.extern_block(&functions.text));
    (out, emitter.origins)
}

/// One of C's enums, or the flags a header's `static const`s are of, as a distinct type.
struct Distinct<'a> {
    name: String,
    /// The integer type it's made like.
    underlying: String,
    /// Its declaration, for its doc comment.
    decl: &'a Value,
    consts: Vec<DistinctConst>,
}

struct DistinctConst {
    name: String,
    value: i128,
    doc: Vec<String>,
}

/// Writes C's values as som, as values of the types the header's were converted to.
struct Renderer {
    structs: BTreeMap<String, Vec<(String, String)>>,
    distinct: HashSet<String>,
    /// `SIZE_MAX` on the target, which is `usize::MAX`.
    usize_max: i128,
    /// Each struct's `INIT`, as written: a field the same as one is written as it.
    inits: HashMap<String, String>,
}

impl Renderer {
    /// `value` as a value of som type `ty`, if it can be one.
    fn text(&self, value: &CValue, ty: &str) -> Option<String> {
        if let Some(fields) = self.structs.get(ty) {
            let zeros: Vec<CValue>;
            let items = match value {
                CValue::Fields(items) => items,
                CValue::Zero => {
                    zeros = vec![CValue::Zero; fields.len()];
                    &zeros
                }
                _ => return None,
            };
            if items.len() != fields.len() {
                return None;
            }
            let parts = (field_names(fields).iter().zip(fields).zip(items))
                .map(|((name, (_, field_ty)), item)| {
                    Some(format!("{name}: {}", self.text(item, field_ty)?))
                })
                .collect::<Option<Vec<_>>>()?;
            let text = format!("{ty} {{ {} }}", parts.join(", "));
            if self.inits.get(ty) == Some(&text) {
                return Some(format!("{ty}::INIT"));
            }
            return Some(text);
        }
        if self.distinct.contains(ty) {
            return match value {
                CValue::Named { text, .. } if text.starts_with(&format!("{ty}::")) => {
                    Some(text.clone())
                }
                other => Some(format!("{} as {ty}", other.int()?)),
            };
        }
        let primitive = Primitive::from_name(ty);
        if let Some(float) = primitive.and_then(Primitive::float) {
            let x = match value {
                CValue::Float(x) => *x,
                other => other.int()? as f64,
            };
            return float_text(x, float == som_lang::FloatTy::F64);
        }
        if let Some(int) = primitive.and_then(Primitive::int) {
            let n = value.int()?;
            if int == som_lang::IntTy::USize && n == self.usize_max {
                return Some("usize::MAX".into());
            }
            // `(uint32_t)-1`, as C keeps it: the largest.
            let n = match (int.is_signed(), n < 0) {
                (false, true) => n.rem_euclid(1i128 << int.bits().min(127)),
                _ => n,
            };
            return Some(n.to_string());
        }
        match ty {
            "bool" => Some((value.int()? != 0).to_string()),
            "*" => (value.int()? == 0).then(|| "som::mem::null()".into()),
            // `cstr`, a `*T`, a handle: only an empty one.
            _ => (value.int()? == 0).then(|| "som::mem::zeroed()".into()),
        }
    }
}

/// A macro's name without its struct's at the start: `INIT` of `WGPU_BUFFER_DESCRIPTOR_INIT`
/// for `WGPUBufferDescriptor`, whatever the underscores. Its whole name if it doesn't start so.
fn without_type(macro_name: &str, ty: &str) -> String {
    let ty: String = ty
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_ascii_uppercase();
    for (at, _) in macro_name.match_indices('_') {
        let prefix: String = macro_name[..at]
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .collect();
        if prefix.to_ascii_uppercase() == ty && at + 1 < macro_name.len() {
            return macro_name[at + 1..].to_string();
        }
    }
    macro_name.to_string()
}

struct Emitter<'a> {
    decls: &'a [Value],
    docs: Docs,
    library: Option<&'a str>,
    header: &'a str,
    /// Directories whose headers are the library's too, besides those named like it: what a
    /// package says its C code's `headers` are.
    own_dirs: &'a [std::path::PathBuf],
    /// Files whose functions and constants aren't written.
    left_out: HashSet<String>,
    /// Lines of `name\tfile\tline`.
    origins: String,
}

struct Functions {
    /// Each declaration, indented for the `extern` block.
    text: String,
    /// `// skipped …` lines, saying why.
    skipped: String,
    /// som name → C name, of every function written or skipped for its name.
    names: HashMap<String, String>,
}

impl<'a> Emitter<'a> {
    fn note_origin(&mut self, name: &str, decl: &Value) {
        if let Some((file, line)) = self.docs.origin(decl) {
            let _ = writeln!(self.origins, "{name}\t{file}\t{line}");
        }
    }

    /// A top-level declaration's doc comment, noting where it's declared.
    fn doc_above(&mut self, name: &str, decl: &Value) -> String {
        let doc = self.docs.write(&self.docs.above(decl, true), "");
        self.note_origin(name, decl);
        doc
    }

    fn functions(&mut self, c: &mut Converter, exported: Option<&HashSet<String>>) -> Functions {
        let mut functions = Functions {
            text: String::new(),
            skipped: String::new(),
            names: HashMap::new(),
        };
        for decl in self.decls {
            if decl["kind"] != "FunctionDecl" || decl["isImplicit"] == true {
                continue;
            }
            let Some(name) = decl["name"].as_str() else {
                continue;
            };
            if exported.is_some_and(|names| !names.contains(name)) {
                continue;
            }
            let file = decl["id"].as_str().and_then(|id| self.docs.files.get(id));
            if file.is_some_and(|file| self.left_out.contains(file)) {
                continue;
            }
            // Only in the header, so no library has it to link: Windows' `printf_s`.
            if decl["storageClass"] == "static" {
                let _ = writeln!(
                    functions.skipped,
                    "// skipped {name}: it's `static`, defined in the header"
                );
                continue;
            }
            // The C library's own internals: `_IO_getc`. Windows spells its POSIX functions
            // with one: `_access`, `_putenv_s`. Kept: where `errno` is, which C reaches
            // through a macro.
            let errno = matches!(name, "__error" | "__errno_location");
            let internal = !errno
                && (name.starts_with("__")
                    || (name.starts_with('_') && c.target.os() != Os::Windows));
            if self.library == Some(LIBC) && internal {
                continue;
            }
            // `InitWindow` is `init_window`, and links back to it by what the library's file exports.
            // The C library has no file to look in: `WSAStartup` stays as it is.
            let som_name = match self.library == Some(LIBC) {
                true => identifier(name),
                false => identifier(&snake_case(name)),
            };
            if let Some(other) = functions.names.get(&som_name) {
                if other != name {
                    let _ = writeln!(
                        functions.skipped,
                        "// skipped {name}: in som it would be called {som_name}, like {other}"
                    );
                }
                continue;
            }
            functions.names.insert(som_name.clone(), name.to_string());
            match c.function(decl, &som_name) {
                Ok(text) => {
                    let doc = self.docs.write(&self.docs.of_member(decl), "    ");
                    functions.text.push_str(&doc);
                    if let Some(c_type) = c.c_type(decl) {
                        let _ = writeln!(functions.text, "    @c_type(\"{c_type}\")");
                    }
                    self.note_origin(&som_name, decl);
                    let _ = writeln!(functions.text, "    {text}");
                }
                Err(reason) => {
                    let _ = writeln!(functions.skipped, "// skipped {name}: {reason}");
                }
            }
        }
        functions
    }

    fn structs(&mut self, c: &Converter) -> String {
        let mut out = String::new();
        for (name, fields) in &c.structs {
            let tag = c.tags[name].as_str();
            let decl = (self.decls.iter())
                .find(|d| d["kind"] == "RecordDecl" && d["name"] == tag && d["inner"].is_array());
            let field_decls: Vec<&Value> = decl
                .and_then(|d| d["inner"].as_array())
                .map(|inner| inner.iter().filter(|f| f["kind"] == "FieldDecl").collect())
                .unwrap_or_default();
            if let Some(decl) = decl {
                out.push_str(&self.doc_above(name, decl));
            }
            let _ = writeln!(out, "pub struct {name} {{");
            for (i, (field, (_, ty))) in field_names(fields).iter().zip(fields).enumerate() {
                if let Some(field_decl) = field_decls.get(i) {
                    out.push_str(&self.docs.write(&self.docs.of_member(field_decl), "    "));
                }
                let _ = writeln!(out, "    pub {field}: {ty},");
            }
            out.push_str("}\n\n");
        }
        out
    }

    /// `#define`s that stand for values: the library's own, or for the C library, any not
    /// its internals'.
    fn constants(
        &mut self,
        c: &Converter,
        functions: &HashMap<String, String>,
        preprocessed: &str,
    ) -> (String, HashSet<String>) {
        let taken: HashSet<String> = (functions.keys())
            .chain(c.structs.keys())
            .chain(c.handles.keys())
            .cloned()
            .collect();
        let (library, header, own_dirs) = (self.library, self.header, self.own_dirs);
        // Of what's left out, the constants a header that isn't defines too, if nothing did before
        // it: `WSAEWOULDBLOCK`, in `winerror.h` and `_wsa_errnos.h`.
        let left_out = &self.left_out;
        let kept = match left_out.is_empty() {
            true => HashSet::new(),
            false => {
                let files = macros::files_read(preprocessed);
                macros::names_defined_in(files.difference(left_out).map(String::as_str))
            }
        };
        let wanted = |file: &str, name: &str| match library {
            Some(LIBC) => {
                !file.starts_with('<')
                    && !name.starts_with('_')
                    && (!left_out.contains(file) || kept.contains(name))
            }
            _ => macros::library_file(file, header, own_dirs),
        };
        let record = |ty: &str| {
            let (name, fields) = (c.structs.iter()).find(|(name, _)| {
                name.as_str() == ty || c.tags.get(*name).is_some_and(|tag| tag == ty)
            })?;
            Some(macros::Record {
                name: name.clone(),
                fields: field_names(fields)
                    .into_iter()
                    .zip(fields.iter().map(|(_, ty)| ty.clone()))
                    .collect(),
            })
        };
        let (mut constants, origins, mut written) =
            macros::constants(preprocessed, &wanted, &record, &taken, &c.target);
        if library == Some(LIBC) {
            let values = enum_values(self.decls);
            for (name, constant, file) in macros::of_names(preprocessed) {
                let value = values.get(constant.as_str()).filter(|_| {
                    wanted(&file, &name) && !taken.contains(&name) && !som_lexer::is_reserved(&name)
                });
                if let Some(value) = value.and_then(|v| i32::try_from(*v).ok())
                    && written.insert(name.clone())
                {
                    let _ = writeln!(constants, "pub @const {name}: i32 = {value};");
                }
            }
            constants.push('\n');
        }
        self.origins.push_str(&origins);
        (constants, written)
    }

    /// Imports each struct the header itself defines that som can express: of the C library, any
    /// not its internals'.
    fn own_structs(&mut self, c: &mut Converter) {
        for decl in self.decls {
            let defined = decl["kind"] == "RecordDecl"
                && decl["tagUsed"] == "struct"
                && decl["completeDefinition"] == true;
            let Some(tag) = decl["name"].as_str().filter(|_| defined) else {
                continue;
            };
            let own = match self.library {
                Some(LIBC) => {
                    let file = decl["id"].as_str().and_then(|id| self.docs.files.get(id));
                    !tag.starts_with('_') && !file.is_some_and(|f| self.left_out.contains(f))
                }
                _ => self.in_header(decl),
            };
            if own {
                let _ = c.import_struct(tag);
            }
        }
    }

    /// The header's enums, and the typedefs its `static const`s are of (flags, like
    /// `WGPUBufferUsage`), as distinct integer types, each with its constants:
    /// `typedef enum { KEY_NULL = 0, KEY_W = 87 } KeyboardKey;` is `pub type KeyboardKey =
    /// distinct i32;` with `KeyboardKey::Null` and `KeyboardKey::W` in its impl, and
    /// `KeyboardKey::W as i32` is 87. Distinct, not an enum, as C's can hold any number:
    /// a library can give one it didn't list. Registers each with `c`, so the fields and
    /// parameters C declares of it are of it. Also gives the other `static const`s.
    fn distinct_types(
        &mut self,
        c: &mut Converter,
        known: &mut Known,
    ) -> (Vec<Distinct<'a>>, Vec<&'a Value>) {
        let taken: HashSet<String> = (c.structs.keys().chain(c.handles.keys()))
            .cloned()
            .collect();
        let typedefs = enum_typedefs(self.decls);
        let mut types: Vec<Distinct> = Vec::new();
        for decl in self.decls.iter().filter(|d| d["kind"] == "EnumDecl") {
            let Some(constants) = decl["inner"].as_array() else {
                continue;
            };
            let Some(id) = decl["id"].as_str() else {
                continue;
            };
            let typedef = typedefs.get(id).copied();
            let Some(c_name) = typedef.or(decl["name"].as_str()) else {
                continue;
            };
            let name = identifier(&pascal_case(c_name));
            if !self.in_header(decl)
                || taken.contains(&name)
                || types.iter().any(|t| t.name == name)
            {
                continue;
            }
            let constants: Vec<&Value> = (constants.iter())
                .filter(|c| c["kind"] == "EnumConstantDecl")
                .collect();
            let c_names: Vec<&str> = constants
                .iter()
                .filter_map(|c| c["name"].as_str())
                .collect();
            if c_names.len() != constants.len() || c_names.is_empty() {
                continue;
            }
            let Some(variants) = variant_names(&c_names) else {
                continue;
            };
            let mut value: i128 = -1;
            let mut consts = Vec::new();
            for ((constant, variant), c_const) in constants.iter().zip(&variants).zip(&c_names) {
                value = constant_value(constant).unwrap_or(value + 1);
                let variant = identifier(variant);
                known.insert(c_const.to_string(), (value, format!("{name}::{variant}")));
                consts.push(DistinctConst {
                    name: variant,
                    value,
                    doc: self.docs.of_member(constant),
                });
            }
            let (min, max) = (
                consts.iter().map(|k| k.value).min(),
                consts.iter().map(|k| k.value).max(),
            );
            let underlying = match (min, max) {
                (Some(min), _) if min < i128::from(i32::MIN) => "i64",
                (_, Some(max)) if max > i128::from(i32::MAX) && max <= i128::from(u32::MAX) => {
                    "u32"
                }
                (_, Some(max)) if max > i128::from(u32::MAX) => "i64",
                _ => "i32",
            };
            if let Some(typedef) = typedef {
                c.distinct.insert(typedef.to_string(), name.clone());
            }
            if let Some(tag) = decl["name"].as_str() {
                c.distinct.insert(format!("enum {tag}"), name.clone());
            }
            types.push(Distinct {
                name,
                underlying: underlying.to_string(),
                decl,
                consts,
            });
        }

        // `static const WGPUBufferUsage WGPUBufferUsage_Uniform = 0x40;`: a constant of the
        // flags `WGPUBufferUsage`, `WGPUBufferUsage::Uniform`.
        let mut others = Vec::new();
        for decl in self
            .decls
            .iter()
            .filter(|d| d["kind"] == "VarDecl" && d["storageClass"] == "static")
        {
            let (Some(c_name), Some(ty)) =
                (decl["name"].as_str(), decl["type"]["qualType"].as_str())
            else {
                continue;
            };
            let Some(ty) = (ty
                .strip_prefix("const ")
                .or_else(|| ty.strip_suffix(" const")))
            .map(str::trim) else {
                continue;
            };
            if !self.in_header(decl) || decl["inner"].get(0).is_none() {
                continue;
            }
            let existing = c.distinct.get(ty).cloned();
            let is_typedef =
                (self.decls.iter()).any(|d| d["kind"] == "TypedefDecl" && d["name"] == ty);
            let name = match existing {
                Some(name) => name,
                None if is_typedef => {
                    let Ok(underlying) = c.ty(ty) else {
                        others.push(decl);
                        continue;
                    };
                    let integer = Primitive::from_name(&underlying)
                        .and_then(Primitive::int)
                        .is_some();
                    let name = identifier(&pascal_case(ty));
                    if !integer || taken.contains(&name) {
                        others.push(decl);
                        continue;
                    }
                    let typedef = (self.decls.iter())
                        .find(|d| d["kind"] == "TypedefDecl" && d["name"] == ty)
                        .unwrap_or(decl);
                    c.distinct.insert(ty.to_string(), name.clone());
                    types.push(Distinct {
                        name: name.clone(),
                        underlying,
                        decl: typedef,
                        consts: Vec::new(),
                    });
                    name
                }
                None => {
                    others.push(decl);
                    continue;
                }
            };
            let Some(value) = eval(&decl["inner"][0], known).and_then(|v| v.int()) else {
                continue;
            };
            let short = c_name
                .strip_prefix(&format!("{ty}_"))
                .filter(|s| !s.is_empty())
                .unwrap_or(c_name);
            let short = identifier(&if short.starts_with(|c: char| c.is_ascii_digit()) {
                format!("_{short}")
            } else {
                short.to_string()
            });
            known.insert(c_name.to_string(), (value, format!("{name}::{short}")));
            let doc = self.docs.above(decl, true);
            if let Some(t) = types.iter_mut().find(|t| t.name == name) {
                t.consts.push(DistinctConst {
                    name: short,
                    value,
                    doc,
                });
            }
        }
        (types, others)
    }

    /// Whether `decl` is the library's (see [`macros::library_file`]), not the system's.
    fn in_header(&self, decl: &Value) -> bool {
        (decl["id"].as_str())
            .and_then(|id| self.docs.files.get(id))
            .is_some_and(|file| macros::library_file(file, self.header, self.own_dirs))
    }

    fn distinct_text(&mut self, types: &[Distinct<'a>]) -> String {
        let mut out = String::new();
        for t in types {
            out.push_str(&self.doc_above(&t.name, t.decl));
            let _ = writeln!(out, "pub type {} = distinct {};\n", t.name, t.underlying);
            if t.consts.is_empty() {
                continue;
            }
            let _ = writeln!(out, "impl {} {{", t.name);
            for k in &t.consts {
                out.push_str(&self.docs.write(&k.doc, "    "));
                let _ = writeln!(
                    out,
                    "    pub @const {}: {} = {} as {};",
                    k.name, t.name, k.value, t.name
                );
            }
            out.push_str("}\n\n");
        }
        out
    }

    /// The `static const`s that aren't a distinct type's: `pub @const NAME: f32 = …;`.
    fn other_statics(
        &mut self,
        c: &mut Converter,
        statics: &[&Value],
        known: &Known,
        render: &Renderer,
    ) -> String {
        let mut out = String::new();
        for decl in statics {
            let (Some(name), Some(ty)) = (decl["name"].as_str(), decl["type"]["qualType"].as_str())
            else {
                continue;
            };
            let Ok(ty) = c.ty(ty) else {
                continue;
            };
            let Some(text) = eval(&decl["inner"][0], known).and_then(|v| render.text(&v, &ty))
            else {
                continue;
            };
            out.push_str(&self.doc_above(name, decl));
            let _ = writeln!(out, "pub @const {}: {ty} = {text};\n", identifier(name));
        }
        out
    }

    /// The macros clang worked out (see [`super::clang::probe`]) that the definitions read
    /// here couldn't be: `pub @const SDL_BUTTON_LMASK: u32 = 1;`. One that makes one of the
    /// header's structs, `WGPU_BUFFER_DESCRIPTOR_INIT`, is a constant of it, named without the
    /// struct's name: `WGPUBufferDescriptor::INIT`. A field that's another's `INIT`
    /// (`WGPU_STRING_VIEW_INIT`) is written as it.
    fn probed(
        &mut self,
        c: &mut Converter,
        probes: &[(String, Value)],
        skip: &HashSet<String>,
        known: &Known,
        render: &mut Renderer,
    ) -> String {
        let mut made: Vec<(String, String, CValue)> = Vec::new();
        let mut plain = String::new();
        for (macro_name, decl) in probes {
            if skip.contains(macro_name) || som_lexer::is_reserved(macro_name) {
                continue;
            }
            let Some(ty) = decl["type"]["qualType"].as_str() else {
                continue;
            };
            let Ok(converted) = c.ty(ty) else {
                continue;
            };
            let Some(value) = decl["inner"].get(0).and_then(|init| eval(init, known)) else {
                continue;
            };
            if c.structs.contains_key(&converted) {
                made.push((converted, without_type(macro_name, ty), value));
            } else if let Some(text) = render.text(&value, &converted) {
                let _ = writeln!(plain, "pub @const {macro_name}: {converted} = {text};");
            }
        }
        // Each struct's own `INIT` first, so the others can be written with it.
        for (strukt, name, value) in &made {
            if name == "INIT"
                && let Some(text) = render.text(value, strukt)
            {
                render.inits.insert(strukt.clone(), text);
            }
        }
        let mut by_struct: BTreeMap<&str, String> = BTreeMap::new();
        for (strukt, name, value) in &made {
            // Its own `INIT` isn't written as itself.
            let own = render.inits.remove(strukt).filter(|_| name == "INIT");
            let text = render.text(value, strukt);
            if let Some(own) = own {
                render.inits.insert(strukt.clone(), own);
            }
            let Some(text) = text else {
                continue;
            };
            let consts = by_struct.entry(strukt).or_default();
            let _ = writeln!(
                consts,
                "    pub @const {}: {strukt} = {text};",
                identifier(name)
            );
        }
        let mut out = String::new();
        if !plain.is_empty() {
            out.push_str(&plain);
            out.push('\n');
        }
        for (strukt, consts) in by_struct {
            let _ = writeln!(out, "impl {strukt} {{\n{consts}}}\n");
        }
        out
    }

    fn handles(&mut self, c: &Converter) -> String {
        let mut out = String::new();
        for (name, tag) in &c.handles {
            let decl = (self.decls.iter())
                .find(|d| d["kind"] == "RecordDecl" && d["name"] == tag.as_str());
            if let Some(decl) = decl {
                out.push_str(&self.doc_above(name, decl));
            }
            let _ = writeln!(out, "pub extern struct {name};\n");
        }
        out
    }

    fn extern_block(&self, functions: &str) -> String {
        let header = self.header;
        // Naming the header marks these as coming from it, so they aren't checked against it again.
        let mut out = match self.library {
            Some(library) => format!("extern {library:?} from {header:?} {{\n"),
            None => format!("extern from {header:?} {{\n"),
        };
        out.push_str(functions);
        out.push_str("}\n");
        out
    }
}

/// `typedef enum { … } Name;`: the name each enum is known by, by the enum's id.
fn enum_typedefs(decls: &[Value]) -> HashMap<&str, &str> {
    let mut typedefs = HashMap::new();
    for decl in decls.iter().filter(|d| d["kind"] == "TypedefDecl") {
        // clang 21 and later name it as the type's `decl`, marked as owned.
        let ty = &decl["inner"][0];
        let owned = match ty["isTagOwned"] == true {
            true => &ty["decl"],
            false => &ty["ownedTagDecl"],
        };
        if owned["kind"] == "EnumDecl"
            && let (Some(id), Some(name)) = (owned["id"].as_str(), decl["name"].as_str())
        {
            typedefs.entry(id).or_insert(name);
        }
    }
    typedefs
}

/// The som variants for C's enum constants, without what their names share: `KEY_NULL`
/// and `KEY_W` are `Null` and `W`. `None` if they can't all be told apart.
fn variant_names(c_names: &[&str]) -> Option<Vec<String>> {
    let shared = shared_prefix(c_names);
    let variant = |c_name: &str| {
        let rest = c_name.strip_prefix(shared).unwrap_or(c_name);
        // `2D`, as it's written: `_2D`.
        if rest.starts_with(|c: char| c.is_ascii_digit()) {
            return format!("_{rest}");
        }
        // `KEY_LEFT_BRACKET`'s words, whatever their case: `LeftBracket`.
        let words = match rest.chars().any(|c| c.is_ascii_lowercase()) {
            true => rest.to_string(),
            false => rest.to_ascii_lowercase(),
        };
        pascal_case(&words)
    };
    // A number first, `WGPUTextureDimension_2D`, can't start a name: `_2D`.
    let mut variants: Vec<String> = c_names.iter().map(|n| variant(n)).collect();
    let unusable = |v: &String| v.is_empty();
    if variants.iter().any(unusable) {
        variants = c_names.iter().map(|n| pascal_case(n)).collect();
    }
    let distinct: HashSet<&String> = variants.iter().collect();
    (distinct.len() == variants.len() && !variants.iter().any(unusable)).then_some(variants)
}

/// What every name starts with, up to an `_`: `KEY_` of `KEY_NULL` and `KEY_W`.
fn shared_prefix<'a>(names: &[&'a str]) -> &'a str {
    let mut shared = names[0];
    for other in &names[1..] {
        let common = shared
            .char_indices()
            .zip(other.chars())
            .take_while(|((_, a), b)| a == b)
            .last()
            .map_or(0, |((i, a), _)| i + a.len_utf8());
        shared = &shared[..common];
    }
    shared.rfind('_').map_or("", |i| &shared[..=i])
}

/// Every enum's constants, each with its number.
fn enum_values(decls: &[Value]) -> HashMap<&str, i128> {
    let mut values = HashMap::new();
    for decl in decls.iter().filter(|d| d["kind"] == "EnumDecl") {
        let mut value: i128 = -1;
        for constant in decl["inner"].as_array().into_iter().flatten() {
            if constant["kind"] != "EnumConstantDecl" {
                continue;
            }
            value = constant_value(constant).unwrap_or(value + 1);
            if let Some(name) = constant["name"].as_str() {
                values.insert(name, value);
            }
        }
    }
    values
}

/// The number written for an enum constant, `= 87`, as clang worked it out.
fn constant_value(constant: &Value) -> Option<i128> {
    fn find(node: &Value) -> Option<i128> {
        if node["kind"] == "ConstantExpr"
            && let Some(value) = node["value"].as_str()
        {
            return value.parse().ok();
        }
        node["inner"].as_array()?.iter().find_map(find)
    }
    find(constant)
}

/// A struct's field names in som: snake_case too, `sampleRate` is `sample_rate`. Only the
/// layout has to match C's, so the names are free; one that would clash keeps its C name.
fn field_names(fields: &[(String, String)]) -> Vec<String> {
    let snake: Vec<String> = fields.iter().map(|(f, _)| snake_case(f)).collect();
    (fields.iter().enumerate())
        .map(|(i, (field, _))| {
            let clashes = snake.iter().filter(|s| **s == snake[i]).count() > 1
                || fields.iter().any(|(f, _)| *f == snake[i] && f != field);
            identifier(if clashes { field } else { &snake[i] })
        })
        .collect()
}
