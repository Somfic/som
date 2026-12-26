//! What changed between two dumps written by `som api`, worked out from what each lists, not
//! from its lines: an item is known by its module, the `impl` or `trait` it's under and its
//! name, so `pub fn new` of `impl Version` is its own, whatever else is written like it.
//! The version it asks for, and the changelog, come from the same changes.

use std::collections::{HashMap, HashSet};

/// The version of an API that was saved without one.
pub const DEFAULT_VERSION: &str = "0.0.0";

/// The version of the first release, when nothing has been saved to compare with.
pub const INITIAL_VERSION: &str = "0.1.0";

/// The version a dump says on its first line, `version 1.2.3`, if it does.
pub fn dump_version(text: &str) -> Option<String> {
    let version = text.lines().next()?.strip_prefix("version ")?;
    Some(version.trim().to_string())
}

/// What a dump says of its source files, a `source name fingerprint` line each: the files
/// and their fingerprints, or `None` if it says nothing of them, as one written without.
pub fn dump_sources(text: &str) -> Option<Vec<(String, String)>> {
    let sources: Vec<(String, String)> = (text.lines())
        .filter_map(|line| line.strip_prefix("source "))
        .filter_map(|rest| rest.rsplit_once(' '))
        .map(|(name, hash)| (name.to_string(), hash.to_string()))
        .collect();
    (!sources.is_empty()).then_some(sources)
}

/// `sources` as the lines a dump says them in.
pub fn sources_lines(sources: &[(String, String)]) -> String {
    (sources.iter())
        .map(|(name, hash)| format!("source {name} {hash}\n"))
        .collect()
}

/// The files whose code changed from `before` to `now`, as markdown: each in `` ` ``, and
/// which are new or gone said after it.
pub fn file_changes(before: &[(String, String)], now: &[(String, String)]) -> Vec<String> {
    let mut names: Vec<&String> = before.iter().chain(now).map(|(name, _)| name).collect();
    names.sort();
    names.dedup();
    let hash = |sources: &'_ [(String, String)], name: &String| {
        sources
            .iter()
            .find(|(known, _)| known == name)
            .map(|(_, h)| h.clone())
    };
    (names.into_iter())
        .filter_map(|name| match (hash(before, name), hash(now, name)) {
            (Some(old), Some(new)) if old != new => Some(format!("`{name}`")),
            (None, Some(_)) => Some(format!("`{name}` (new)")),
            (Some(_), None) => Some(format!("`{name}` (gone)")),
            _ => None,
        })
        .collect()
}

/// Whether there's nothing to release: the API is as it was, and so is the code of every
/// file, where the dump said what it was. Without that, the code isn't known to be the same.
pub fn nothing_to_release(changes: &[Change], files: Option<&[String]>) -> bool {
    changes.is_empty() && files.is_some_and(<[String]>::is_empty)
}

/// One item of a dump.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub module: String,
    /// The `impl` or `trait` it's listed under, without its generics: `impl Version`.
    pub owner: Option<String>,
    /// Its owner's whole line, generics and all: `impl Version`, `pub trait Show<T>: Base`.
    pub header: Option<String>,
    /// Its owner is added or removed with it: no other item of the owner was there before, or is
    /// left. Set by `api_changes`, for what's added or removed.
    pub whole_owner: bool,
    /// As `som api` wrote it, without its indent.
    pub line: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    Added(Entry),
    Removed(Entry),
    Changed { old: Entry, new: Entry },
}

impl Entry {
    /// Which item it is among those of its module and owner: `pub fn push`.
    fn name(&self) -> &str {
        item_name(&self.line)
    }

    /// A trait's methods are what whatever implements it has to write.
    fn in_trait(&self) -> bool {
        (self.owner.as_deref()).is_some_and(|owner| owner.starts_with("trait "))
    }
}

/// Whether `change` adds to a trait that was there already, which whatever implements it
/// has to follow. What's added to a trait that's new is part of it.
fn adds_to_existing_trait(change: &Change, changes: &[Change]) -> bool {
    let Change::Added(entry) = change else {
        return false;
    };
    entry.in_trait()
        && !entry.line.ends_with(" = …")
        && !changes.iter().any(|other| {
            matches!(other, Change::Added(t) if t.owner.is_none()
                && t.module == entry.module
                && Some(item_name(&t.line)) == entry.owner.as_deref())
        })
}

/// What a line lists, before its generics, parameters or fields: `pub fn push` for
/// `pub fn push<T>(…)`, `pub struct Point` for `pub struct Point { … }`. A trait's
/// implementation is the whole of its line: `impl Add<Meters> for Meters` isn't
/// `impl Add<Seconds> for Meters`.
fn item_name(line: &str) -> &str {
    let line = line.trim_start();
    if line.starts_with("impl") || line.starts_with("use ") || line.starts_with("any ") {
        return line.trim_end();
    }
    let end = line
        .find(['(', '<', '{', ':', '@', '='])
        .unwrap_or(line.len());
    line[..end].trim_end()
}

/// The items a dump lists. A line that opens a block, `impl Version {`, is the owner of the
/// indented lines up to its `}`; a trait is an item too, and so is listed itself.
fn entries(text: &str) -> Vec<Entry> {
    let mut module = String::new();
    let mut owner: Option<String> = None;
    let mut header: Option<String> = None;
    let mut found = Vec::new();
    for line in text.lines() {
        if line.starts_with("version ") || line.starts_with("source ") {
            continue;
        }
        if let Some(name) = line.strip_prefix("mod ") {
            module = name.to_string();
            (owner, header) = (None, None);
        } else if line == "}" {
            (owner, header) = (None, None);
        } else if line.starts_with(' ') {
            found.push(Entry {
                module: module.clone(),
                owner: owner.clone(),
                header: header.clone(),
                whole_owner: false,
                line: line.trim().to_string(),
            });
        } else if let Some(opens) = line.strip_suffix(" {") {
            owner = Some(item_name(opens).to_string());
            header = Some(opens.to_string());
            if opens.starts_with("trait ") {
                found.push(Entry {
                    module: module.clone(),
                    owner: None,
                    header: None,
                    whole_owner: false,
                    line: opens.to_string(),
                });
            }
        } else {
            (owner, header) = (None, None);
            found.push(Entry {
                module: module.clone(),
                owner: None,
                header: None,
                whole_owner: false,
                line: line.to_string(),
            });
        }
    }
    found
}

type Key = (String, Option<String>, String);

fn key(entry: &Entry) -> Key {
    (
        entry.module.clone(),
        entry.owner.clone(),
        entry.name().to_string(),
    )
}

/// What changed from `before` to `after`, two dumps written by `api`, in the order the
/// items are listed. Items of one name, overloads, are matched line for line, and what's
/// left over of each is the change: the first of the old with the first of the new.
pub fn api_changes(before: &str, after: &str) -> Vec<Change> {
    let (old_entries, new_entries) = (entries(before), entries(after));
    let owners = |entries: &[Entry]| -> HashSet<(String, String)> {
        (entries.iter())
            .filter_map(|e| Some((e.module.clone(), e.owner.clone()?)))
            .collect()
    };
    let (was, is) = (owners(&old_entries), owners(&new_entries));
    let mut order: Vec<Key> = Vec::new();
    let mut groups: HashMap<Key, (Vec<Entry>, Vec<Entry>)> = HashMap::new();
    for (entry, is_new) in (old_entries.into_iter().map(|e| (e, false)))
        .chain(new_entries.into_iter().map(|e| (e, true)))
    {
        let key = key(&entry);
        let group = groups.entry(key.clone()).or_insert_with(|| {
            order.push(key);
            Default::default()
        });
        match is_new {
            true => group.1.push(entry),
            false => group.0.push(entry),
        }
    }
    let mut changes = Vec::new();
    for key in order {
        let (mut old, mut new) = groups.remove(&key).expect("every key has a group");
        old.retain(|o| match new.iter().position(|n| n.line == o.line) {
            Some(at) => {
                new.remove(at);
                false
            }
            None => true,
        });
        let paired = old.len().min(new.len());
        let (gone, kept) = (old.split_off(paired), new.split_off(paired));
        changes.extend(
            old.into_iter()
                .zip(new)
                .map(|(old, new)| Change::Changed { old, new }),
        );
        changes.extend(gone.into_iter().map(Change::Removed));
        changes.extend(kept.into_iter().map(Change::Added));
    }
    // An owner that wasn't there, or is gone, is all added or all removed, itself included.
    for change in &mut changes {
        let (entry, others) = match change {
            Change::Added(e) => (e, &was),
            Change::Removed(e) => (e, &is),
            Change::Changed { .. } => continue,
        };
        let owner = (
            entry.module.clone(),
            entry.owner.clone().unwrap_or_default(),
        );
        entry.whole_owner = entry.owner.is_some() && !others.contains(&owner);
    }
    changes
}

/// `1.2.3`, `1.2.3-rc.1`, `1.2.3+build.5` or both: the numbers, the prerelease (what follows
/// `-`) and the build metadata (what follows `+`).
struct Version<'a> {
    numbers: [u64; 3],
    pre: Option<&'a str>,
    build: Option<&'a str>,
}

/// Whether `text` is dot-separated identifiers of letters, digits and `-`, none empty.
fn identifiers(text: &str) -> bool {
    text.split('.')
        .all(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
}

impl<'a> Version<'a> {
    fn parse(version: &'a str) -> Option<Version<'a>> {
        let (rest, build) = match version.split_once('+') {
            Some((rest, build)) => (rest, Some(build)),
            None => (version, None),
        };
        let (core, pre) = match rest.split_once('-') {
            Some((core, pre)) => (core, Some(pre)),
            None => (rest, None),
        };
        if !pre.into_iter().chain(build).all(identifiers) {
            return None;
        }
        let numbers: Vec<u64> = (core.split('.'))
            .map(|n| n.parse().ok())
            .collect::<Option<_>>()?;
        let numbers = numbers[..].try_into().ok()?;
        Some(Version {
            numbers,
            pre,
            build,
        })
    }
}

/// `version` without its build metadata, which says nothing of which release it is. `None`
/// if it isn't a version.
pub fn release(version: &str) -> Option<String> {
    let parsed = Version::parse(version)?;
    Some(version[..version.len() - parsed.build.map_or(0, |b| b.len() + 1)].to_string())
}

/// `version` with `build` as its build metadata. `None` if either isn't one.
pub fn with_build(version: &str, build: &str) -> Option<String> {
    let release = release(version)?;
    identifiers(build).then(|| format!("{release}+{build}"))
}

/// `version` after `changes`, as Elm does it: anything removed or changed is a major bump,
/// only additions a minor one, and no change a patch. Adding to a trait is a major one
/// too, since what implements it may have to write it. Before 1.0.0 the leftmost number
/// that isn't 0 is the breaking one, so a major bump is a minor one, and the rest are
/// patches. A prerelease promises nothing of what it's compatible with, so what follows it
/// is the next of them, `rc.1` then `rc.2`, whatever changed. Build metadata is dropped.
/// `None` if `version` isn't `major.minor.patch`, with either after it.
pub fn next_version(version: &str, changes: &[Change]) -> Option<String> {
    let Version {
        numbers: [major, minor, patch],
        pre,
        ..
    } = Version::parse(version)?;
    if let Some(pre) = pre {
        let (label, last) = pre.rsplit_once('.').unwrap_or(("", pre));
        let next = match last.parse::<u64>() {
            Ok(n) if label.is_empty() => (n + 1).to_string(),
            Ok(n) => format!("{label}.{}", n + 1),
            Err(_) => format!("{pre}.1"),
        };
        return Some(format!("{major}.{minor}.{patch}-{next}"));
    }
    let breaking = changes.iter().any(|change| match change {
        Change::Removed(_) => true,
        Change::Changed { old, new } => {
            let (old, new) = (by_position(&old.line), by_position(&new.line));
            old != new
                && !only_adds_defaults(&old, &new)
                && !only_adds_param_defaults(&old, &new)
                && !only_relaxes_contracts(&old, &new)
        }
        Change::Added(_) => adds_to_existing_trait(change, changes),
    });
    // A parameter renamed is no change to what calls it: arguments are given by position.
    let added = changes.iter().any(|change| match change {
        Change::Changed { old, new } => by_position(&old.line) != by_position(&new.line),
        _ => true,
    });
    Some(match (major, breaking, added) {
        (0, true, _) => format!("0.{}.0", minor + 1),
        (0, false, _) => format!("0.{minor}.{}", patch + 1),
        (_, true, _) => format!("{}.0.0", major + 1),
        (_, false, true) => format!("{major}.{}.0", minor + 1),
        (_, false, false) => format!("{major}.{minor}.{}", patch + 1),
    })
}

/// Function line `line` with each parameter said by its position, `#0`, `#1`, where it's
/// named and wherever its clauses name it: `fn f(#0: T) @require #0 > 0` for
/// `fn f(value: T) @require value > 0`. Arguments are given by position, so what a parameter
/// is called says nothing of how the function is called. `self` keeps its name, as does a
/// field or path segment of the same name, `.value` or `a::value`. Any other line as it is.
fn by_position(line: &str) -> String {
    if !is_function(line) {
        return line.to_string();
    }
    let Some(open) = params_open(line) else {
        return line.to_string();
    };
    let Some(close) = closing(line, open) else {
        return line.to_string();
    };
    let params = split_fields(&line[open + 1..close]);
    let names: Vec<&str> = (params.iter())
        .filter_map(|param| {
            let name = param.split_once(':')?.0.trim();
            let ident = !name.is_empty()
                && name != "self"
                && name.chars().all(|c| c.is_alphanumeric() || c == '_');
            ident.then_some(name)
        })
        .collect();
    let mut out = String::with_capacity(line.len());
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String, at: usize| {
        let after_dot = out.ends_with('.') || out.ends_with("::");
        match names.iter().position(|n| n == word) {
            Some(i) if at > open && !after_dot => out.push_str(&format!("#{i}")),
            _ => out.push_str(word),
        }
        word.clear();
    };
    for (i, c) in line.char_indices() {
        if c.is_alphanumeric() || c == '_' {
            word.push(c);
        } else {
            flush(&mut word, &mut out, i);
            out.push(c);
        }
    }
    flush(&mut word, &mut out, line.len());
    out
}

/// `fn …` or `prop …`, or a trait's `pub fn …`, which values can call.
fn is_function(line: &str) -> bool {
    let line = line.strip_prefix("pub ").unwrap_or(line);
    line.starts_with("fn ") || line.starts_with("prop ")
}

/// Where the `(` of a function line's parameters is: after its name and any generics, whose
/// bounds may have parentheses of their own, `<F is fn(&T) -> bool>`.
fn params_open(line: &str) -> Option<usize> {
    let mut depth = 0usize;
    for (i, c) in line.char_indices() {
        match c {
            '<' => depth += 1,
            '>' if line[..i].ends_with('-') => {}
            '>' => depth = depth.checked_sub(1)?,
            '(' if depth == 0 => return Some(i),
            ':' | '@' if depth == 0 => return None,
            _ => {}
        }
    }
    None
}

/// Whether struct line `new` is `old` with defaults given to fields that had none, so what
/// made one still does: `pub x: i32` to `pub x: i32 = 0`, or `..` to `.. = …`, the fields it
/// can't see all given one. A default changed or taken away isn't: made without the field,
/// one is now something else, or can't be made.
fn only_adds_defaults(old: &str, new: &str) -> bool {
    let (Some((old_head, old_fields, old_tail)), Some((new_head, new_fields, new_tail))) =
        (struct_fields(old), struct_fields(new))
    else {
        return false;
    };
    old_head == new_head
        && old_tail == new_tail
        && old_fields.len() == new_fields.len()
        && (old_fields.iter().zip(&new_fields)).all(|(o, n)| {
            o == n
                || (o == ".." && n == ".. = …")
                || adds_default(o, n)
        })
}

/// Whether function line `new` is `old` with defaults given to parameters that had none: every
/// call of it still means the same. A parameter added isn't, default or not: the function's
/// address has another type, and an implementation of a trait's method takes too few.
fn only_adds_param_defaults(old: &str, new: &str) -> bool {
    let (Some((old_head, old_params, old_tail)), Some((new_head, new_params, new_tail))) =
        (params(old), params(new))
    else {
        return false;
    };
    old_head == new_head
        && old_tail == new_tail
        && old_params.len() == new_params.len()
        && (old_params.iter().zip(&new_params)).all(|(o, n)| o == n || adds_default(o, n))
}

/// `x: i32 = 0` from `x: i32`, of a field or a parameter.
fn adds_default(old: &str, new: &str) -> bool {
    !has_default(old) && (new.strip_prefix(old)).is_some_and(|rest| rest.starts_with(" = "))
}

/// `fn open(title: string, width: i32 = 800) -> Window`: what's before its parameters, each of
/// them, and what's after. `None` for a line that isn't a function's.
fn params(line: &str) -> Option<(&str, Vec<String>, &str)> {
    if !is_function(line) {
        return None;
    }
    let open = params_open(line)?;
    let close = closing(line, open)?;
    Some((&line[..open], split_fields(&line[open + 1..close]), &line[close + 1..]))
}

/// Where the bracket opened at `open` closes, text in quotes aside.
fn closing(line: &str, open: usize) -> Option<usize> {
    let (mut depth, mut in_text, mut previous) = (0i32, false, ' ');
    for (i, c) in line[open..].char_indices() {
        match c {
            '"' if !(in_text && previous == '\\') => in_text = !in_text,
            '(' | '[' | '{' if !in_text => depth += 1,
            ')' | ']' | '}' if !in_text => {
                depth -= 1;
                if depth == 0 {
                    return Some(open + i);
                }
            }
            _ => {}
        }
        previous = c;
    }
    None
}

/// Whether function line `new` is `old` asking less of its callers or promising them more:
/// a `@require` taken away, or a `@contract` added, and nothing else changed. What called it
/// still can, and still gets what it was promised.
fn only_relaxes_contracts(old: &str, new: &str) -> bool {
    let (Some((old_sig, old_parts)), Some((new_sig, new_parts))) = (clauses(old), clauses(new))
    else {
        return false;
    };
    let of = |parts: &[(String, String)], kind: &str| -> Vec<String> {
        (parts.iter())
            .filter(|(k, _)| k == kind)
            .map(|(_, text)| text.clone())
            .collect()
    };
    let others = |parts: &[(String, String)]| -> Vec<(String, String)> {
        (parts.iter())
            .filter(|(k, _)| k != "@require" && k != "@contract")
            .cloned()
            .collect()
    };
    old_sig == new_sig
        && others(&old_parts) == others(&new_parts)
        && of(&new_parts, "@require")
            .iter()
            .all(|r| of(&old_parts, "@require").contains(r))
        && of(&old_parts, "@contract")
            .iter()
            .all(|c| of(&new_parts, "@contract").contains(c))
}

/// `fn halve(n: i32) -> i32 @require n > 0 @contract result < n`: its signature, then each
/// clause after it, `@require` with `n > 0`. `None` for a line that isn't a function's.
fn clauses(line: &str) -> Option<(&str, Vec<(String, String)>)> {
    if !is_function(line) {
        return None;
    }
    let mut starts: Vec<usize> = (line.match_indices(" @").map(|(i, _)| i)).collect();
    let sig = &line[..starts.first().copied().unwrap_or(line.len())];
    starts.push(line.len());
    let parts = (starts.windows(2))
        .map(|w| {
            let part = line[w[0] + 1..w[1]].trim();
            let (kind, text) = part.split_once(' ').unwrap_or((part, ""));
            (kind.to_string(), text.to_string())
        })
        .collect();
    Some((sig, parts))
}

/// `pub struct P { pub x: i32, .. } @contract …`: what's before its `{`, its fields, and what's
/// after its `}`. `None` for a line that isn't a struct's with fields.
fn struct_fields(line: &str) -> Option<(&str, Vec<String>, &str)> {
    if !line.starts_with("struct ") {
        return None;
    }
    let open = line.find('{')?;
    let close = closing(line, open)?;
    Some((
        &line[..open],
        split_fields(&line[open + 1..close]),
        &line[close + 1..],
    ))
}

/// `pub x: List<A, B> = f(1, 2), ..`: each field, split at the commas between them. In a
/// field's type `<` and `>` nest, as in `List<A, B>`; in its default they compare.
fn split_fields(body: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut field = String::new();
    let (mut depth, mut in_value, mut in_text, mut previous) = (0i32, false, false, ' ');
    for c in body.chars() {
        if in_text {
            in_text = !(c == '"' && previous != '\\');
        } else {
            match c {
                '"' => in_text = true,
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' => depth -= 1,
                '<' if !in_value => depth += 1,
                // Not `->`, of a function's type.
                '>' if !in_value && previous != '-' => depth -= 1,
                '=' if depth == 0 => in_value = true,
                ',' if depth == 0 => {
                    fields.push(field.trim().to_string());
                    (field, in_value, previous) = (String::new(), false, c);
                    continue;
                }
                _ => {}
            }
        }
        field.push(c);
        previous = c;
    }
    if !field.trim().is_empty() {
        fields.push(field.trim().to_string());
    }
    fields
}

/// Whether a field, as `split_fields` gives it, has a default: ` = ` outside its type's `<>`.
fn has_default(field: &str) -> bool {
    split_fields(field)
        .first()
        .is_some_and(|f| f.contains(" = "))
}

/// Whether `text` can be a prerelease's label or build metadata: letters, digits, `-` and
/// `.`, with none of its dot-separated parts empty.
pub fn is_label(text: &str) -> bool {
    identifiers(text)
}

/// `version` after `changes` as a prerelease, `label.1`: of the next version, if `version` is
/// one that's released. If it's a prerelease already, it's of the same version: the next
/// of `label`, or the first of it if that's not the label it's of. `None` if either isn't
/// what it should be.
pub fn next_prerelease(version: &str, changes: &[Change], label: &str) -> Option<String> {
    if !identifiers(label) {
        return None;
    }
    let Version {
        numbers: [major, minor, patch],
        pre,
        ..
    } = Version::parse(version)?;
    let Some(pre) = pre else {
        return Some(format!("{}-{label}.1", next_version(version, changes)?));
    };
    let (of, count) = match pre.rsplit_once('.') {
        Some((of, last)) => match last.parse::<u64>() {
            Ok(n) => (of, n),
            Err(_) => (pre, 0),
        },
        None => (pre, 0),
    };
    let count = if of == label { count + 1 } else { 1 };
    Some(format!("{major}.{minor}.{patch}-{label}.{count}"))
}

/// The changes under one module and owner.
struct Group {
    module: String,
    /// What it's under, as written: `impl Version`. Without one, it's the module's own.
    header: Option<String>,
    /// Each as `- old` or `+ new`, indented as `som api` indents what's in an owner.
    lines: Vec<String>,
    /// Something was added to a trait.
    to_trait: bool,
    /// `+` or `-` if the owner is itself added or removed, with all of what's in it.
    owner_sign: Option<char>,
}

impl Group {
    /// How it reads as a diff: under an owner, the owner's line and its closing `}` around
    /// the changes. Unchanged, unless the owner is added or removed with them.
    fn block(&self) -> Vec<String> {
        match &self.header {
            None => self.lines.clone(),
            Some(header) => {
                let sign = self.owner_sign.unwrap_or(' ');
                let mut block = vec![format!("{sign}{header} {{")];
                block.extend(self.lines.iter().cloned());
                block.push(format!("{sign}}}"));
                block
            }
        }
    }
}

/// `changes` together by module, then by what they're under, in the order each is met.
fn grouped(changes: &[Change]) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for change in changes {
        let (entry, lines): (&Entry, Vec<(char, &str)>) = match change {
            Change::Added(e) => (e, vec![('+', &e.line)]),
            Change::Removed(e) => (e, vec![('-', &e.line)]),
            Change::Changed { old, new } => (new, vec![('-', &old.line), ('+', &new.line)]),
        };
        let at = match groups
            .iter()
            .position(|g| g.module == entry.module && g.header == entry.header)
        {
            Some(at) => at,
            None => {
                groups.push(Group {
                    module: entry.module.clone(),
                    header: entry.header.clone(),
                    lines: Vec::new(),
                    to_trait: false,
                    owner_sign: match (entry.whole_owner, change) {
                        (true, Change::Added(_)) => Some('+'),
                        (true, Change::Removed(_)) => Some('-'),
                        _ => None,
                    },
                });
                groups.len() - 1
            }
        };
        let indent = if entry.owner.is_some() { "    " } else { " " };
        let lines = lines
            .into_iter()
            .map(|(sign, line)| format!("{sign}{indent}{line}"));
        groups[at].lines.extend(lines);
        groups[at].to_trait |= adds_to_existing_trait(change, changes);
    }
    let modules: Vec<String> = groups.iter().fold(Vec::new(), |mut seen, g| {
        if !seen.contains(&g.module) {
            seen.push(g.module.clone());
        }
        seen
    });
    // A trait that's added or removed whole is written as its block: not as a line as well.
    let blocks: Vec<(String, String)> = (groups.iter())
        .filter_map(|g| {
            Some((
                g.module.clone(),
                format!("{} {}", g.owner_sign?, g.header.as_ref()?),
            ))
        })
        .collect();
    for group in groups.iter_mut().filter(|g| g.header.is_none()) {
        let module = &group.module;
        group
            .lines
            .retain(|line| !blocks.contains(&(module.clone(), line.clone())));
    }
    groups.retain(|g| !g.lines.is_empty());
    groups.sort_by_key(|g| modules.iter().position(|m| *m == g.module));
    groups
}

/// What a module is called: the program's own has no name.
fn module_name(module: &str) -> &str {
    match module.is_empty() {
        true => "program",
        false => module,
    }
}

/// `changes` for a terminal: each module's name, then what changed in it as a diff.
pub fn plain_diff(changes: &[Change]) -> String {
    let mut out = String::new();
    let mut module: Option<String> = None;
    for group in grouped(changes) {
        if module.as_ref() != Some(&group.module) {
            out.push_str(&format!("{}\n", module_name(&group.module)));
            module = Some(group.module.clone());
        }
        for line in group.block() {
            out.push_str(&format!("{line}\n"));
        }
    }
    out
}

/// `changes` as markdown for a changelog: a heading for each module, and one `diff` block of
/// what changed in it, written as the code is. If the API is as it was, the `files` whose
/// code changed are what there is to say.
pub fn changelog(changes: &[Change], files: &[String]) -> String {
    if changes.is_empty() {
        let items: String = files.iter().map(|file| format!("- {file}\n")).collect();
        return match items.is_empty() {
            true => String::new(),
            false => format!("### Changed files\n\n{items}"),
        };
    }
    let mut out = String::new();
    let groups = grouped(changes);
    let mut modules: Vec<&str> = Vec::new();
    for group in &groups {
        if !modules.contains(&group.module.as_str()) {
            modules.push(&group.module);
        }
    }
    for module in modules {
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&format!("### `{}`\n\n```diff\n", module_name(module)));
        let here = groups.iter().filter(|g| g.module == module);
        for group in here.clone() {
            for line in group.block() {
                out.push_str(&format!("{line}\n"));
            }
        }
        out.push_str("```\n");
        if here.clone().any(|g| g.to_trait) {
            out.push_str(
                "\nAdded to a trait: what implements it has to write it, unless it has a body.\n",
            );
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const BEFORE: &str = "\
mod som::data
struct Version { major: u32 }
impl Version {
    fn bump(self: &mut Version)
    fn set(self: &mut Version, x: i32)
}
trait Show {
    fn show(self: &Self)
}
fn old()
";

    const AFTER: &str = "\
mod som::data
struct Version { major: u32 }
impl Version {
    fn new() -> Version
    fn set(self: &mut Version, x: i32, y: i32)
}
trait Show {
    fn show(self: &Self)
    fn hide(self: &Self)
}
";

    #[test]
    fn items_are_matched_by_their_module_owner_and_name() {
        let changes = api_changes(BEFORE, AFTER);
        let lines: Vec<String> = changes
            .iter()
            .map(|c| match c {
                Change::Added(e) => format!("+ {:?} {}", e.owner, e.line),
                Change::Removed(e) => format!("- {:?} {}", e.owner, e.line),
                Change::Changed { new, .. } => format!("~ {:?} {}", new.owner, new.line),
            })
            .collect();
        assert_eq!(
            lines,
            [
                "- Some(\"impl Version\") fn bump(self: &mut Version)",
                "~ Some(\"impl Version\") fn set(self: &mut Version, x: i32, y: i32)",
                "- None fn old()",
                "+ Some(\"impl Version\") fn new() -> Version",
                "+ Some(\"trait Show\") fn hide(self: &Self)",
            ]
        );
        assert!(api_changes(BEFORE, BEFORE).is_empty());
    }

    #[test]
    fn an_owner_keeps_its_generics_and_supertraits_in_the_diff() {
        let before = "trait Show<T>: Base {\n    fn show(self: &Self)\n}\n";
        let after =
            "trait Show<T>: Base {\n    fn show(self: &Self)\n    fn hide(self: &Self)\n}\n";
        assert_eq!(
            plain_diff(&api_changes(before, after)),
            "program\n trait Show<T>: Base {\n+    fn hide(self: &Self)\n }\n"
        );
    }

    #[test]
    fn a_trait_gone_from_a_type_is_breaking_and_one_added_is_not() {
        let one = "struct P { x: i32 }\nimpl Eq for P\n";
        let two = "struct P { x: i32 }\nimpl Eq for P\nimpl Copy for P\n";
        assert_eq!(
            next_version("1.2.3", &api_changes(one, two)).as_deref(),
            Some("1.3.0")
        );
        assert_eq!(
            next_version("1.2.3", &api_changes(two, one)).as_deref(),
            Some("2.0.0")
        );
        let add = |of: &str| format!("impl Add<{of}> for Meters\n");
        let changes = api_changes(&add("Meters"), &add("Seconds"));
        assert!(matches!(
            &changes[..],
            [Change::Removed(_), Change::Added(_)]
        ));
    }

    #[test]
    fn a_method_added_to_a_trait_with_a_body_is_not_breaking() {
        let before = "trait Show {\n    fn show(self: &Self)\n}\n";
        let with =
            |line: &str| format!("trait Show {{\n    fn show(self: &Self)\n    {line}\n}}\n");
        let defaulted = api_changes(before, &with("fn hide(self: &Self) = …"));
        assert_eq!(next_version("1.2.3", &defaulted).as_deref(), Some("1.3.0"));
        let required = api_changes(before, &with("fn hide(self: &Self)"));
        assert_eq!(next_version("1.2.3", &required).as_deref(), Some("2.0.0"));
    }

    #[test]
    fn a_default_added_is_not_breaking_but_one_changed_or_gone_is() {
        let bump =
            |before: &str, after: &str| next_version("1.2.3", &api_changes(before, after)).unwrap();
        let plain = "struct P { x: List<A, B>, y: i32, .. } @contract .y > 0\n";
        let given = "struct P { x: List<A, B> = f(1, \"a, b\"), y: i32, .. } @contract .y > 0\n";
        assert_eq!(bump(plain, given), "1.3.0");
        assert_eq!(bump(given, plain), "2.0.0");
        let other = "struct P { x: List<A, B> = f(2, \"a, b\"), y: i32, .. } @contract .y > 0\n";
        assert_eq!(bump(given, other), "2.0.0");
        // Its private fields given defaults: it can be made with a literal now.
        let makeable = "struct P { x: List<A, B>, y: i32, .. = … } @contract .y > 0\n";
        assert_eq!(bump(plain, makeable), "1.3.0");
        assert_eq!(bump(makeable, plain), "2.0.0");
        // A field added is breaking, default or not: a pattern without `..` names every field.
        let more = "struct P { x: List<A, B>, y: i32, z: i32 = 0, .. } @contract .y > 0\n";
        assert_eq!(bump(plain, more), "2.0.0");
    }

    #[test]
    fn a_parameters_default_added_is_not_breaking_but_one_changed_or_gone_is() {
        let bump =
            |before: &str, after: &str| next_version("1.2.3", &api_changes(before, after)).unwrap();
        let plain = "fn open(at: Map<A, B>, by: string) -> i32 @require at.len > 0\n";
        let given = "fn open(at: Map<A, B>, by: string = f(\"a) < b\")) -> i32 @require at.len > 0\n";
        assert_eq!(bump(plain, given), "1.3.0");
        assert_eq!(bump(given, plain), "2.0.0");
        assert_eq!(bump(given, &given.replace("f(", "g(")), "2.0.0");
        // Renamed, it's called as it was.
        assert_eq!(bump(given, &given.replace("by:", "with:")), "1.2.4");
        // One more, default or not: `let f = open` is of another type.
        let more = "fn open(at: Map<A, B>, by: string, more: i32 = 0) -> i32 @require at.len > 0\n";
        assert_eq!(bump(plain, more), "2.0.0");
        let method = |line: &str| format!("trait Scale {{\n    pub {line}\n}}\n");
        let (was, is) = (method("fn scale(&self, by: i32) -> i32"), method("fn scale(&self, by: i32 = 3) -> i32"));
        assert_eq!(bump(&was, &is), "1.3.0");
    }

    #[test]
    fn asking_less_or_promising_more_is_not_breaking() {
        let was = "fn halve(n: i32) -> i32 @require n > 0 @contract result < n\n";
        let minor = |now: &str| next_version("1.0.0", &api_changes(was, now)).unwrap();
        assert_eq!(
            minor("fn halve(n: i32) -> i32 @contract result < n\n"),
            "1.1.0"
        );
        assert_eq!(
            minor(
                "fn halve(n: i32) -> i32 @require n > 0 @contract result < n @contract result >= 0\n"
            ),
            "1.1.0"
        );
        // Asking more, promising less, or both at once.
        assert_eq!(
            minor("fn halve(n: i32) -> i32 @require n > 1 @contract result < n\n"),
            "2.0.0"
        );
        assert_eq!(minor("fn halve(n: i32) -> i32 @require n > 0\n"), "2.0.0");
        assert_eq!(
            minor("fn halve(n: i64) -> i32 @contract result < n\n"),
            "2.0.0"
        );
    }

    #[test]
    fn a_parameter_renamed_is_no_change_to_what_calls_it() {
        let was = "fn drop<T, F is fn(&T) -> bool>(value: T, f: F) -> T @require value.value > 0 @contract result == value\n";
        let bump = |now: &str| next_version("1.2.3", &api_changes(was, now)).unwrap();
        assert_eq!(
            bump(
                "fn drop<T, F is fn(&T) -> bool>(_value: T, g: F) -> T @require _value.value > 0 @contract result == _value\n"
            ),
            "1.2.4"
        );
        // Still a change where something else is: the field it reads, or the order.
        assert_eq!(
            bump(
                "fn drop<T, F is fn(&T) -> bool>(_value: T, f: F) -> T @require _value._value > 0 @contract result == _value\n"
            ),
            "2.0.0"
        );
        assert_eq!(
            bump(
                "fn drop<T, F is fn(&T) -> bool>(f: T, value: F) -> T @require value.value > 0 @contract result == value\n"
            ),
            "2.0.0"
        );
        // Renamed while a `@require` is taken away: no more than that.
        assert_eq!(
            bump("fn drop<T, F is fn(&T) -> bool>(v: T, f: F) -> T @contract result == v\n"),
            "1.3.0"
        );
    }

    #[test]
    fn a_trait_that_can_no_longer_be_any_is_breaking() {
        let changes = api_changes("any Show\nuse som::data\n", "use som::data\n");
        assert_eq!(next_version("1.2.3", &changes).as_deref(), Some("2.0.0"));
    }

    #[test]
    fn the_same_line_under_two_owners_is_two_items() {
        let before = "impl A {\n    fn f()\n}\nimpl B {\n    fn f()\n}\n";
        let after = "impl A {\n    fn f()\n}\nimpl B {\n}\n";
        let changes = api_changes(before, after);
        assert!(
            matches!(&changes[..], [Change::Removed(e)] if e.owner.as_deref() == Some("impl B"))
        );
    }

    #[test]
    fn no_change_is_a_patch_additions_a_minor_and_anything_gone_a_major() {
        assert_eq!(next_version("1.2.3", &[]).as_deref(), Some("1.2.4"));
        let added = api_changes("fn f()\n", "fn f()\nfn g()\n");
        assert_eq!(next_version("1.2.3", &added).as_deref(), Some("1.3.0"));
        let changed = api_changes("fn f()\n", "fn f(x: i32)\n");
        assert_eq!(next_version("1.2.3", &changed).as_deref(), Some("2.0.0"));
        let removed = api_changes("fn f()\n", "");
        assert_eq!(next_version("1.2.3", &removed).as_deref(), Some("2.0.0"));
    }

    #[test]
    fn adding_to_a_trait_is_breaking() {
        let changes = api_changes(
            BEFORE,
            &BEFORE.replace(
                "    fn show(self: &Self)\n",
                "    fn show(self: &Self)\n    fn hide(self: &Self)\n",
            ),
        );
        assert_eq!(next_version("1.2.3", &changes).as_deref(), Some("2.0.0"));
    }

    #[test]
    fn before_one_point_oh_breaking_is_a_minor_and_the_rest_patches() {
        let removed = api_changes("fn f()\n", "");
        assert_eq!(next_version("0.4.2", &removed).as_deref(), Some("0.5.0"));
        let added = api_changes("", "fn g()\n");
        assert_eq!(next_version("0.4.2", &added).as_deref(), Some("0.4.3"));
        assert_eq!(next_version("0.4.2", &[]).as_deref(), Some("0.4.3"));
    }

    #[test]
    fn a_version_line_is_read_and_not_an_item() {
        let stamped = format!("version 1.2.3\n{BEFORE}");
        assert_eq!(dump_version(&stamped).as_deref(), Some("1.2.3"));
        assert_eq!(dump_version(BEFORE), None);
        assert!(api_changes(&stamped, BEFORE).is_empty());
        assert!(api_changes(&stamped, &format!("version 1.3.0\n{BEFORE}")).is_empty());
    }

    #[test]
    fn a_prerelease_counts_up_whatever_changed_and_build_metadata_is_dropped() {
        let removed = api_changes("fn f()\n", "");
        for (version, next) in [
            ("1.3.0-rc.1", "1.3.0-rc.2"),
            ("1.3.0-rc.9", "1.3.0-rc.10"),
            ("1.3.0-alpha", "1.3.0-alpha.1"),
            ("1.3.0-1", "1.3.0-2"),
            ("1.3.0-rc.1+sha.5", "1.3.0-rc.2"),
            ("1.2.3+sha.5", "1.3.0"),
        ] {
            let changes = match version.contains("+sha.5") && !version.contains('-') {
                true => api_changes("", "fn g()\n"),
                false => removed.clone(),
            };
            assert_eq!(
                next_version(version, &changes).as_deref(),
                Some(next),
                "{version}"
            );
        }
        assert_eq!(next_version("1.2.3-", &[]), None);
        assert_eq!(next_version("1.2.3+", &[]), None);
        assert_eq!(next_version("1.2.3-rc..1", &[]), None);
        assert_eq!(next_version("1.2.3-rc_1", &[]), None);
    }

    #[test]
    fn a_prerelease_label_makes_the_next_version_one() {
        let removed = api_changes("fn f()\n", "");
        let added = api_changes("", "fn g()\n");
        let next = |version, changes: &[Change], label| next_prerelease(version, changes, label);
        assert_eq!(next("1.2.3", &removed, "rc").as_deref(), Some("2.0.0-rc.1"));
        assert_eq!(next("1.2.3", &added, "rc").as_deref(), Some("1.3.0-rc.1"));
        assert_eq!(next("1.2.3", &[], "beta").as_deref(), Some("1.2.4-beta.1"));
        assert_eq!(
            next("2.0.0-rc.1", &removed, "rc").as_deref(),
            Some("2.0.0-rc.2")
        );
        assert_eq!(
            next("2.0.0-rc.2", &removed, "beta").as_deref(),
            Some("2.0.0-beta.1")
        );
        assert_eq!(next("2.0.0-rc", &[], "rc").as_deref(), Some("2.0.0-rc.1"));
        assert_eq!(
            next("2.0.0-rc.1+sha", &[], "rc").as_deref(),
            Some("2.0.0-rc.2")
        );
        assert_eq!(next("1.2.3", &[], "r c"), None);
        assert_eq!(next("1.2", &[], "rc"), None);
        assert!(is_label("rc") && is_label("sha.5-1") && !is_label("") && !is_label("a b"));
    }

    #[test]
    fn source_fingerprints_are_read_diffed_and_not_items() {
        let pair = |name: &str, hash: &str| (name.to_string(), hash.to_string());
        let before = vec![
            pair("a.som", "1"),
            pair("b file.som", "2"),
            pair("gone.som", "3"),
        ];
        let now = vec![
            pair("a.som", "1"),
            pair("b file.som", "9"),
            pair("new.som", "4"),
        ];
        let text = format!("version 1.0.0\n{}{BEFORE}", sources_lines(&before));
        assert_eq!(dump_sources(&text), Some(before.clone()));
        assert_eq!(dump_sources(BEFORE), None);
        assert!(api_changes(&text, BEFORE).is_empty());
        assert_eq!(
            file_changes(&before, &now),
            ["`b file.som`", "`gone.som` (gone)", "`new.som` (new)"]
        );
        assert!(file_changes(&before, &before).is_empty());
    }

    #[test]
    fn nothing_is_to_be_released_only_when_the_code_is_known_to_be_the_same() {
        assert!(nothing_to_release(&[], Some(&[])));
        assert!(!nothing_to_release(&[], None));
        assert!(!nothing_to_release(&[], Some(&["`a.som`".to_string()])));
        let added = api_changes("", "fn g()\n");
        assert!(!nothing_to_release(&added, Some(&[])));
    }

    #[test]
    fn with_the_api_as_it_was_the_changelog_lists_the_files() {
        let files = ["`a.som`".to_string(), "`b.som` (new)".to_string()];
        assert_eq!(
            changelog(&[], &files),
            "### Changed files\n\n- `a.som`\n- `b.som` (new)\n"
        );
    }

    #[test]
    fn a_new_trait_is_not_added_to_but_an_old_one_is() {
        let new = api_changes("", "trait Show\nimpl Show {\n}\n");
        assert!(!new.iter().any(|c| adds_to_existing_trait(c, &new)));
        let dump = "trait Show {\n    fn show(self: &Self)\n}\n";
        let grown = "trait Show {\n    fn show(self: &Self)\n    fn hide(self: &Self)\n}\n";
        let brand_new = api_changes("fn f()\n", &format!("fn f()\n{dump}"));
        assert_eq!(next_version("1.2.3", &brand_new).as_deref(), Some("1.3.0"));
        let added_to = api_changes(dump, grown);
        assert_eq!(next_version("1.2.3", &added_to).as_deref(), Some("2.0.0"));
        let text = changelog(&brand_new, &[]);
        assert!(!text.contains("Added to a trait"), "{text}");
        assert!(changelog(&added_to, &[]).contains("Added to a trait"));
    }

    #[test]
    fn a_first_release_lists_all_of_the_api_as_added() {
        let text = changelog(
            &api_changes(
                "",
                "mod som::io\nfn println<T>(value: T)\nimpl Hasher {\n    fn new() -> Hasher\n}\n",
            ),
            &[],
        );
        assert_eq!(
            text,
            "### `som::io`\n\n```diff\n+ fn println<T>(value: T)\n+impl Hasher {\n+    fn new() -> Hasher\n+}\n```\n"
        );
    }

    #[test]
    fn an_owner_is_added_or_removed_whole_only_if_all_of_it_is() {
        let diff = |before: &str, after: &str| plain_diff(&api_changes(before, after));
        let one = "impl A {\n    fn f()\n}\n";
        let two = "impl A {\n    fn f()\n    fn g()\n}\n";
        // New: its line and its `}` are added too.
        assert_eq!(diff("", one), "program\n+impl A {\n+    fn f()\n+}\n");
        // Gone: removed with it.
        assert_eq!(diff(one, ""), "program\n-impl A {\n-    fn f()\n-}\n");
        // It was there, and is: it's only context.
        assert_eq!(diff(one, two), "program\n impl A {\n+    fn g()\n }\n");
        assert_eq!(diff(two, one), "program\n impl A {\n-    fn g()\n }\n");
        // Another owner of the same name, in another module, is another.
        let before = "mod x\nimpl A {\n    fn f()\n}\n";
        let after = "mod x\nimpl A {\n    fn f()\n}\nmod y\nimpl A {\n    fn f()\n}\n";
        assert_eq!(diff(before, after), "y\n+impl A {\n+    fn f()\n+}\n");
    }

    #[test]
    fn a_trait_added_whole_is_its_block_and_not_also_a_line() {
        let dump = "trait Show<T>: Base {\n    fn show(self: &Self)\n}\n";
        let added = changelog(&api_changes("", dump), &[]);
        assert_eq!(
            added,
            "### `program`\n\n```diff\n+trait Show<T>: Base {\n+    fn show(self: &Self)\n+}\n```\n"
        );
        let removed = plain_diff(&api_changes(dump, ""));
        assert_eq!(
            removed,
            "program\n-trait Show<T>: Base {\n-    fn show(self: &Self)\n-}\n"
        );
        // A method added to a trait that's there is context, and says what it asks of others.
        let grown =
            "trait Show<T>: Base {\n    fn show(self: &Self)\n    fn hide(self: &Self)\n}\n";
        let text = changelog(&api_changes(dump, grown), &[]);
        assert!(
            text.contains("\n trait Show<T>: Base {\n+    fn hide(self: &Self)\n }\n"),
            "{text}"
        );
        assert!(text.contains("Added to a trait"));
    }

    #[test]
    fn release_drops_build_metadata_and_with_build_adds_it() {
        assert_eq!(release("1.2.3+abc").as_deref(), Some("1.2.3"));
        assert_eq!(release("1.2.3-rc.1+abc").as_deref(), Some("1.2.3-rc.1"));
        assert_eq!(release("1.2.3").as_deref(), Some("1.2.3"));
        assert_eq!(release("x"), None);
        assert_eq!(
            with_build("1.2.4", "sha.abc-1").as_deref(),
            Some("1.2.4+sha.abc-1")
        );
        assert_eq!(with_build("1.2.4+old", "new").as_deref(), Some("1.2.4+new"));
        assert_eq!(with_build("1.2.4", "a b"), None);
        assert_eq!(with_build("1.2.4", ""), None);
    }

    #[test]
    fn a_version_has_three_numbers() {
        assert_eq!(next_version("1.2", &[]), None);
        assert_eq!(next_version("1.2.x", &[]), None);
        assert_eq!(next_version("v1.2.3", &[]), None);
    }

    #[test]
    fn the_changelog_is_a_diff_block_for_each_owner() {
        let text = changelog(&api_changes(BEFORE, AFTER), &[]);
        assert_eq!(
            text,
            "\
### `som::data`

```diff
 impl Version {
-    fn bump(self: &mut Version)
-    fn set(self: &mut Version, x: i32)
+    fn set(self: &mut Version, x: i32, y: i32)
+    fn new() -> Version
 }
- fn old()
 trait Show {
+    fn hide(self: &Self)
 }
```

Added to a trait: what implements it has to write it, unless it has a body.
"
        );
        assert_eq!(changelog(&[], &[]), "");
    }
}
