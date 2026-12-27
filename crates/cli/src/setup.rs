//! Questions with a list or a field: vault, provider, key and model.

use engine::settings::{parse_path, suggested_vault};
use engine::{keys, Provider, Settings};
use inquire::ui::{Attributes, Color, RenderConfig, StyleSheet, Styled};
use inquire::validator::Validation;
use inquire::{InquireError, Password, PasswordDisplayMode, Select, Text};
use std::path::PathBuf;

pub fn is_cancelled(e: &anyhow::Error) -> bool {
    matches!(e.downcast_ref(), Some(InquireError::OperationCanceled | InquireError::OperationInterrupted))
}

fn look() -> RenderConfig<'static> {
    if !crate::style::colors() {
        return RenderConfig::empty();
    }
    RenderConfig::default_colored()
        .with_prompt_prefix(Styled::new(" "))
        .with_answered_prompt_prefix(Styled::new(" "))
        .with_highlighted_option_prefix(Styled::new(">"))
        .with_selected_option(Some(StyleSheet::new().with_attr(Attributes::BOLD)))
        .with_help_message(StyleSheet::new().with_fg(Color::DarkGrey))
        .with_answer(StyleSheet::new())
}

/// Esc gives none.
pub fn choose(title: &str, options: Vec<String>, current: usize) -> anyhow::Result<Option<usize>> {
    let picked = Select::new(title, options)
        .with_starting_cursor(current)
        .with_page_size(12)
        .with_help_message("Type to filter, Enter to choose, Esc to go back")
        .with_render_config(look())
        .raw_prompt_skippable()?;
    Ok(picked.map(|p| p.index))
}

pub fn ask_vault() -> anyhow::Result<PathBuf> {
    let suggested = suggested_vault().display().to_string();
    let typed = Text::new("Vault folder")
        .with_default(&suggested)
        .with_help_message("A vault you already use works too. Nothing in it is replaced")
        .with_validator(|text: &str| {
            Ok(match parse_path(text) {
                Ok(path) if path.is_file() => Validation::Invalid("That is a file, not a folder".into()),
                Ok(_) => Validation::Valid,
                Err(e) => Validation::Invalid(format!("{e:#}").into()),
            })
        })
        .with_render_config(look())
        .prompt()?;
    parse_path(&typed)
}

pub fn choose_provider(settings: &Settings) -> anyhow::Result<Option<Provider>> {
    let mut all = settings.all_providers();
    let widest = all.iter().map(|p| p.name.chars().count()).max().unwrap_or(0);
    let room = crossterm::terminal::size().map_or(80, |(w, _)| usize::from(w)).saturating_sub(3);
    let names = all.iter().map(|p| {
        let about = p.about.split_inclusive(". ").next().unwrap_or_default().trim_end();
        format!("{:<widest$}  {about}", p.name).chars().take(room).collect::<String>()
    });
    let current = all.iter().position(|p| p.id == settings.provider().id).unwrap_or(0);
    let picked = choose("Provider", names.collect(), current)?;
    Ok(picked.map(|i| all.swap_remove(i)))
}

/// Asks for the address and the key, as far as the provider needs them, and
/// saves both. Leaving a field empty keeps what is there.
pub fn ask_access(settings: &Settings, provider: &Provider) -> anyhow::Result<()> {
    if provider.own_address {
        let now = settings.address(provider);
        let field = Text::new("Server address").with_render_config(look()).with_help_message("Such as http://localhost:8000/v1");
        let typed = if now.is_empty() { field.prompt()? } else { field.with_default(&now).prompt()? };
        let typed = typed.trim().to_string();
        if typed != now {
            Settings::update(|s| drop(s.addresses.insert(provider.id.clone(), typed)))?;
        }
    }
    if provider.takes_key() {
        let has_key = !settings.api_key(provider).is_empty();
        let help = match (has_key, provider.needs_key, provider.key_page.is_empty()) {
            (true, ..) => "Leave empty to keep the key you have".to_string(),
            (false, true, false) => format!("Get a key at {}", provider.key_page),
            (false, true, true) => "This provider needs a key".to_string(),
            (false, false, _) => "Leave empty if the server wants none".to_string(),
        };
        let key = Password::new("API key")
            .without_confirmation()
            .with_display_mode(PasswordDisplayMode::Masked)
            .with_help_message(&help)
            .with_render_config(look())
            .prompt()?;
        if !key.trim().is_empty() {
            keys::save(&provider.id, &key)?;
        }
    }
    Ok(())
}
