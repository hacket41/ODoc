use agent_core::agent::Agent;
use llm_ollama::client::{OllamaClient, DEFAULT_URL};
use obsidian_store::vault::VaultStore;
use std::io::Read;
use std::sync::Arc;

const USAGE: &str = "Documents a coding session read from standard input.

Usage: app <vault-folder> <model> < session.txt

OLLAMA_URL sets the Ollama address (default http://localhost:11434).";

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [vault, model] = args.as_slice() else {
        eprintln!("{USAGE}");
        std::process::exit(2);
    };

    let mut source = String::new();
    std::io::stdin().read_to_string(&mut source)?;

    let store = Arc::new(VaultStore::new(std::path::absolute(vault)?));
    store.init().await?;
    let url = std::env::var("OLLAMA_URL").unwrap_or_else(|_| DEFAULT_URL.into());
    let agent = Agent::new(Arc::new(OllamaClient::new(url)), store, model);

    for entry in agent.document(&source).await? {
        let verb = if entry.repeated { "updated" } else { "created" };
        println!("{verb}  {}/{}", entry.note.kind.folder(), entry.note.title);
    }
    Ok(())
}
