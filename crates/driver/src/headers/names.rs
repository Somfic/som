//! Names for the parameters a header leaves unnamed: macOS' `int socket(int, int, int);`. They're
//! in the function's man page, or in another system's header.

use serde_json::Value;
use std::collections::HashMap;

use crate::man;

/// The parameters of a C function, as one place declares them.
#[derive(Debug, Clone, PartialEq)]
struct Declared {
    params: Vec<Param>,
    variadic: bool,
}

#[derive(Debug, Clone, PartialEq)]
struct Param {
    name: Option<String>,
    /// Whether it's written as a pointer or an array.
    pointer: bool,
}

impl Declared {
    /// clang's declaration of a function.
    fn of(decl: &Value) -> Declared {
        let params = (decl["inner"].as_array().into_iter().flatten())
            .filter(|param| param["kind"] == "ParmVarDecl")
            .map(|param| Param {
                name: param["name"].as_str().map(str::to_string),
                pointer: is_pointer(param["type"]["qualType"].as_str().unwrap_or_default()),
            })
            .collect();
        Declared {
            params,
            variadic: decl["variadic"] == true,
        }
    }

    /// The names, if it names every parameter and can be the same function as `other`: a wrong
    /// name is worse than none.
    fn names_for(&self, other: &Declared) -> Option<Vec<String>> {
        let same = self.variadic == other.variadic
            && self.params.len() == other.params.len()
            && (self.params.iter().zip(&other.params)).all(|(a, b)| a.pointer == b.pointer);
        if !same {
            return None;
        }
        self.params.iter().map(|p| p.name.clone()).collect()
    }
}

/// Where else the C library's functions are declared, by their names.
#[derive(Debug, Clone, Default)]
pub(super) struct ParamNames {
    declared: HashMap<String, Vec<Declared>>,
}

impl ParamNames {
    /// From the headers of each system, given as clang's declarations, and the man pages of the
    /// functions that have an unnamed parameter in one of them. The man pages are used first.
    pub fn of(systems: &[&[Value]]) -> ParamNames {
        let mut headers: HashMap<String, Vec<Declared>> = HashMap::new();
        for decl in systems.iter().copied().flatten() {
            if decl["kind"] == "FunctionDecl"
                && decl["isImplicit"] != true
                && let Some(name) = decl["name"].as_str()
            {
                (headers.entry(plain(name).to_string()).or_default()).push(Declared::of(decl));
            }
        }
        headers.retain(|_, all| (all.iter().flat_map(|d| &d.params)).any(|p| p.name.is_none()));
        // Each page takes starting other programs: a few at once, leaving half the machine free.
        let workers = std::thread::available_parallelism().map_or(1, |n| n.get().div_ceil(2));
        let mut wanted: Vec<_> = headers.iter_mut().collect();
        let share = wanted.len().div_ceil(workers).max(1);
        std::thread::scope(|scope| {
            for part in wanted.chunks_mut(share) {
                scope.spawn(move || {
                    for (name, declared) in part {
                        if let Some(page) = man::page(name) {
                            declared.splice(0..0, in_page(&page.markdown, name));
                        }
                    }
                });
            }
        });
        ParamNames { declared: headers }
    }

    /// Names for every parameter of `decl`, if they're declared somewhere.
    pub fn get(&self, decl: &Value) -> Option<Vec<String>> {
        let all = self.declared.get(plain(decl["name"].as_str()?))?;
        let wanted = Declared::of(decl);
        all.iter().find_map(|declared| declared.names_for(&wanted))
    }
}

/// `access` of `_access`, as Windows spells its POSIX functions.
fn plain(name: &str) -> &str {
    name.trim_start_matches('_')
}

fn is_pointer(text: &str) -> bool {
    text.contains(['*', '[', '^'])
}

/// How function `name` is declared in the synopsis of a page in Markdown, once or more:
/// `**socket**(*int domain*, *int type*, *int protocol*);`.
fn in_page(markdown: &str, name: &str) -> Vec<Declared> {
    let Some((_, synopsis)) = markdown.split_once("\n# SYNOPSIS\n") else {
        return Vec::new();
    };
    let synopsis = synopsis.split("\n# ").next().unwrap_or_default();
    let call = format!("**{}**(", name.replace('_', "\\_"));
    (synopsis.match_indices(&call))
        .filter_map(|(at, _)| declared(&without_markup(&synopsis[at + call.len()..])))
        .collect()
}

/// C as it's written in Markdown, without the emphasis: `\*` is a `*`, and `*` is markup.
fn without_markup(markdown: &str) -> String {
    let mut out = String::new();
    let mut chars = markdown.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.extend(chars.next()),
            '*' => {}
            c => out.push(c),
        }
    }
    out.replace("&zwnj;", "")
}

/// The parameters in `text`, which starts after their `(`.
fn declared(text: &str) -> Option<Declared> {
    let mut params = vec![String::new()];
    let mut depth = 0;
    let mut closed = false;
    for c in text.chars() {
        match c {
            ')' if depth == 0 => {
                closed = true;
                break;
            }
            ',' if depth == 0 => {
                params.push(String::new());
                continue;
            }
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        params.last_mut()?.push(c);
    }
    if !closed {
        return None;
    }
    let mut params: Vec<&str> = params.iter().map(|p| p.trim()).collect();
    let variadic = params.last() == Some(&"...");
    if variadic {
        params.pop();
    }
    if params == ["void"] || params == [""] {
        params.clear();
    }
    let params = (params.into_iter())
        .map(|param| Param {
            name: param_name(param).map(str::to_string),
            pointer: is_pointer(param),
        })
        .collect();
    Some(Declared { params, variadic })
}

/// `path` of `const char *path`, `compar` of `int (*compar)(const void *, const void *)`. `None`
/// for a type alone, `unsigned int`.
fn param_name(param: &str) -> Option<&str> {
    /// Words a type can end with.
    const TYPE_WORDS: &[&str] = &[
        "const", "volatile", "restrict", "signed", "unsigned", "char", "short", "int", "long",
        "float", "double", "void",
    ];
    let is_word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let function = (param.find("(*").or_else(|| param.find("(^"))).map(|at| &param[at + 2..]);
    if let Some(rest) = function {
        let rest = rest.trim_start();
        let name = &rest[..rest.find(|c| !is_word(c)).unwrap_or(rest.len())];
        return (!name.is_empty()).then_some(name);
    }
    let param = param.split('[').next()?.trim_end();
    let start = param.rfind(|c| !is_word(c))? + 1;
    let (ty, name) = (param[..start].trim(), &param[start..]);
    let names = !name.is_empty()
        && !name.starts_with(|c: char| c.is_ascii_digit())
        && !TYPE_WORDS.contains(&name)
        && !matches!(ty, "" | "const" | "struct" | "union" | "enum");
    names.then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const PAGE: &str = "SOCKET(2)\n\n# NAME\n\n**socket** - x\n\n# SYNOPSIS\n\n*int*  \n\
        **socket**(*int domain*,\n*int type*,\n*int protocol*);\n\n*int*  \n\
        **sort\\_b**(*void \\*base*, *size\\_t nel*, *int (\\*compar)(const void \\*, const void \\*)*);\n\n\
        *int*  \n**open**(*const char \\*path*, *int oflag*, *...*);\n\n\
        *int*  \n**pipe**(*int fildes\\[2]*);\n\n# DESCRIPTION\n\n**socket**(*int wrong*)\n";

    fn function(name: &str, types: &[&str], variadic: bool) -> Value {
        let params: Vec<Value> = (types.iter())
            .map(|ty| json!({ "kind": "ParmVarDecl", "type": { "qualType": ty } }))
            .collect();
        json!({ "kind": "FunctionDecl", "name": name, "variadic": variadic, "inner": params })
    }

    fn names(decl: &Value) -> Option<Vec<String>> {
        let name = decl["name"].as_str().unwrap();
        let declared = HashMap::from([(name.to_string(), in_page(PAGE, name))]);
        ParamNames { declared }.get(decl)
    }

    #[test]
    fn a_page_names_the_parameters() {
        let found = |name, types: &[&str], variadic| {
            names(&function(name, types, variadic)).map(|names| names.join(" "))
        };
        assert_eq!(
            found("socket", &["int", "int", "int"], false).as_deref(),
            Some("domain type protocol")
        );
        let compare = "int (*)(const void *, const void *)";
        assert_eq!(
            found("sort_b", &["void *", "size_t", compare], false).as_deref(),
            Some("base nel compar")
        );
        assert_eq!(
            found("open", &["const char *", "int"], true).as_deref(),
            Some("path oflag")
        );
        assert_eq!(found("pipe", &["int *"], false).as_deref(), Some("fildes"));
    }

    #[test]
    fn a_function_declared_otherwise_has_no_names() {
        assert_eq!(names(&function("socket", &["int", "int"], false)), None);
        assert_eq!(
            names(&function("socket", &["int", "int *", "int"], false)),
            None
        );
        assert_eq!(
            names(&function("open", &["const char *", "int"], false)),
            None
        );
    }

    #[test]
    fn a_type_alone_is_not_a_name() {
        for ty in [
            "int",
            "size_t",
            "unsigned int",
            "struct tm",
            "const size_t",
            "char *",
            "char *restrict",
        ] {
            assert_eq!(param_name(ty), None, "{ty}");
        }
        assert_eq!(
            param_name("const struct tm *restrict timeptr"),
            Some("timeptr")
        );
    }
}
