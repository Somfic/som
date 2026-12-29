use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use som_base::Source;
use som_driver::Analysis;
use tokio::sync::{OwnedMutexGuard, RwLock};
use tower_lsp::jsonrpc::{Error, Result};
use tower_lsp::lsp_types::request::{
    GotoDeclarationParams, GotoDeclarationResponse, GotoImplementationParams,
    GotoImplementationResponse, GotoTypeDefinitionParams, GotoTypeDefinitionResponse,
};
use tower_lsp::lsp_types::*;
use tower_lsp::{Client, LanguageServer};

use crate::convert;
use crate::handlers::completion::{self, Request};
use crate::handlers::semantic_tokens::{TOKEN_MODIFIERS, TOKEN_TYPES, semantic_tokens};
use crate::handlers::tests::{self, TestStatus};
use crate::handlers::{
    Cursor, calls, definition, hover, implementation, inlay, lens, rename, signature_help, symbols,
    type_definition,
};
use crate::lookup::receiver_before;
use crate::man;
use crate::text_scan::dot_before_word;

/// How long typing has to pause before the program is analyzed again.
const DEBOUNCE: std::time::Duration = std::time::Duration::from_millis(200);

/// How long a program's tests may run, all together, before they're stopped.
const TEST_LIMIT: std::time::Duration = std::time::Duration::from_secs(10);

/// The analysis of one program.
struct Project {
    analysis: Analysis,
    /// Libraries and modules the program could import.
    importable: som_driver::Importable,
    /// Files diagnostics were published for, so they can be cleared next time.
    files: HashSet<String>,
    /// The analysis's diagnostics, by file: published with the tests' failures, again when
    /// the tests have run.
    diagnostics: HashMap<String, Vec<Diagnostic>>,
    /// The open files' text as it was analyzed: where a file's differs now, the analysis is
    /// from before the latest typing.
    analyzed_text: HashMap<PathBuf, String>,
}

pub struct SomLanguageServer {
    client: Client,
    state: Arc<State>,
}

/// What the server knows, shared with analyses running in the background.
#[derive(Default)]
struct State {
    projects: RwLock<HashMap<PathBuf, Project>>,
    /// The open files' text, which may not be saved, by path; and its version.
    documents: RwLock<HashMap<String, (i32, String)>>,
    /// Held while analyzing, for whatever it's for: an analysis takes hundreds of megabytes, so
    /// there's one at a time, and an older one never replaces a newer one's results. Waited for
    /// before `projects`, never while holding it.
    analyzing: Arc<tokio::sync::Mutex<()>>,
    /// Whether the editor can be asked to refresh inlay hints and code lenses.
    refresh: AtomicBool,
    /// Whether a program's tests run by themselves, when a file of it is opened or saved.
    tests_run: AtomicBool,
    /// Each program's tests, as they last ran, by its root.
    tests: RwLock<HashMap<PathBuf, TestStatus>>,
    /// Held while tests run: one program's at a time.
    testing: tokio::sync::Mutex<()>,
    /// Counts the test runs asked for: one that's no longer the latest when its turn comes
    /// is skipped, since a newer one will run what's saved now.
    test_runs: AtomicU64,
}

impl State {
    /// The open files' text, to analyze in place of what's on disk.
    async fn overlay(&self) -> HashMap<PathBuf, String> {
        (self.documents.read().await.iter())
            .map(|(file, (_, text))| (PathBuf::from(file), text.clone()))
            .collect()
    }

    /// Whether `file` is open with `text` in it, still.
    async fn is_now(&self, file: &str, text: &str) -> bool {
        (self.documents.read().await.get(file)).is_none_or(|(_, now)| now == text)
    }

    /// The programs the open files are in, by their roots.
    async fn open_roots(&self) -> HashSet<PathBuf> {
        (self.documents.read().await.keys()).map(|file| root_of(Path::new(file))).collect()
    }
}

/// Runs `work`, an analysis, whose `turn` it is. The turn goes with it: what asked for it may be
/// cancelled, which doesn't stop it, and the next one still waits until it's done.
async fn in_turn<R: Send + 'static>(
    turn: OwnedMutexGuard<()>,
    work: impl FnOnce() -> R + Send + 'static,
) -> Option<(R, OwnedMutexGuard<()>)> {
    tokio::task::spawn_blocking(move || (work(), turn)).await.ok()
}

/// Gives the memory of analyses that were let go of back to the system, on the side. glibc keeps
/// what's freed for the thread that allocated it, and each analysis runs on many, not the same
/// ones each time: left alone, they come to hold several analyses' worth.
fn give_back_memory() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    tokio::task::spawn_blocking(|| {
        // SAFETY: it only takes the allocator's own locks.
        unsafe { libc::malloc_trim(0) }
    });
}

/// The standard library's root, if `path` is in it: its files are one program.
fn std_root_of(path: &Path) -> Option<&'static Path> {
    som_driver::stdlib::root().filter(|_| som_driver::stdlib::contains(path))
}

/// The root of the program `path` belongs to: the standard library's, or else the nearest
/// folder with a `main.som` or a `@package.som`.
fn root_of(path: &Path) -> PathBuf {
    std_root_of(path).map_or_else(|| som_driver::program_root(path), Path::to_path_buf)
}

fn file_of(uri: &Url) -> Option<String> {
    Some(uri.to_file_path().ok()?.to_string_lossy().into_owned())
}

/// The project a file belongs to: the one rooted at its directory, or any project that
/// loaded it.
fn project_of<'a>(projects: &'a HashMap<PathBuf, Project>, file: &str) -> Option<&'a Project> {
    if let Some(project) = std_root_of(Path::new(file)).and_then(|root| projects.get(root)) {
        return Some(project);
    }
    if som_driver::is_package_file(Path::new(file)) {
        return projects.get(Path::new(file));
    }
    let dir = Path::new(file).parent()?;
    projects.get(dir).or_else(|| {
        projects
            .values()
            .find(|p| p.analysis.ast.modules.iter().any(|m| m.path == dir))
    })
}

/// Where the function a call hierarchy shows is named, which it's found again by.
fn name_of(item: CallHierarchyItem) -> TextDocumentPositionParams {
    TextDocumentPositionParams {
        text_document: TextDocumentIdentifier { uri: item.uri },
        position: item.selection_range.start,
    }
}

impl SomLanguageServer {
    pub fn new(client: Client) -> Self {
        Self {
            client,
            state: Arc::default(),
        }
    }

    /// The text of a file: as it is in the editor if it's open, or else on disk.
    async fn text_of(&self, file: &str) -> Option<String> {
        match self.state.documents.read().await.get(file) {
            Some((_, text)) => Some(text.clone()),
            None => std::fs::read_to_string(file).ok(),
        }
    }

    async fn cursor(&self, at: &TextDocumentPositionParams) -> Option<Cursor> {
        let file = file_of(&at.text_document.uri)?;
        let text = self.text_of(&file).await?;
        let offset = convert::position_to_offset(&text, &at.position)?;
        Some(Cursor { file, text, offset })
    }

    /// `answer` from the analysis of the program the cursor at `at` is in.
    async fn at_cursor<R>(
        &self,
        at: &TextDocumentPositionParams,
        answer: impl FnOnce(&Analysis, &Cursor) -> Option<R>,
    ) -> Option<R> {
        let cursor = self.cursor(at).await?;
        let projects = self.state.projects.read().await;
        answer(&project_of(&projects, &cursor.file)?.analysis, &cursor)
    }

    /// `answer` from the analysis of the program `uri` is in.
    async fn in_file<R>(
        &self,
        uri: &Url,
        answer: impl FnOnce(&Analysis, &str) -> Option<R>,
    ) -> Option<R> {
        let file = file_of(uri)?;
        let projects = self.state.projects.read().await;
        answer(&project_of(&projects, &file)?.analysis, &file)
    }

    async fn analyze(&self, uri: &Url) {
        analyze(&self.client, &self.state, uri).await;
    }

    /// Runs the tests of the program `uri` is in, on the side, if the editor asked for that.
    fn test(&self, uri: &Url) {
        if !self.state.tests_run.load(Ordering::Relaxed) {
            return;
        }
        let Ok(path) = uri.to_file_path() else {
            return;
        };
        let (client, state) = (self.client.clone(), self.state.clone());
        tokio::spawn(async move { run_tests(&client, &state, root_of(&path)).await });
    }

    /// An analysis of the program `file` is in, with `text` in place of its own: for an
    /// answer that can't wait for the next one. Its diagnostics aren't published.
    async fn analyze_with(
        &self,
        turn: OwnedMutexGuard<()>,
        file: &str,
        text: String,
    ) -> Option<(Analysis, OwnedMutexGuard<()>)> {
        let path = PathBuf::from(file);
        let root = root_of(&path);
        let mut overlay = self.state.overlay().await;
        overlay.insert(path.clone(), text);
        let options = som_driver::Options {
            overlay,
            opened: Some(path),
            every_system: true,
            knowledge: true,
            ..Default::default()
        };
        in_turn(turn, move || som_driver::analyze(&root, &options)).await
    }

    /// Analyzes again once typing pauses: unless another change comes first.
    fn analyze_soon(&self, uri: Url, version: i32) {
        let (client, state) = (self.client.clone(), self.state.clone());
        tokio::spawn(async move {
            tokio::time::sleep(DEBOUNCE).await;
            let Some(file) = file_of(&uri) else {
                return;
            };
            let current = state.documents.read().await.get(&file).map(|(v, _)| *v);
            if current == Some(version) {
                analyze(&client, &state, &uri).await;
            }
        });
    }
}

/// Analyzes the program containing `uri`, with the open files' unsaved text, and publishes
/// its diagnostics. Every program uses the standard library, so a change to it analyzes
/// them all again.
async fn analyze(client: &Client, state: &State, uri: &Url) {
    let Ok(path) = uri.to_file_path() else {
        return;
    };
    let opened = file_of(uri).unwrap_or_default();
    let root = root_of(&path);
    analyze_root(client, state, root.clone(), opened).await;
    if std_root_of(&path).is_some() {
        let others: Vec<PathBuf> = (state.projects.read().await.keys())
            .filter(|r| **r != root)
            .cloned()
            .collect();
        for other in others {
            analyze_root(client, state, other, String::new()).await;
        }
    }
}

/// Analyzes the program at `root` and publishes its diagnostics; `opened` is the file the
/// editor asked about, which gets the errors that have no place of their own. If none of its
/// files are open any more, it's let go of instead.
async fn analyze_root(client: &Client, state: &State, root: PathBuf, opened: String) {
    let turn = state.analyzing.clone().lock_owned().await;
    let open = state.open_roots().await;
    close_all_but(client, state, &open).await;
    if !open.contains(&root) {
        return;
    }

    let options = som_driver::Options {
        overlay: state.overlay().await,
        opened: (!opened.is_empty()).then(|| PathBuf::from(&opened)),
        every_system: true,
        knowledge: true,
        ..Default::default()
    };
    let analyzed_text = options.overlay.clone();
    let analyzed_root = root.clone();
    let analyzed = in_turn(turn, move || {
        let importable = som_driver::importable(&analyzed_root, &options);
        (som_driver::analyze(&analyzed_root, &options), importable)
    });
    let Some(((analysis, importable), _turn)) = analyzed.await else {
        return;
    };

    let files = loaded_files(&analysis, &opened);
    let mut by_file = diagnostics_by_file(&analysis, &files, &opened);
    let mut projects = state.projects.write().await;
    // Files that had diagnostics and no longer belong to the program get theirs cleared.
    if let Some(previous) = projects.get(&root) {
        for file in previous.files.difference(&files) {
            by_file.entry(file.clone()).or_default();
        }
    }
    let failed = match state.tests.read().await.get(&root) {
        Some(status) => tests::diagnostics(&analysis, status),
        None => HashMap::new(),
    };
    publish(
        client,
        &by_file,
        &failed,
        by_file.keys().chain(failed.keys()),
    )
    .await;
    let before = projects.insert(
        root,
        Project {
            analysis,
            importable,
            files,
            diagnostics: by_file,
            analyzed_text,
        },
    );
    drop(projects);
    drop(before);
    give_back_memory();

    // Hints and lenses asked for before this analysis finished are out of date.
    refresh(client, state, true);
}

/// Lets go of the programs that aren't `open`, with the libraries only they used, and clears
/// their diagnostics: nothing would bring those up to date.
async fn close_all_but(client: &Client, state: &State, open: &HashSet<PathBuf>) {
    let mut projects = state.projects.write().await;
    let closed: Vec<(PathBuf, Project)> =
        projects.extract_if(|root, _| !open.contains(root)).collect();
    if closed.is_empty() {
        return;
    }
    let mut tests = state.tests.write().await;
    let mut files = HashSet::new();
    let mut roots = Vec::new();
    for (root, project) in closed {
        if let Some(status) = tests.remove(&root) {
            files.extend(tests::diagnostics(&project.analysis, &status).into_keys());
        }
        files.extend(project.files);
        files.extend(project.diagnostics.into_keys());
        roots.push(root);
    }
    drop(tests);
    // A file another program has too, like the standard library's, is that one's to say.
    files.retain(|file| !projects.values().any(|p| p.files.contains(file)));
    drop(projects);
    publish(client, &HashMap::new(), &HashMap::new(), files.iter()).await;
    let _ = tokio::task::spawn_blocking(move || {
        for root in roots {
            som_driver::Session::let_go(&root);
        }
    })
    .await;
    give_back_memory();
}

/// Publishes each of `files`' diagnostics: the analysis's, and the tests' failures.
async fn publish<'a>(
    client: &Client,
    analyzed: &HashMap<String, Vec<Diagnostic>>,
    failed: &HashMap<String, Vec<Diagnostic>>,
    files: impl Iterator<Item = &'a String>,
) {
    let files: HashSet<&String> = files.collect();
    for file in files {
        let Ok(uri) = Url::from_file_path(file) else {
            continue;
        };
        let diagnostics = (analyzed.get(file).into_iter().flatten())
            .chain(failed.get(file).into_iter().flatten())
            .cloned()
            .collect();
        client.publish_diagnostics(uri, diagnostics, None).await;
    }
}

/// Asks the editor for its code lenses again, and with `hints`, its inlay hints. Each
/// refresh waits for the editor's answer, so it's sent on the side.
fn refresh(client: &Client, state: &State, hints: bool) {
    if state.refresh.load(Ordering::Relaxed) {
        let client = client.clone();
        tokio::spawn(async move {
            if hints {
                let _ = client.inlay_hint_refresh().await;
            }
            let _ = client.code_lens_refresh().await;
        });
    }
}

/// Builds and runs the tests of the program at `root`, if it checked without errors and
/// has any, showing them as running until they're done.
async fn run_tests(client: &Client, state: &State, root: PathBuf) {
    let run = state.test_runs.fetch_add(1, Ordering::SeqCst) + 1;
    let _one_at_a_time = state.testing.lock().await;
    if state.test_runs.load(Ordering::SeqCst) != run {
        return;
    }
    let has_tests = (state.projects.read().await.get(&root)).is_some_and(|p| {
        p.analysis.errors.is_empty()
            && !(p.analysis.names.program_tests(&p.analysis.ast)).is_empty()
    });
    if !has_tests {
        // Its results, if any, are of code that's changed.
        // Taken out first: the lock isn't held while waiting for the projects'.
        let before = state.tests.write().await.remove(&root);
        if let Some(before) = before {
            if let Some(project) = state.projects.read().await.get(&root) {
                let gone = tests::diagnostics(&project.analysis, &before);
                publish(client, &project.diagnostics, &HashMap::new(), gone.keys()).await;
            }
            refresh(client, state, false);
        }
        return;
    }
    (state.tests.write().await.entry(root.clone()).or_default()).running = true;
    refresh(client, state, false);

    let options = som_driver::Options {
        overlay: state.overlay().await,
        ..Default::default()
    };
    let tested = root.clone();
    let ran =
        tokio::task::spawn_blocking(move || som_driver::run_tests(&tested, &options, TEST_LIMIT))
            .await;
    let status = match ran {
        Ok(Ok(run)) => TestStatus {
            running: false,
            unbuilt: false,
            results: run.results,
            timed_out: run.timed_out.then_some(TEST_LIMIT),
        },
        _ => TestStatus {
            unbuilt: true,
            ..Default::default()
        },
    };
    let before = state
        .tests
        .write()
        .await
        .insert(root.clone(), status.clone());
    // The failures as they were and as they are: those gone are cleared.
    if let Some(project) = state.projects.read().await.get(&root) {
        let failed = tests::diagnostics(&project.analysis, &status);
        let gone = match &before {
            Some(before) => tests::diagnostics(&project.analysis, before),
            None => HashMap::new(),
        };
        let files = failed.keys().chain(gone.keys());
        publish(client, &project.diagnostics, &failed, files).await;
    } else {
        // It was closed while they ran.
        state.tests.write().await.remove(&root);
    }
    refresh(client, state, false);
}

/// Every file the program was loaded from, and the opened one.
fn loaded_files(analysis: &Analysis, opened: &str) -> HashSet<String> {
    let ast = &analysis.ast;
    let mut files: HashSet<String> = HashSet::from([opened.to_string()]);
    let spans = ast
        .funcs
        .iter()
        .map(|(id, _)| ast.funcs.span(id))
        .chain(ast.structs.iter().map(|(id, _)| ast.structs.span(id)));
    files.extend(
        spans
            .map(|s| s.source.identifier().to_string())
            .filter(|f| !f.starts_with('<')),
    );
    files
}

/// The analysis's warnings and errors, by file, with an empty list for each of `files` that
/// has none so they're cleared.
fn diagnostics_by_file(
    analysis: &Analysis,
    files: &HashSet<String>,
    opened: &str,
) -> HashMap<String, Vec<Diagnostic>> {
    let mut by_file: HashMap<String, Vec<Diagnostic>> =
        files.iter().map(|f| (f.clone(), Vec::new())).collect();
    let diagnostics = (analysis.warnings.iter().map(|w| (w.to_diagnostic(), w.faded())))
        .chain(analysis.errors.iter().map(|e| (e.to_diagnostic(), Vec::new())));
    for (diagnostic, faded) in diagnostics {
        match convert::som_diagnostic_to_lsp(&diagnostic) {
            // Shown faded, as code that does nothing: the diagnostic alone, without its hints,
            // on each part that does nothing.
            Some((file, diagnostics)) if !faded.is_empty() => {
                let first = diagnostics.into_iter().next();
                let parts = first.into_iter().flat_map(|d| {
                    faded.iter().map(move |span| Diagnostic {
                        range: convert::span_to_range(span),
                        tags: Some(vec![DiagnosticTag::UNNECESSARY]),
                        ..d.clone()
                    })
                });
                by_file.entry(file).or_default().extend(parts);
            }
            Some((file, diagnostics)) => by_file.entry(file).or_default().extend(diagnostics),
            // Errors without a place, like an unreadable file, go on the file that was opened.
            None => by_file
                .entry(opened.to_string())
                .or_default()
                .push(Diagnostic {
                    message: diagnostic.message.plain(),
                    severity: Some(DiagnosticSeverity::ERROR),
                    source: Some("som".into()),
                    ..Default::default()
                }),
        }
    }
    by_file
}

/// What the server does. Code lenses, how many references, Run, how tests did, only for
/// an editor that asks for them (`"lenses": true` in its initialization options): they
/// run the som extension's commands and use VS Code's icons, which other editors show as
/// text, out of place.
fn capabilities(lenses: bool) -> ServerCapabilities {
    ServerCapabilities {
        text_document_sync: Some(TextDocumentSyncCapability::Options(
            TextDocumentSyncOptions {
                open_close: Some(true),
                change: Some(TextDocumentSyncKind::FULL),
                save: Some(TextDocumentSyncSaveOptions::Supported(true)),
                ..Default::default()
            },
        )),
        hover_provider: Some(HoverProviderCapability::Simple(true)),
        definition_provider: Some(OneOf::Left(true)),
        declaration_provider: Some(DeclarationCapability::Simple(true)),
        type_definition_provider: Some(TypeDefinitionProviderCapability::Simple(true)),
        implementation_provider: Some(ImplementationProviderCapability::Simple(true)),
        call_hierarchy_provider: Some(CallHierarchyServerCapability::Simple(true)),
        code_action_provider: Some(CodeActionProviderCapability::Simple(true)),
        document_link_provider: Some(DocumentLinkOptions {
            resolve_provider: Some(false),
            work_done_progress_options: Default::default(),
        }),
        document_symbol_provider: Some(OneOf::Left(true)),
        document_formatting_provider: Some(OneOf::Left(true)),
        workspace_symbol_provider: Some(OneOf::Left(true)),
        references_provider: Some(OneOf::Left(true)),
        document_highlight_provider: Some(OneOf::Left(true)),
        rename_provider: Some(OneOf::Right(RenameOptions {
            prepare_provider: Some(true),
            work_done_progress_options: Default::default(),
        })),
        completion_provider: Some(CompletionOptions {
            trigger_characters: Some(vec![
                ".".to_string(),
                ":".to_string(),
                "\"".to_string(),
                " ".to_string(),
                "@".to_string(),
            ]),
            ..Default::default()
        }),
        code_lens_provider: lenses.then_some(CodeLensOptions {
            resolve_provider: Some(false),
        }),
        inlay_hint_provider: Some(OneOf::Left(true)),
        signature_help_provider: Some(SignatureHelpOptions {
            trigger_characters: Some(vec!["(".to_string(), ",".to_string()]),
            ..Default::default()
        }),
        semantic_tokens_provider: Some(SemanticTokensServerCapabilities::SemanticTokensOptions(
            SemanticTokensOptions {
                legend: SemanticTokensLegend {
                    token_types: TOKEN_TYPES.to_vec(),
                    token_modifiers: TOKEN_MODIFIERS.to_vec(),
                },
                full: Some(SemanticTokensFullOptions::Bool(true)),
                range: None,
                ..Default::default()
            },
        )),
        ..Default::default()
    }
}

#[tower_lsp::async_trait]
impl LanguageServer for SomLanguageServer {
    async fn initialize(&self, params: InitializeParams) -> Result<InitializeResult> {
        let workspace = params.capabilities.workspace.as_ref();
        let refresh = workspace
            .and_then(|w| w.inlay_hint.as_ref())
            .and_then(|i| i.refresh_support)
            .unwrap_or(false);
        self.state.refresh.store(refresh, Ordering::Relaxed);
        let asked_for = |option: &str| {
            (params.initialization_options.as_ref())
                .and_then(|o| o.get(option))
                .and_then(|o| o.as_bool())
                .unwrap_or(false)
        };
        self.state.tests_run.store(asked_for("runTests"), Ordering::Relaxed);
        Ok(InitializeResult {
            capabilities: capabilities(asked_for("lenses")),
            ..Default::default()
        })
    }

    async fn initialized(&self, _: InitializedParams) {
        self.client
            .log_message(MessageType::INFO, "som-lsp initialized")
            .await;
    }

    async fn shutdown(&self) -> Result<()> {
        Ok(())
    }

    async fn did_open(&self, params: DidOpenTextDocumentParams) {
        let document = params.text_document;
        if let Some(file) = file_of(&document.uri) {
            (self.state.documents.write().await).insert(file, (document.version, document.text));
        }
        self.analyze(&document.uri).await;
        self.test(&document.uri);
    }

    async fn did_close(&self, params: DidCloseTextDocumentParams) {
        // From now on it's read from disk; if it wasn't saved, it's analyzed as it is there. If it
        // was the last of its program's, that's let go of.
        if let Some(file) = file_of(&params.text_document.uri) {
            self.state.documents.write().await.remove(&file);
        }
        self.analyze(&params.text_document.uri).await;
    }

    async fn did_save(&self, params: DidSaveTextDocumentParams) {
        self.analyze(&params.text_document.uri).await;
        self.test(&params.text_document.uri);
    }

    async fn did_change(&self, params: DidChangeTextDocumentParams) {
        // Full sync: the last change is the whole text.
        let (Some(file), Some(change)) = (
            file_of(&params.text_document.uri),
            params.content_changes.into_iter().last(),
        ) else {
            return;
        };
        let version = params.text_document.version;
        (self.state.documents.write().await).insert(file, (version, change.text));
        self.analyze_soon(params.text_document.uri, version);
    }

    async fn hover(&self, params: HoverParams) -> Result<Option<Hover>> {
        let at = &params.text_document_position_params;
        let found = self
            .at_cursor(at, |a, cursor| {
                let function = hover::libc_function(a, &cursor.file, cursor.offset);
                Some((hover::hover(a, cursor)?, function))
            })
            .await;
        let Some((hover, function)) = found else {
            return Ok(None);
        };
        // Read once the program is let go of, as it takes starting other programs.
        let page = match function {
            Some(name) => tokio::task::spawn_blocking(move || man::page(&name)).await.ok().flatten(),
            None => None,
        };
        Ok(Some(match page {
            Some(page) => hover::with_page(hover, &page),
            None => hover,
        }))
    }

    async fn goto_definition(
        &self,
        params: GotoDefinitionParams,
    ) -> Result<Option<GotoDefinitionResponse>> {
        let at = &params.text_document_position_params;
        Ok(self.at_cursor(at, definition::definition).await)
    }

    async fn goto_declaration(
        &self,
        params: GotoDeclarationParams,
    ) -> Result<Option<GotoDeclarationResponse>> {
        let at = &params.text_document_position_params;
        Ok(self.at_cursor(at, definition::declaration).await)
    }

    async fn goto_type_definition(
        &self,
        params: GotoTypeDefinitionParams,
    ) -> Result<Option<GotoTypeDefinitionResponse>> {
        let at = &params.text_document_position_params;
        Ok(self.at_cursor(at, type_definition::type_definition).await)
    }

    async fn goto_implementation(
        &self,
        params: GotoImplementationParams,
    ) -> Result<Option<GotoImplementationResponse>> {
        let at = &params.text_document_position_params;
        let found = self.at_cursor(at, implementation::implementations).await;
        Ok(found.map(GotoImplementationResponse::Array))
    }

    async fn prepare_call_hierarchy(
        &self,
        params: CallHierarchyPrepareParams,
    ) -> Result<Option<Vec<CallHierarchyItem>>> {
        let at = &params.text_document_position_params;
        Ok(self.at_cursor(at, calls::prepare).await)
    }

    async fn incoming_calls(
        &self,
        params: CallHierarchyIncomingCallsParams,
    ) -> Result<Option<Vec<CallHierarchyIncomingCall>>> {
        Ok(self.at_cursor(&name_of(params.item), calls::incoming).await)
    }

    async fn outgoing_calls(
        &self,
        params: CallHierarchyOutgoingCallsParams,
    ) -> Result<Option<Vec<CallHierarchyOutgoingCall>>> {
        Ok(self.at_cursor(&name_of(params.item), calls::outgoing).await)
    }

    async fn code_action(&self, params: CodeActionParams) -> Result<Option<CodeActionResponse>> {
        let actions: Vec<CodeActionOrCommand> = params
            .context
            .diagnostics
            .iter()
            .flat_map(convert::fixes_from_json)
            .collect();
        Ok(Some(actions))
    }

    async fn document_link(&self, params: DocumentLinkParams) -> Result<Option<Vec<DocumentLink>>> {
        let uri = &params.text_document.uri;
        Ok(self
            .in_file(uri, |a, file| Some(definition::document_links(a, file)))
            .await)
    }

    async fn document_symbol(
        &self,
        params: DocumentSymbolParams,
    ) -> Result<Option<DocumentSymbolResponse>> {
        let uri = &params.text_document.uri;
        let symbols = self
            .in_file(uri, |a, file| Some(symbols::document_symbols(a, file)))
            .await;
        Ok(symbols.map(DocumentSymbolResponse::Nested))
    }

    /// The file laid out by `som format`'s rules, as one edit of the whole. Nothing for a file that
    /// doesn't parse, as while it's being typed.
    async fn formatting(&self, params: DocumentFormattingParams) -> Result<Option<Vec<TextEdit>>> {
        let Some(file) = file_of(&params.text_document.uri) else {
            return Ok(None);
        };
        let Some(text) = self.text_of(&file).await else {
            return Ok(None);
        };
        let laid_out = match som_fmt::format(&text, &som_fmt::Options::default()) {
            Ok(laid_out) => laid_out,
            Err(som_fmt::Error::Parse { .. }) => return Ok(None),
            Err(e) => {
                let message = format!("som format left {file} as it is: {e}");
                self.client.log_message(MessageType::WARNING, message).await;
                return Ok(None);
            }
        };
        if laid_out == text {
            return Ok(Some(Vec::new()));
        }
        let range = Range::new(Position::new(0, 0), convert::offset_to_position(&text, text.len()));
        Ok(Some(vec![TextEdit::new(range, laid_out)]))
    }

    async fn references(&self, params: ReferenceParams) -> Result<Option<Vec<Location>>> {
        let declarations = params.context.include_declaration;
        let at = &params.text_document_position;
        Ok(self
            .at_cursor(at, |a, cursor| rename::references(a, cursor, declarations))
            .await)
    }

    async fn document_highlight(
        &self,
        params: DocumentHighlightParams,
    ) -> Result<Option<Vec<DocumentHighlight>>> {
        let at = &params.text_document_position_params;
        Ok(self.at_cursor(at, rename::highlights).await)
    }

    async fn prepare_rename(
        &self,
        params: TextDocumentPositionParams,
    ) -> Result<Option<PrepareRenameResponse>> {
        let answer = self.at_cursor(&params, |a, cursor| {
            let Some(uses) = rename::uses_at(a, &cursor.file, cursor.offset) else {
                return Some(Err(Error::invalid_params("there's nothing to rename here")));
            };
            if let Err(why) = rename::renamable(a, &uses) {
                return Some(Err(Error::invalid_params(why)));
            }
            let range = convert::span_to_range(&uses.at.span);
            Some(Ok(PrepareRenameResponse::Range(range)))
        });
        answer.await.transpose()
    }

    async fn rename(&self, params: RenameParams) -> Result<Option<WorkspaceEdit>> {
        let new = params.new_name.trim();
        let answer = self.at_cursor(&params.text_document_position, |a, cursor| {
            let uses = rename::uses_at(a, &cursor.file, cursor.offset)?;
            Some(
                rename::renamable(a, &uses)
                    .and_then(|()| rename::valid_name(new))
                    .map(|()| rename::rename_edit(&uses, new))
                    .map_err(Error::invalid_params),
            )
        });
        answer.await.transpose()
    }

    /// Every function, type and trait in every program whose name matches what's typed.
    async fn symbol(
        &self,
        params: WorkspaceSymbolParams,
    ) -> Result<Option<Vec<SymbolInformation>>> {
        let projects = self.state.projects.read().await;
        let mut seen = HashSet::new();
        let mut found = Vec::new();
        for project in projects.values() {
            for symbol in symbols::workspace_symbols(&project.analysis, &params.query) {
                let start = symbol.location.range.start;
                if seen.insert((symbol.location.uri.to_string(), start.line, start.character)) {
                    found.push(symbol);
                }
            }
        }
        Ok(Some(found))
    }

    async fn code_lens(&self, params: CodeLensParams) -> Result<Option<Vec<CodeLens>>> {
        let uri = &params.text_document.uri;
        let root = uri.to_file_path().ok().map(|path| root_of(&path));
        let tests = match &root {
            Some(root) if self.state.tests_run.load(Ordering::Relaxed) => {
                Some(self.state.tests.read().await.get(root).cloned().unwrap_or_default())
            }
            _ => None,
        };
        Ok(self
            .in_file(uri, |a, file| {
                Some(lens::code_lenses(a, file, uri, root.as_deref(), tests.as_ref()))
            })
            .await)
    }

    async fn semantic_tokens_full(
        &self,
        params: SemanticTokensParams,
    ) -> Result<Option<SemanticTokensResult>> {
        // The editor's text, not the file on disk: unsaved edits would shift every token.
        let Some(file) = file_of(&params.text_document.uri) else {
            return Ok(None);
        };
        let Some(text) = self.text_of(&file).await else {
            return Ok(None);
        };
        Ok(Some(SemanticTokensResult::Tokens(SemanticTokens {
            result_id: None,
            data: semantic_tokens(Arc::new(Source::from_raw_at(text, file))),
        })))
    }

    async fn completion(&self, params: CompletionParams) -> Result<Option<CompletionResponse>> {
        let at = &params.text_document_position;
        let Some(cursor) = self.cursor(at).await else {
            return Ok(None);
        };
        // The last analysis may be from before the latest typing, since it's only redone once
        // typing pauses: then the cursor can be past the end of what it parsed, and the
        // variables just declared aren't found. Then it's done now. Right after a dot, of the
        // text without the dot and what's typed after it, so what's before it still parses.
        let missing = |project: &Project| match dot_before_word(&cursor.text, cursor.offset) {
            Some(dot) => receiver_before(&project.analysis, &cursor.file, &cursor.text, dot)
                .is_none()
                .then(|| format!("{}{}", &cursor.text[..dot], &cursor.text[cursor.offset..])),
            None => (project.analyzed_text.get(Path::new(&cursor.file)) != Some(&cursor.text))
                .then(|| cursor.text.clone()),
        };
        let mut projects = self.state.projects.read().await;
        let mut fresh = None;
        if project_of(&projects, &cursor.file).is_some_and(|p| missing(p).is_some()) {
            // Not held while waiting: the analysis waited for replaces a program.
            drop(projects);
            let turn = self.state.analyzing.clone().lock_owned().await;
            // More was typed meanwhile: that's asked about on its own.
            if !self.state.is_now(&cursor.file, &cursor.text).await {
                return Err(Error::content_modified());
            }
            projects = self.state.projects.read().await;
            // The analysis waited for may have been of this text.
            let text = project_of(&projects, &cursor.file).and_then(missing);
            if let Some(text) = text {
                drop(projects);
                fresh = self.analyze_with(turn, &cursor.file, text).await;
                projects = self.state.projects.read().await;
            }
        }
        let Some(project) = project_of(&projects, &cursor.file) else {
            return Ok(None);
        };
        let request = Request::new(
            fresh.as_ref().map_or(&project.analysis, |(analysis, _)| analysis),
            &project.importable,
            &cursor.file,
            &cursor.text,
            cursor.offset,
            at.position,
        );
        let trigger = params.context.and_then(|c| c.trigger_character);
        let found = completion::complete(&request, trigger.as_deref());
        drop(projects);
        if fresh.take().is_some() {
            give_back_memory();
        }
        Ok(found.map(CompletionResponse::Array))
    }

    async fn inlay_hint(&self, params: InlayHintParams) -> Result<Option<Vec<InlayHint>>> {
        let uri = &params.text_document.uri;
        Ok(self
            .in_file(uri, |a, file| Some(inlay::inlay_hints(a, file)))
            .await)
    }

    async fn signature_help(&self, params: SignatureHelpParams) -> Result<Option<SignatureHelp>> {
        let at = &params.text_document_position_params;
        Ok(self.at_cursor(at, signature_help::signature_help).await)
    }
}

#[cfg(test)]
mod memory {
    use super::*;
    use tower_lsp::LspService;

    fn uri(file: &Path) -> Url {
        Url::from_file_path(file).unwrap()
    }

    async fn open(server: &SomLanguageServer, file: &Path, text: &str) {
        std::fs::write(file, text).unwrap();
        let text_document = TextDocumentItem::new(uri(file), "som".into(), 1, text.into());
        server.did_open(DidOpenTextDocumentParams { text_document }).await;
    }

    async fn close(server: &SomLanguageServer, file: &Path) {
        let text_document = TextDocumentIdentifier::new(uri(file));
        server.did_close(DidCloseTextDocumentParams { text_document }).await;
    }

    /// A program is kept while any of its files is open, and no longer.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_program_is_let_go_of_with_its_last_file() {
        let dir = tempfile::tempdir().unwrap();
        let (main, other) = (dir.path().join("main.som"), dir.path().join("other.som"));
        let (service, _socket) = LspService::new(SomLanguageServer::new);
        let server = service.inner();
        open(server, &main, "fn main() {}\n").await;
        open(server, &other, "fn other() {}\n").await;
        close(server, &main).await;
        assert!(server.state.projects.read().await.contains_key(dir.path()));
        close(server, &other).await;
        assert!(server.state.projects.read().await.is_empty());
    }

    /// A completion that needs an analysis waits for its turn, and is not made for text that has
    /// changed since.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_completion_of_text_that_changed_is_not_analyzed() {
        let dir = tempfile::tempdir().unwrap();
        let main = dir.path().join("main.som");
        let (service, _socket) = LspService::new(SomLanguageServer::new);
        let server = service.inner();
        open(server, &main, "fn main() {}\n").await;
        let typed = |text: &str| (2, text.to_string());
        let file = main.to_string_lossy().into_owned();
        server.state.documents.write().await.insert(file.clone(), typed("fn main() { ma }\n"));

        let turn = server.state.analyzing.clone().lock_owned().await;
        let asked = server.completion(CompletionParams {
            text_document_position: TextDocumentPositionParams {
                text_document: TextDocumentIdentifier::new(uri(&main)),
                position: Position::new(0, 14),
            },
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
            context: None,
        });
        let change = async {
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            // What waits holds nothing an analysis needs to finish.
            assert!(server.state.projects.try_write().is_ok());
            server.state.documents.write().await.insert(file, typed("fn main() { mai }\n"));
            drop(turn);
        };
        let (answer, ()) = tokio::join!(asked, change);
        assert_eq!(answer.unwrap_err(), Error::content_modified());
    }
}

#[cfg(test)]
mod published {
    use super::*;

    /// A hint, which VS Code shows as grey dots, that says all of it by itself.
    #[test]
    fn a_draft_s_checks_are_hints() {
        let (_dir, _, analysis) = crate::test_support::analyzed(
            "@draft\nfn pick(xs: [i32; 3], i: usize) -> i32 = xs[i]\n\nfn main() -> i32 = pick([1, 2, 3], 1)\n",
        );
        let said: Vec<Diagnostic> =
            diagnostics_by_file(&analysis, &HashSet::new(), "main.som").into_values().flatten().collect();
        let [hint] = said.as_slice() else { panic!("{said:?}") };
        assert_eq!(hint.severity, Some(DiagnosticSeverity::HINT));
        assert_eq!(hint.tags, None);
        assert_eq!(hint.message, "checked as the program runs: it isn't known to be inside");
        assert_eq!((hint.range.start.line, hint.range.start.character), (1, 44));
    }

    /// `@meta::warn("…")`, with where what says it is called from beside it.
    #[test]
    fn what_code_has_the_compiler_say_is_shown() {
        let (_dir, _, analysis) = crate::test_support::analyzed(
            "use som::meta\n\nfn check(n: i32) { if n > 4 { meta::warn(\"{n} is a lot\") } }\n\n@check(7)\n\nfn main() {}\n",
        );
        let said: Vec<Diagnostic> =
            diagnostics_by_file(&analysis, &HashSet::new(), "main.som").into_values().flatten().collect();
        let warning = said.iter().find(|d| d.severity == Some(DiagnosticSeverity::WARNING)).expect("a warning");
        assert!(warning.message.starts_with("7 is a lot"), "{warning:?}");
        assert_eq!(warning.range.start.line, 2);
        // Itself, then the call.
        let places = warning.related_information.as_ref().expect("where it's called");
        let lines: Vec<u32> = places.iter().map(|p| p.location.range.start.line).collect();
        assert_eq!(lines, [2, 4]);
    }
}
