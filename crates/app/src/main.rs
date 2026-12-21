use agent_core::agent::Agent;
use agent_core::ports::LlmClient;
use engine::provider::{CUSTOM, OLLAMA};
use engine::Settings;
use obsidian_store::vault::VaultStore;
use std::io::Read;
use std::sync::Arc;

const USAGE: &str = "Documents a coding session read from standard input.

Usage: app <vault-folder> <model> < session.txt

Models run on Ollama unless ODOC_PROVIDER names a hosted service: gemini, groq,
openrouter, anthropic, openai or custom. Its key comes from GEMINI_API_KEY,
GROQ_API_KEY, OPENROUTER_API_KEY, ANTHROPIC_API_KEY, OPENAI_API_KEY or
ODOC_API_KEY, and the address for custom from ODOC_API_URL.

OLLAMA_URL sets the Ollama address (default http://localhost:11434).";

fn client() -> anyhow::Result<Arc<dyn LlmClient>> {
    let var = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    let mut settings = Settings { provider: var("ODOC_PROVIDER").or(Some(OLLAMA.into())), ..Settings::default() };
    for (id, name) in [(OLLAMA, "OLLAMA_URL"), (CUSTOM, "ODOC_API_URL")] {
        settings.addresses.extend(var(name).map(|url| (id.to_string(), url)));
    }
    settings.connect()
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [vault, model] = args.as_slice() else {
        eprintln!("{USAGE}");
        std::process::exit(2);
    };

    let client = client()?;
    let mut source = String::new();
    std::io::stdin().read_to_string(&mut source)?;

    let store = Arc::new(VaultStore::new(std::path::absolute(vault)?));
    store.init().await?;
    let agent = Agent::new(client, store, model);

    for entry in agent.document(&source).await? {
        let verb = if entry.repeated { "updated" } else { "created" };
        println!("{verb}  {}/{}", entry.note.kind.folder(), entry.note.title);
    }
    Ok(())
}
