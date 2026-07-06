use color_eyre::eyre;
use my_axum::{config::setting::Setting, core::db::connection::get_db};
use std::env;

fn main() -> eyre::Result<()> {
    color_eyre::install()?;
    let _ = dotenvy::dotenv();
    let mut args: Vec<_> = env::args_os().collect();

    // Preserve the project's migration commands with Toasty 0.12's standalone CLI.
    if args.get(1).is_some_and(|arg| arg == "migration") {
        args[1] = "migrate".into();
    }
    if args.get(1).is_some_and(|arg| arg == "migrate") {
        match args.get(2).and_then(|arg| arg.to_str()) {
            // Production images have neither Cargo nor the source workspace.
            Some("apply") if args.len() == 3 => {
                return tokio::runtime::Runtime::new()?.block_on(async {
                    let db = get_db(&Setting::new()).await?;
                    let report = toasty::embed_migrations!().apply(&db).await?;
                    tracing::info!(applied = report.applied(), skipped = report.skipped());
                    Ok(())
                });
            }
            Some("generate" | "snapshot")
                if !args
                    .iter()
                    .any(|arg| arg == "--bin" || arg.to_string_lossy().starts_with("--bin=")) =>
            {
                args.extend(["--bin".into(), "my-axum".into()]);
            }
            _ => {}
        }
    }
    toasty_cli::run_from(args).map_err(|err| eyre::eyre!("{err:#}"))
}
