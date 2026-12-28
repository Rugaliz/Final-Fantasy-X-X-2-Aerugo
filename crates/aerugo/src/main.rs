//! Aerugo: a source port of Final Fantasy X and X-2. Needs the player's own copy of the HD Remaster.

// (No console window beside the game on Windows; see aerugo_platform::terminal.)
#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod assets;
mod auto_scale;
mod blend;
mod button_sheet;
mod cli;
mod export;
#[cfg(test)]
mod gameshot;
mod glide;
mod keys;
mod launcher;
mod music_layer;
mod options;
mod phyre;
mod save_manager;
mod savedir;
mod scene;
mod scene_skip;
mod settings;
mod settings_ui;
mod sfx_layer;
mod smooth_ramps;
mod snapshot;
mod stepper;
mod viewer;
mod voice_layer;

use std::process::ExitCode;

use aerugo_gfx::PresentMode;
use aerugo_vfs::GameId;
use clap::Parser;

use crate::cli::Cli;
use crate::launcher::{choose_install, entry_status};
use crate::settings::{SETTINGS_FILE, Settings};

fn main() -> ExitCode {
    let seen = aerugo_platform::terminal::attach();
    let cli = Cli::parse();
    aerugo_platform::set_portable(cli.portable);
    let mut log = env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"));
    if !seen {
        // (Started from the desktop: the log of the last run is kept in the settings' folder.)
        if let Ok(file) = std::fs::File::create(aerugo_platform::user_dir().join("log.txt")) {
            log.target(env_logger::Target::Pipe(Box::new(file)));
        }
    }
    log.init();
    match run(cli) {
        Ok(code) => code,
        Err(e) => {
            log::error!("{e:#}");
            eprintln!("aerugo: {e:#}");
            if !seen {
                aerugo_platform::terminal::show_error("Aerugo", &format!("{e:#}"));
            }
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> anyhow::Result<ExitCode> {
    let user_dir = aerugo_platform::user_dir();
    let settings_path = user_dir.join(SETTINGS_FILE);
    let first_start = !settings_path.exists();
    let settings = Settings::load(&settings_path);
    log::info!("settings: {}", settings_path.display());

    let game = match cli.game.as_deref() {
        Some(name) => match GameId::from_cli_name(name) {
            Some(g) => Some(g),
            None => {
                let names: Vec<&str> = GameId::ALL.iter().map(|g| g.cli_name()).collect();
                eprintln!("unknown game '{name}'; expected one of: {}", names.join(", "));
                return Ok(ExitCode::from(2));
            }
        },
        None => None,
    };

    let install =
        choose_install(cli.game_dir.clone(), settings.game.dir.clone(), aerugo_vfs::install::discover);

    if cli.list_games {
        list_games(install.as_ref().map(|(i, _)| i));
        return Ok(ExitCode::SUCCESS);
    }

    if let Some(words) = &cli.export {
        let Some((install, _)) = &install else {
            anyhow::bail!("no game folder found: name it with --game-dir")
        };
        let mut vfs = aerugo_vfs::Vfs::new();
        vfs.mount_install(install)?;
        let language = aerugo_vfs::Language::from_code(&settings.game.text_language)
            .unwrap_or(aerugo_vfs::Language::English);
        let done = export::run(&vfs, language, words, &cli.to);
        return Ok(if done { ExitCode::SUCCESS } else { ExitCode::FAILURE });
    }

    let mut notice = None;
    if let Some(game) = game {
        let status = entry_status(install.as_ref().map(|(i, _)| i), game);
        notice = Some(format!("{}: {}", game.title(), status.describe()));
    }

    // Command-line options override the stored settings for this run only.
    let mut effective = settings.clone();
    effective.window.fullscreen |= cli.fullscreen;
    effective.graphics.validation |= cli.validation;
    if let Some(hz) = cli.fps_limit {
        effective.graphics.frame_limit = hz;
    }
    if let Some(mode) = &cli.present_mode {
        match PresentMode::from_name(mode) {
            Some(m) => effective.graphics.present_mode = m.name().into(),
            None => log::warn!("unknown present mode '{mode}'; keeping {}", effective.graphics.present_mode),
        }
    }
    if let Some(gpu) = &cli.gpu {
        effective.graphics.gpu = gpu.clone();
    }
    let opts = app::StartOptions {
        first_start,
        settings_path,
        file_settings: settings,
        settings: effective,
        install,
        notice,
        test_scene: cli.test_scene,
        viewer: cli.viewer || (cli.field.is_some() && !cli.new_game && game != Some(GameId::Ffx2)),
        ffx2_field: cli.field.clone().filter(|_| game == Some(GameId::Ffx2) && !cli.viewer),
        field: cli.field,
        new_game: cli.new_game,
        load_steam: cli.load_steam,
    };
    let mut app = app::App::new(opts)?;
    app.run()?;
    Ok(ExitCode::SUCCESS)
}

fn list_games(chosen: Option<&aerugo_vfs::Install>) {
    let found = aerugo_vfs::install::discover();
    if found.is_empty() {
        println!("No install found in Steam libraries.");
    }
    for install in &found {
        println!("Steam install: {}", install.root.display());
    }
    match chosen {
        Some(install) => {
            println!("Using: {}", install.root.display());
            for game in GameId::ALL {
                println!(
                    "  {:<14} {:<34} {}",
                    game.cli_name(),
                    game.title(),
                    entry_status(Some(install), game).describe()
                );
            }
        }
        None => println!("No usable install. Pass --game-dir or set {}.", aerugo_vfs::GAME_DIR_ENV),
    }
}
