//! The registry: which versions a package has, and the commit of its repository each one is.
//!
//! It's a git repository of files, `packages/<name>`, fetched into the cache. A file says the
//! package's repository, then a line for each version, which is never changed or taken away:
//!
//! ```text
//! repository github.com/som-language/wgpu
//! 0.1.0 2b920d0…
//! 0.1.1 c8929c3…
//! ```
//!
//! So the lowest version that will do is the same whenever it's asked, and what's in the cache
//! is enough to say it.

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::package::{cache, git};

/// Where the registry is, but for `$SOM_REGISTRY`.
const REGISTRY: &str = "https://github.com/som-language/registry";
/// The branch of the cached repository that's the registry as last fetched.
const FETCHED: &str = "refs/heads/registry";
/// How long what was fetched is new enough for a version it hasn't: a program is loaded more than once in
/// a build, and at each key typed in an editor.
const FRESH: Duration = Duration::from_secs(180);

/// A version, `0.1.2`: major, minor and patch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Version([u64; 3]);

impl Version {
    /// `0.1.2`, or with the end left out, `0.1` for `0.1.0`.
    pub fn read(text: &str) -> Option<Version> {
        let mut parts = [0; 3];
        let mut count = 0;
        for part in text.split('.') {
            let digits = !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
            *parts.get_mut(count)? = digits.then(|| part.parse().ok())??;
            count += 1;
        }
        Some(Version(parts))
    }

    /// Whether this can take the place of `wanted`: it isn't older, and nothing `wanted` has was
    /// changed or taken away since, which is a new major version, or before 1.0 a new minor one.
    pub fn does_for(self, wanted: Version) -> bool {
        self >= wanted && self.line() == wanted.line()
    }

    fn line(self) -> (u64, u64) {
        let Version([major, minor, _]) = self;
        (major, if major == 0 { minor } else { 0 })
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Version([major, minor, patch]) = self;
        write!(f, "{major}.{minor}.{patch}")
    }
}

/// A version of a package, as the registry has it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Release {
    /// `host/owner/repo`.
    pub repo: String,
    pub version: Version,
    pub commit: String,
}

/// The lowest version of package `name` that does for `wanted`.
pub(crate) fn lowest(name: &str, wanted: &str) -> Result<Release, String> {
    let version = Version::read(wanted)
        .ok_or_else(|| format!("`{wanted}` isn't a version: `0.1` or `0.1.2`"))?;
    let pick = |all: &[Release]| {
        (all.iter())
            .filter(|r| r.version.does_for(version))
            .min_by_key(|r| r.version)
            .cloned()
    };
    if let Some(found) = releases(name).and_then(|all| pick(&all)) {
        return Ok(found);
    }
    let fetched = refresh();
    let Some(all) = releases(name) else {
        fetched?;
        return Err(
            match som_base::diagnostics::closest_match(name, &names(), 2) {
                Some(close) => {
                    format!("can't find package `{name}` in the registry\ndid you mean `{close}`?")
                }
                None => format!("can't find package `{name}` in the registry"),
            },
        );
    };
    if let Some(found) = pick(&all) {
        return Ok(found);
    }
    fetched?;
    Err(match all.iter().map(|r| r.version).max() {
        Some(newest) => format!("`{name}` has no version for `{wanted}`: the newest is {newest}"),
        None => format!("`{name}` has no version yet"),
    })
}

/// Whether what's wrong, as a message, is the version asked for: not that there's no such package, or no
/// registry to ask.
pub(crate) fn blames_version(message: &str) -> bool {
    message.starts_with('`')
}

/// The newest version of package `name` that can take the place of `version`.
pub(crate) fn newest(name: &str, version: Version) -> Result<Release, String> {
    refresh()?;
    (releases(name).unwrap_or_default().into_iter())
        .filter(|r| r.version.does_for(version))
        .max_by_key(|r| r.version)
        .ok_or_else(|| format!("the registry has no `{name}` {version}"))
}

/// Where the registry is fetched to: a repository with no files of its own.
fn folder() -> PathBuf {
    cache().join("registry")
}

/// Fetches the registry, unless that was done just now.
fn refresh() -> Result<(), String> {
    static LAST: Mutex<Option<(Instant, Result<(), String>)>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, result)) = &*last
        && at.elapsed() < FRESH
    {
        return result.clone();
    }
    let from = std::env::var("SOM_REGISTRY").unwrap_or_else(|_| REGISTRY.to_string());
    let folder = folder();
    let _alone = crate::package::alone(&folder);
    let made = std::fs::create_dir_all(&folder)
        .map_err(|e| e.to_string())
        .and_then(|()| git(&["init", "--quiet", "--bare"], Some(&folder)))
        .and_then(|_| {
            let main = format!("+refs/heads/main:{FETCHED}");
            git(
                &["fetch", "--quiet", "--depth", "1", &from, &main],
                Some(&folder),
            )
        });
    let result = made
        .map(|_| ())
        .map_err(|e| format!("can't fetch the registry, {from}: {e}"));
    *last = Some((Instant::now(), result.clone()));
    result
}

/// The versions of package `name` in what's fetched, or none if it isn't there.
fn releases(name: &str) -> Option<Vec<Release>> {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    if name.is_empty() || !name.chars().all(plain) || !folder().is_dir() {
        return None;
    }
    let text = git(
        &["show", &format!("{FETCHED}:packages/{name}")],
        Some(&folder()),
    )
    .ok()?;
    read(&text)
}

/// The packages there are.
fn names() -> Vec<String> {
    let listed = git(
        &["ls-tree", "--name-only", &format!("{FETCHED}:packages")],
        Some(&folder()),
    );
    listed
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect()
}

/// A package's file.
fn read(text: &str) -> Option<Vec<Release>> {
    let mut lines = text
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'));
    let repo = lines.next()?.strip_prefix("repository ")?;
    let release = |line: &str| {
        let mut words = line.split(' ');
        Some(Release {
            repo: repo.to_string(),
            version: Version::read(words.next()?)?,
            commit: words.next()?.to_string(),
        })
    };
    Some(lines.filter_map(release).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(text: &str) -> Version {
        Version::read(text).unwrap()
    }

    #[test]
    fn a_version_can_leave_out_its_end() {
        assert_eq!(version("0.1"), version("0.1.0"));
        assert_eq!(version("2").to_string(), "2.0.0");
        for wrong in ["", "v0.1", "0.1.2.3", "0..1", "0.1-alpha", "+1"] {
            assert_eq!(Version::read(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn what_can_take_its_place() {
        let does = |has: &str, wanted: &str| version(has).does_for(version(wanted));
        assert!(does("0.1.3", "0.1") && does("1.4.0", "1.2.7") && does("0.1.0", "0.1.0"));
        // Before 1.0 a new minor version may break what uses it.
        assert!(!does("0.2.0", "0.1") && !does("2.0.0", "1.9") && !does("0.1.0", "0.1.1"));
    }
}
