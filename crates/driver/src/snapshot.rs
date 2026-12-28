//! A program's packages and its base ([`crate::incremental`]), in a file beside the program: a
//! build in another process goes on from them as one that has them in memory does.
//!
//! The file is pieces that are read apart, on every core: each unit's syntax tree, names and types,
//! the base's functions some thousands at a time, and what it has one of. A lowered function
//! of a package's own is read only once it's asked for ([`som_base::late`]). In front of the pieces
//! is what it all has to be as saved: how the program is built ([`key`]) and every file of its
//! packages. If any of it isn't, the file is of no use.

use crate::incremental::{Base, Compiled, Files};
use crate::session::{Session, this_build};
use crate::timings::time_in;
use crate::{BuildOptions, Options, Shader, libraries, targets, units};
use crate::libraries::SymbolsRead;
use bincode::Options as _;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use som_ast::{Ast, UnitId};
use som_base::units::Units;
use som_base::{Arena, sources};
use som_mir::{FuncId, Function, Mir, TypeTable};
use std::fs::File;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Changed whenever what's written changes in a way the compiler's own stamp wouldn't show.
const FORMAT: u32 = 1;

/// How many of the base's functions are a piece.
const FUNCTIONS: usize = 500;

/// What's before the pieces.
#[derive(Serialize, Deserialize)]
struct Head {
    files: Files,
    objects: Vec<PathBuf>,
    units: Vec<String>,
    std_types: usize,
    /// How many units the base's functions are in, theirs the last.
    functions_in: usize,
    /// Each piece, and how many bytes it has: they follow each other.
    pieces: Vec<(Kind, u64)>,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Sources,
    Ast,
    Resolved,
    Typeck,
    Types,
    Lowered,
    Mir,
    Functions,
    Kept,
    Shaders,
    Code,
    Symbols,
}

/// A piece, read.
enum Piece {
    Ast(Ast),
    Resolved(som_resolve::Resolved),
    Typeck(som_typeck::Base),
    Types(TypeTable),
    Lowered(som_lower::Saved),
    Mir(Mir),
    Functions(Vec<Option<Function>>),
    Kept(som_lower::Kept),
    Shaders((Vec<(FuncId, Shader)>, Vec<som_comptime::Said>)),
    Code(som_codegen::Base),
    Symbols(SymbolsRead),
}

fn codec() -> impl bincode::Options {
    bincode::DefaultOptions::new()
}

/// Where the snapshot of the program built to `output` is.
pub(crate) fn path(output: &Path) -> PathBuf {
    output.with_extension("base")
}

/// How the program at `path` is built, all that isn't in its packages' files.
pub(crate) fn key(path: &Path, options: &Options, build: &BuildOptions) -> String {
    let mut h = DefaultHasher::new();
    this_build().hash(&mut h);
    env!("CARGO_PKG_VERSION").hash(&mut h);
    format!("{options:?}").hash(&mut h);
    build.opt_level.flag().hash(&mut h);
    path.canonicalize().ok().hash(&mut h);
    units::compiler_file(&options.toolchain).hash(&mut h);
    format!("// som base v{FORMAT} {:016x}", h.finish())
}

type Put<'a> = Box<dyn Fn() -> bincode::Result<Vec<u8>> + Sync + 'a>;

/// What of a snapshot is its packages' alone, written: it can be while their base is made.
pub(crate) struct Begun {
    writer: sources::Writer,
    pieces: bincode::Result<Vec<(Kind, Vec<u8>)>>,
}

impl Begun {
    fn put(&self, puts: &[(Kind, Put)]) -> bincode::Result<Vec<(Kind, Vec<u8>)>> {
        self.writer.each(puts, |(kind, put)| put().map(|bytes| (*kind, bytes))).into_iter().collect()
    }
}

/// Begins on the snapshot of a base of `session`.
pub(crate) fn begin(session: &Session) -> Begun {
    let mut puts: Vec<(Kind, Put)> = Vec::new();
    for unit in 0..session.units().len() as UnitId {
        puts.push((Kind::Ast, Box::new(move || codec().serialize(&session.ast.part(unit)))));
        puts.push((Kind::Resolved, Box::new(move || codec().serialize(&session.resolved.part(unit)))));
        puts.push((Kind::Typeck, Box::new(move || {
            let mut typeck = session.typeck.part(unit);
            // The base's, which is a piece of its own.
            *typeck.table_mut() = TypeTable::default();
            codec().serialize(&typeck)
        })));
    }
    for lowered in &session.lowered {
        puts.push((Kind::Lowered, Box::new(|| codec().serialize(&**lowered))));
    }
    let mut begun = Begun { writer: sources::Writer::default(), pieces: Ok(Vec::new()) };
    begun.pieces = begun.put(&puts);
    begun
}

/// Writes `base` to the file at `path`, whole or not at all, with what was `begun` of its session.
pub(crate) fn write(path: &Path, key: &str, files: &Files, mut begun: Begun, base: &Base) -> std::io::Result<()> {
    let Some(compiled) = &base.compiled else {
        return Ok(());
    };
    let session = &base.session;
    let mut puts: Vec<(Kind, Put)> = Vec::new();
    puts.push((Kind::Types, Box::new(|| codec().serialize(session.typeck.table()))));
    let last = base.mir.funcs.unit();
    for functions in base.mir.funcs.items_of(last).chunks(FUNCTIONS) {
        puts.push((Kind::Functions, Box::new(|| codec().serialize(functions))));
    }
    puts.push((Kind::Mir, Box::new(|| {
        let mut rest = base.mir.clone();
        rest.funcs = Arena::new();
        codec().serialize(&rest)
    })));
    puts.push((Kind::Kept, Box::new(|| codec().serialize(&base.kept))));
    puts.push((Kind::Shaders, Box::new(|| codec().serialize(&(&base.shaders, &base.said)))));
    puts.push((Kind::Code, Box::new(|| codec().serialize(&compiled.code))));
    puts.push((Kind::Symbols, Box::new(|| codec().serialize(&libraries::symbols_read()))));
    let rest = begun.put(&puts).map_err(std::io::Error::other)?;
    let mut pieces = std::mem::replace(&mut begun.pieces, Ok(Vec::new())).map_err(std::io::Error::other)?;
    pieces.extend(rest);
    let table = codec().serialize(&begun.writer.table()).map_err(std::io::Error::other)?;
    pieces.insert(0, (Kind::Sources, table));
    let head = Head {
        files: files.clone(),
        objects: compiled.objects.clone(),
        units: session.units().to_vec(),
        std_types: session.std_types(),
        functions_in: base.mir.funcs.unit() as usize + 1,
        pieces: pieces.iter().map(|(kind, bytes)| (*kind, bytes.len() as u64)).collect(),
    };
    let head = codec().serialize(&head).map_err(std::io::Error::other)?;

    let temp = path.with_extension(format!("base.{}", std::process::id()));
    let written = (|| {
        let mut file = File::create(&temp)?;
        writeln!(file, "{key}")?;
        file.write_all(&(head.len() as u64).to_le_bytes())?;
        file.write_all(&head)?;
        for (_, bytes) in &pieces {
            file.write_all(bytes)?;
        }
        drop(file);
        std::fs::rename(&temp, path)
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    written
}

/// The base in the file at `path`, if it was written with `key`, and what it was made of, which it's
/// of no use without: whoever reads it sees to that.
pub(crate) fn read(path: &Path, key: &str, options: &Options) -> Option<(Files, Base)> {
    let mut file = BufReader::new(File::open(path).ok()?);
    let mut first = String::new();
    file.read_line(&mut first).ok()?;
    if first.trim_end_matches('\n') != key {
        return None;
    }
    let mut len = [0; 8];
    file.read_exact(&mut len).ok()?;
    let head: Head = codec().deserialize(&bytes_of(&mut file, u64::from_le_bytes(len))?).ok()?;
    if !head.objects.iter().all(|object| object.exists()) {
        return None;
    }
    let mut at = file.stream_position().ok()?;
    let mut pieces: Vec<(usize, Kind, u64, u64)> = Vec::new();
    for (i, &(kind, len)) in head.pieces.iter().enumerate() {
        pieces.push((i, kind, at, len));
        at += len;
    }
    let (_, Kind::Sources, _, len) = pieces.remove(0) else {
        return None;
    };
    let table: Vec<sources::Written> = codec().deserialize(&bytes_of(&mut file, len)?).ok()?;
    let table = sources::made(table);
    // The longest to read first, so none is left when the others are done.
    pieces.sort_by_key(|&(.., len)| std::cmp::Reverse(len));
    let mut read = som_base::parallel::map(&pieces, |&(i, kind, at, len)| {
        let mut file = File::open(path).ok()?;
        file.seek(SeekFrom::Start(at)).ok()?;
        let bytes = bytes_of(&mut file, len)?;
        Some((i, sources::reading_from(&table, || kind.read(&bytes))?))
    })
    .into_iter()
    .collect::<Option<Vec<(usize, Piece)>>>()?;
    read.sort_by_key(|&(i, _)| i);
    time_in(Some("base"), "put together", || assemble(head, read.into_iter().map(|(_, piece)| piece), options))
}

fn bytes_of(file: &mut impl Read, len: u64) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(usize::try_from(len).ok()?);
    file.take(len).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 == len).then_some(bytes)
}

impl Kind {
    fn read(self, bytes: &[u8]) -> Option<Piece> {
        fn of<T: DeserializeOwned>(bytes: &[u8]) -> Option<T> {
            codec().deserialize(bytes).ok()
        }
        Some(match self {
            Kind::Sources => return None,
            Kind::Ast => Piece::Ast(of(bytes)?),
            Kind::Resolved => Piece::Resolved(of(bytes)?),
            Kind::Typeck => Piece::Typeck(of(bytes)?),
            Kind::Types => Piece::Types(of(bytes)?),
            Kind::Lowered => Piece::Lowered(of(bytes)?),
            Kind::Mir => Piece::Mir(of(bytes)?),
            Kind::Functions => Piece::Functions(of(bytes)?),
            Kind::Kept => Piece::Kept(of(bytes)?),
            Kind::Shaders => Piece::Shaders(of(bytes)?),
            Kind::Code => Piece::Code(of(bytes)?),
            Kind::Symbols => Piece::Symbols(of(bytes)?),
        })
    }
}

/// `first`, or it with `next` taken in.
fn absorb<T: Units>(first: &mut Option<T>, next: T) {
    match first {
        Some(first) => first.absorb(next),
        None => *first = Some(next),
    }
}

/// The base of `pieces`, which are in the order they were written.
fn assemble(head: Head, pieces: impl Iterator<Item = Piece>, options: &Options) -> Option<(Files, Base)> {
    let (mut ast, mut resolved, mut typeck, mut types) = (None, None, None, None);
    let (mut mir, mut kept, mut shaders, mut code) = (None, None, None, None);
    let (mut lowered, mut functions) = (Vec::new(), Vec::new());
    for piece in pieces {
        match piece {
            Piece::Ast(part) => absorb(&mut ast, part),
            Piece::Resolved(part) => absorb(&mut resolved, part),
            Piece::Typeck(part) => absorb(&mut typeck, part),
            Piece::Types(all) => types = Some(all),
            Piece::Lowered(part) => lowered.push(Arc::new(part)),
            Piece::Mir(rest) => mir = Some(rest),
            Piece::Functions(some) => functions.extend(some),
            Piece::Kept(all) => kept = Some(all),
            Piece::Shaders(all) => shaders = Some(all),
            Piece::Code(all) => code = Some(all),
            Piece::Symbols(read) => libraries::symbols_were(read),
        }
    }
    let mut ast: Ast = ast?;
    ast.system = Some(targets::system_condition(options.toolchain.target.os()));
    let mut typeck: som_typeck::Base = typeck?;
    *typeck.table_mut() = types?;
    let mut units: Vec<Vec<Option<Function>>> = (1..head.functions_in).map(|_| Vec::new()).collect();
    units.push(functions);
    let session = Session::of(ast, resolved?, typeck, options.toolchain.clone(), (head.units, head.std_types), lowered, head.files.opened.clone());
    let mut mir: Mir = mir?;
    let (shaders, said) = shaders?;
    mir.funcs = Arena::from_slots(units);
    Some((head.files, Base { session, mir, kept: kept?, shaders, said, compiled: Some(Compiled { code: code?, objects: head.objects }) }))
}
