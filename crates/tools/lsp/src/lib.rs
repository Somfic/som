//! The som language server, started by editors as `som lsp`. It speaks the
//! Language Server Protocol over stdin and stdout.

mod convert;
mod docs;
mod handlers;
mod index;
mod lookup;
mod man;
mod origin;
mod references;
mod server;
#[cfg(test)]
mod test_support;
mod text_scan;
mod types;

use server::SomLanguageServer;
use tower_lsp::{LspService, Server};

/// How many messages are handled at once. More than ever wait for an analysis: a change or a
/// cancellation that had to wait for them would come too late to spare any.
const AT_ONCE: usize = 64;

/// Serves one editor session over stdin and stdout, returning when it ends.
pub fn serve() {
    // What a constant prints as it's worked out would go into what's sent to the editor.
    som_driver::hide_printing();
    let runtime = tokio::runtime::Runtime::new().expect("could not start the async runtime");
    runtime.block_on(async {
        let (service, socket) = LspService::new(SomLanguageServer::new);
        Server::new(tokio::io::stdin(), tokio::io::stdout(), socket)
            .concurrency_level(AT_ONCE)
            .serve(service)
            .await;
    });
}
