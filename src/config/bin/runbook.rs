use std::{
    io::{IsTerminal, Write},
    time::Duration,
};

use clap::{CommandFactory, Parser, Subcommand};
use color_eyre::eyre::eyre;
use console::{Key, Term, style};
use dialoguer::{Confirm, FuzzySelect, Input, theme::ColorfulTheme};
use dotenvy::dotenv;
use my_axum::{
    config::setting::Setting,
    core::runbook::{self, RunbookArg, RunbookArgKind, RunbookMetadata},
};
use toasty::Db;

const SEARCH_DEBOUNCE: Duration = Duration::from_millis(250);
const SEARCH_LIMIT: u64 = 10;

#[derive(Debug, Parser)]
#[command(
    name = "runbook",
    about = "Run operational scripts against the application (launches interactive menu with no subcommand)"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// List all available runbooks.
    List,
    /// Run a single runbook (prompts interactively when required arguments are omitted in a terminal).
    Run {
        name: String,
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
}

#[tokio::main]
async fn main() -> color_eyre::Result<()> {
    color_eyre::install()?;

    let _ = dotenv();
    let setting = Setting::new();
    let cli = Cli::parse();

    match cli.command {
        None => run_interactive(&setting).await,
        Some(Commands::List) => {
            println!("Available runbooks:");
            for runbook in runbook::list() {
                println!("  {} - {}", runbook.name, runbook.description);
                println!("    {}", runbook.usage);
            }
            Ok(())
        }
        Some(Commands::Run { name, args }) => {
            if args.is_empty()
                && std::io::stdin().is_terminal()
                && std::io::stdout().is_terminal()
                && let Some(selected) = runbook::list().into_iter().find(|r| r.name == name)
                && selected.args.iter().any(|arg| arg.required)
            {
                let theme = ColorfulTheme::default();
                let mut cached_db = None;
                return run_selected(&setting, &mut cached_db, &theme, selected, false).await;
            }
            let result = runbook::run(&setting, &name, &args)
                .await
                .map_err(|err| eyre!("{err}"))?;
            println!("{}", result.message);
            Ok(())
        }
    }
}

fn ensure_terminal() -> color_eyre::Result<()> {
    if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        Cli::command().print_help()?;
        println!();
        return Err(eyre!(
            "Interactive mode requires a terminal. Pass `list` or `run <name>`."
        ));
    }
    Ok(())
}

async fn run_interactive(setting: &Setting) -> color_eyre::Result<()> {
    ensure_terminal()?;

    let theme = ColorfulTheme::default();
    let runbooks = runbook::list();
    let width = runbooks.iter().map(|r| r.name.len()).max().unwrap_or(0);
    let mut items: Vec<String> = runbooks
        .iter()
        .map(|r| format!("{:<width$}  {}", r.name, r.description))
        .collect();
    items.push("Exit".to_string());
    let mut cached_db = None;

    loop {
        let selection = FuzzySelect::with_theme(&theme)
            .with_prompt("Select a runbook")
            .items(&items)
            .default(0)
            .max_length(15)
            .interact_opt()?;

        let Some(index) = selection else {
            break;
        };
        if index >= runbooks.len() {
            break;
        }

        let selected = runbooks[index];
        run_selected(setting, &mut cached_db, &theme, selected, true).await?;
    }

    Ok(())
}

async fn run_selected(
    setting: &Setting,
    cached_db: &mut Option<Db>,
    theme: &ColorfulTheme,
    selected: RunbookMetadata,
    in_menu: bool,
) -> color_eyre::Result<()> {
    let mut args = Vec::new();
    for arg in selected.args {
        let Some(value) = prompt_arg(setting, cached_db, theme, *arg).await? else {
            println!("Cancelled.\n");
            return Ok(());
        };
        if !value.is_empty() {
            args.push(arg.flag.to_string());
            args.push(value);
        }
    }

    if selected.dangerous {
        let confirmed = Confirm::with_theme(theme)
            .with_prompt(format!(
                "'{}' modifies or deletes existing data. Continue?",
                selected.name
            ))
            .default(false)
            .interact()?;
        if !confirmed {
            println!("Cancelled.\n");
            return Ok(());
        }
    }

    let db = match get_or_connect_db(setting, cached_db).await {
        Ok(db) => db,
        Err(err) if in_menu => {
            eprintln!("{}\n", style(format!("Error: {err}")).red());
            return Ok(());
        }
        Err(err) => return Err(eyre!("{err}")),
    };

    match runbook::run_with_db(setting, db, selected.name, &args).await {
        Ok(result) => {
            if result.message.is_empty() {
                println!("Done.\n");
            } else {
                println!("{}\n", result.message);
            }
        }
        Err(err) if in_menu => {
            eprintln!("{}\n", style(format!("Error: {err}")).red());
        }
        Err(err) => return Err(eyre!("{err}")),
    }

    Ok(())
}

async fn get_or_connect_db(
    setting: &Setting,
    cached_db: &mut Option<Db>,
) -> Result<Db, runbook::RunbookError> {
    if let Some(db) = cached_db {
        return Ok(db.clone());
    }
    let db = runbook::connect_db(setting).await?;
    *cached_db = Some(db.clone());
    Ok(db)
}

async fn prompt_arg(
    setting: &Setting,
    cached_db: &mut Option<Db>,
    theme: &ColorfulTheme,
    arg: RunbookArg,
) -> color_eyre::Result<Option<String>> {
    match arg.kind {
        RunbookArgKind::Text => Ok(Some(prompt_text(theme, arg)?)),
        RunbookArgKind::Secret => {
            let label = format_prompt_label(arg);
            prompt_secret(&label, arg.required)
        }
        RunbookArgKind::ExistingUserEmail => {
            prompt_user_email(setting, cached_db, theme, arg, false).await
        }
        RunbookArgKind::UserEmail => prompt_user_email(setting, cached_db, theme, arg, true).await,
    }
}

fn format_prompt_label(arg: RunbookArg) -> String {
    match arg.placeholder {
        Some(placeholder) => format!("{} (e.g. {})", arg.label, placeholder),
        None => arg.label.to_string(),
    }
}

fn prompt_text(theme: &ColorfulTheme, arg: RunbookArg) -> color_eyre::Result<String> {
    let mut prompt = Input::<String>::with_theme(theme)
        .with_prompt(format_prompt_label(arg))
        .allow_empty(!arg.required);
    if let Some(default) = arg.default {
        prompt = prompt.default(default.to_string());
    }
    if arg.required {
        prompt = prompt.validate_with(|input: &String| {
            if input.trim().is_empty() {
                Err("This value is required")
            } else {
                Ok(())
            }
        });
    }
    Ok(prompt.interact_text()?.trim().to_string())
}

struct SearchView<'a> {
    label: &'a str,
    hint: &'a str,
    query: &'a str,
    suggestions: &'a [(String, String)],
    total: usize,
    selected: Option<usize>,
    loading: bool,
    status_note: Option<&'a str>,
    show_empty_hint: bool,
}

fn render_search(term: &mut Term, view: &SearchView<'_>) -> std::io::Result<()> {
    write!(term, "\r")?;
    term.clear_to_end_of_screen()?;

    let mut lines_below = 0usize;
    if let Some(note) = view.status_note {
        write!(term, "\n  {}", style(note).red())?;
        lines_below += 1;
    } else if view.loading && view.suggestions.is_empty() {
        if view.show_empty_hint {
            write!(term, "\n  {}", style("Searching...").dim())?;
            lines_below += 1;
        }
    } else if !view.suggestions.is_empty() {
        let width = view
            .suggestions
            .iter()
            .map(|(email, _)| email.len())
            .max()
            .unwrap_or(0);
        for (idx, (email, role)) in view.suggestions.iter().enumerate() {
            if view.selected == Some(idx) {
                write!(
                    term,
                    "\n{} {}",
                    style("›").cyan().bold(),
                    style(format!("{email:<width$}  [{role}]")).cyan()
                )?;
            } else {
                write!(
                    term,
                    "\n  {}  {}",
                    format_args!("{email:<width$}"),
                    style(format!("[{role}]")).dim()
                )?;
            }
            lines_below += 1;
        }
        if view.total > view.suggestions.len() {
            write!(
                term,
                "\n  {}",
                style(format!(
                    "... and {} more (keep typing to narrow)",
                    view.total - view.suggestions.len()
                ))
                .dim()
            )?;
            lines_below += 1;
        }
    } else if view.show_empty_hint {
        let empty_msg = if view.query.trim().is_empty() {
            "Type to search users..."
        } else {
            "No matching users"
        };
        write!(term, "\n  {}", style(empty_msg).dim())?;
        lines_below += 1;
    }

    if lines_below > 0 {
        term.move_cursor_up(lines_below)?;
    }
    write!(term, "\r")?;
    term.clear_line()?;
    write!(
        term,
        "{} {} {} {}",
        style("?").yellow().bold(),
        style(view.label).bold(),
        style(view.hint).dim(),
        view.query
    )?;
    term.flush()
}

struct UserSearchPage {
    db: Db,
    users: Vec<(String, String)>,
    total: usize,
}

struct UserSearchMessage {
    generation: u64,
    result: Result<UserSearchPage, String>,
}

fn finish_search(term: &mut Term, label: &str, chosen: Option<&str>) -> std::io::Result<()> {
    write!(term, "\r")?;
    term.clear_to_end_of_screen()?;
    if let Some(email) = chosen {
        writeln!(
            term,
            "{} {} {} {}",
            style("✔").green().bold(),
            style(label).bold(),
            style("·").dim(),
            style(email).green()
        )?;
    }
    term.flush()
}

async fn prompt_user_email(
    setting: &Setting,
    cached_db: &mut Option<Db>,
    _theme: &ColorfulTheme,
    arg: RunbookArg,
    allow_new: bool,
) -> color_eyre::Result<Option<String>> {
    let mut term = Term::stderr();
    let hint = match (allow_new, arg.default) {
        (true, Some(default)) => format!("(default: {default}) ›"),
        _ => "›".to_string(),
    };

    let mut query = String::new();
    let mut suggestions: Vec<(String, String)> = Vec::new();
    let mut total = 0usize;
    let mut selected: Option<usize> = None;
    let mut loading = false;
    let mut status_note: Option<String> = None;
    let mut search_generation = 0u64;

    render_search(
        &mut term,
        &SearchView {
            label: arg.label,
            hint: &hint,
            query: &query,
            suggestions: &suggestions,
            total,
            selected,
            loading,
            status_note: status_note.as_deref(),
            show_empty_hint: !allow_new,
        },
    )?;

    let mut debounce_active = false;
    let debounce_sleep = tokio::time::sleep(SEARCH_DEBOUNCE);
    tokio::pin!(debounce_sleep);

    let (search_tx, mut search_rx) = tokio::sync::mpsc::unbounded_channel::<UserSearchMessage>();

    let mut key_fut = Box::pin(tokio::task::spawn_blocking({
        let term = term.clone();
        move || term.read_key()
    }));

    loop {
        tokio::select! {
            key_res = &mut key_fut => {
                let key = key_res??;
                status_note = None;

                match key {
                    Key::Escape => {
                        finish_search(&mut term, arg.label, None)?;
                        return Ok(None);
                    }
                    Key::Enter => {
                        if let Some(idx) = selected
                            && let Some((email, _)) = suggestions.get(idx)
                        {
                            let chosen = email.clone();
                            finish_search(&mut term, arg.label, Some(&chosen))?;
                            return Ok(Some(chosen));
                        }
                        let trimmed = query.trim();
                        if allow_new {
                            if trimmed.is_empty() {
                                if let Some(default) = arg.default {
                                    finish_search(&mut term, arg.label, Some(default))?;
                                    return Ok(Some(default.to_string()));
                                }
                                status_note = Some("Enter an email address".to_string());
                            } else if my_axum::service::user_service::validate_email_format(
                                trimmed, "en",
                            )
                            .is_err()
                            {
                                status_note = Some("Enter a valid email address".to_string());
                            } else {
                                let chosen = trimmed.to_string();
                                finish_search(&mut term, arg.label, Some(&chosen))?;
                                return Ok(Some(chosen));
                            }
                        } else if !trimmed.is_empty() {
                            if let Some((email, _)) = suggestions
                                .iter()
                                .find(|(email, _)| email.eq_ignore_ascii_case(trimmed))
                            {
                                let chosen = email.clone();
                                finish_search(&mut term, arg.label, Some(&chosen))?;
                                return Ok(Some(chosen));
                            }
                            if suggestions.len() == 1 && !debounce_active && !loading {
                                let chosen = suggestions[0].0.clone();
                                finish_search(&mut term, arg.label, Some(&chosen))?;
                                return Ok(Some(chosen));
                            }
                            match get_or_connect_db(setting, cached_db).await {
                                Ok(db) => {
                                    match runbook::search_users_with_db(db, trimmed, SEARCH_LIMIT).await {
                                        Ok((found, found_total)) => {
                                            if let Some((email, _)) = found
                                                .iter()
                                                .find(|(email, _)| email.eq_ignore_ascii_case(trimmed))
                                            {
                                                let chosen = email.clone();
                                                finish_search(&mut term, arg.label, Some(&chosen))?;
                                                return Ok(Some(chosen));
                                            }
                                            if found.len() == 1 {
                                                let chosen = found[0].0.clone();
                                                finish_search(&mut term, arg.label, Some(&chosen))?;
                                                return Ok(Some(chosen));
                                            }
                                            suggestions = found;
                                            total = found_total;
                                            debounce_active = false;
                                            loading = false;
                                            selected = if suggestions.is_empty() { None } else { Some(0) };
                                            if suggestions.is_empty() {
                                                status_note = Some("No matching users found".to_string());
                                            }
                                        }
                                        Err(err) => {
                                            status_note = Some(format!("Search failed: {err}"));
                                        }
                                    }
                                }
                                Err(err) => {
                                    status_note = Some(format!("Database error: {err}"));
                                }
                            }
                        } else if !suggestions.is_empty() {
                            selected = Some(0);
                        } else {
                            debounce_active = false;
                            loading = true;
                            search_generation += 1;
                            spawn_user_search(
                                setting.clone(),
                                cached_db.clone(),
                                String::new(),
                                search_generation,
                                search_tx.clone(),
                            );
                        }
                    }
                    Key::ArrowDown => {
                        if !suggestions.is_empty() {
                            selected = Some(match selected {
                                None => 0,
                                Some(idx) => (idx + 1) % suggestions.len(),
                            });
                        } else if !loading && !debounce_active {
                            loading = true;
                            search_generation += 1;
                            spawn_user_search(
                                setting.clone(),
                                cached_db.clone(),
                                query.clone(),
                                search_generation,
                                search_tx.clone(),
                            );
                        }
                    }
                    Key::ArrowUp => {
                        if !suggestions.is_empty() {
                            selected = match selected {
                                None => Some(suggestions.len() - 1),
                                Some(0) if allow_new => None,
                                Some(0) => Some(suggestions.len() - 1),
                                Some(idx) => Some(idx - 1),
                            };
                        }
                    }
                    Key::Tab => {
                        if let Some(idx) = selected
                            && let Some((email, _)) = suggestions.get(idx)
                        {
                            query = email.clone();
                            selected = None;
                        } else if let Some((email, _)) = suggestions.first() {
                            query = email.clone();
                            selected = Some(0);
                        }
                    }
                    Key::Backspace => {
                        if query.pop().is_some() {
                            selected = None;
                            if query.trim().is_empty() {
                                debounce_active = false;
                                loading = false;
                                search_generation += 1;
                                suggestions.clear();
                                total = 0;
                            } else {
                                debounce_active = true;
                                debounce_sleep
                                    .as_mut()
                                    .reset(tokio::time::Instant::now() + SEARCH_DEBOUNCE);
                            }
                        }
                    }
                    Key::Char(ch) if !ch.is_control() => {
                        query.push(ch);
                        selected = None;
                        debounce_active = true;
                        debounce_sleep
                            .as_mut()
                            .reset(tokio::time::Instant::now() + SEARCH_DEBOUNCE);
                    }
                    _ => {}
                }

                render_search(
                    &mut term,
                    &SearchView {
                        label: arg.label,
                        hint: &hint,
                        query: &query,
                        suggestions: &suggestions,
                        total,
                        selected,
                        loading,
                        status_note: status_note.as_deref(),
                        show_empty_hint: !allow_new,
                    },
                )?;

                key_fut = Box::pin(tokio::task::spawn_blocking({
                    let term = term.clone();
                    move || term.read_key()
                }));
            }
            () = &mut debounce_sleep, if debounce_active => {
                debounce_active = false;
                loading = true;
                search_generation += 1;
                spawn_user_search(
                    setting.clone(),
                    cached_db.clone(),
                    query.clone(),
                    search_generation,
                    search_tx.clone(),
                );

                render_search(
                    &mut term,
                    &SearchView {
                        label: arg.label,
                        hint: &hint,
                        query: &query,
                        suggestions: &suggestions,
                        total,
                        selected,
                        loading,
                        status_note: status_note.as_deref(),
                        show_empty_hint: !allow_new,
                    },
                )?;
            }
            Some(msg) = search_rx.recv() => {
                if msg.generation != search_generation {
                    if let Ok(page) = msg.result && cached_db.is_none() {
                        *cached_db = Some(page.db);
                    }
                    continue;
                }
                loading = false;
                match msg.result {
                    Ok(page) => {
                        if cached_db.is_none() {
                            *cached_db = Some(page.db);
                        }
                        suggestions = page.users;
                        total = page.total;
                        selected = if !allow_new && !suggestions.is_empty() {
                            Some(0)
                        } else {
                            None
                        };
                    }
                    Err(err) => {
                        status_note = Some(format!("Search failed: {err}"));
                    }
                }
                render_search(
                    &mut term,
                    &SearchView {
                        label: arg.label,
                        hint: &hint,
                        query: &query,
                        suggestions: &suggestions,
                        total,
                        selected,
                        loading,
                        status_note: status_note.as_deref(),
                        show_empty_hint: !allow_new,
                    },
                )?;
            }
        }
    }
}

fn spawn_user_search(
    setting: Setting,
    cached_db: Option<Db>,
    query: String,
    generation: u64,
    tx: tokio::sync::mpsc::UnboundedSender<UserSearchMessage>,
) {
    tokio::spawn(async move {
        let db = match cached_db {
            Some(db) => db,
            None => match runbook::connect_db(&setting).await {
                Ok(db) => db,
                Err(err) => {
                    let _ = tx.send(UserSearchMessage {
                        generation,
                        result: Err(err.to_string()),
                    });
                    return;
                }
            },
        };
        let result = runbook::search_users_with_db(db.clone(), &query, SEARCH_LIMIT)
            .await
            .map(|(users, total)| UserSearchPage { db, users, total })
            .map_err(|e| e.to_string());
        let _ = tx.send(UserSearchMessage { generation, result });
    });
}

fn prompt_secret(label: &str, required: bool) -> color_eyre::Result<Option<String>> {
    let mut term = Term::stderr();
    loop {
        let Some(value) = read_masked_password(&mut term, label)? else {
            return Ok(None);
        };
        if value.is_empty() {
            if required {
                eprintln!("{}", style("Password is required").red());
                continue;
            }
            return Ok(Some(value));
        }
        if let Err(err) = my_axum::util::auth::password::validate_password_strength(&value) {
            eprintln!("{}", style(err).red());
            continue;
        }
        let Some(confirm) = read_masked_password(&mut term, "Confirm password")? else {
            return Ok(None);
        };
        if value == confirm {
            return Ok(Some(value));
        }
        eprintln!("{}", style("Passwords do not match").red());
    }
}

fn read_masked_password(term: &mut Term, label: &str) -> std::io::Result<Option<String>> {
    let mut value = String::new();
    render_masked_password(term, label, 0)?;

    loop {
        match term.read_key()? {
            Key::Enter => {
                let mask = "*".repeat(value.chars().count());
                write!(term, "\r")?;
                term.clear_line()?;
                writeln!(
                    term,
                    "{} {} {} {}",
                    style("✔").green().bold(),
                    style(label).bold(),
                    style("·").dim(),
                    style(mask).green()
                )?;
                term.flush()?;
                return Ok(Some(value));
            }
            Key::Escape => {
                write!(term, "\r")?;
                term.clear_line()?;
                term.flush()?;
                return Ok(None);
            }
            Key::Backspace => {
                if value.pop().is_some() {
                    render_masked_password(term, label, value.chars().count())?;
                }
            }
            Key::Char(ch) if !ch.is_control() => {
                value.push(ch);
                write!(term, "*")?;
                term.flush()?;
            }
            _ => {}
        }
    }
}

fn render_masked_password(term: &mut Term, label: &str, count: usize) -> std::io::Result<()> {
    write!(term, "\r")?;
    term.clear_line()?;
    write!(
        term,
        "{} {} {} {}",
        style("?").yellow().bold(),
        style(label).bold(),
        style("›").dim(),
        "*".repeat(count)
    )?;
    term.flush()
}
