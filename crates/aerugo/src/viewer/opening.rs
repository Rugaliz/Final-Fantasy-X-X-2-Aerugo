//! The opening screen at boot (initscene: PhyreScene::beginRenderOpeningScreen, then renderOpeningScreen until
//! the movie calls Finish): the sim's [`OpeningView`] with its words from the game's LocKit; and the pause screen's
//! movie, made at boot too.

use std::sync::Arc;

use aerugo_sim::flash::Movie;
use aerugo_sim::flash::opening::{OpeningView, PATH};
use aerugo_vfs::Language;
use aerugo_vfs::Vfs;

/// The notice's line: Loc_Texture_Saveload_Attention_Before_Game (InitIggyHelper's one name).
const NOTICE_LINE: usize = 0x1f9;

/// The movie at its first frame, the notice in the language's words.
pub fn start(vfs: &Vfs, lang: Language) -> Option<OpeningView> {
    let swf = match vfs
        .read(PATH)
        .map_err(|e| e.to_string())
        .and_then(|d| aerugo_formats::swf::Swf::parse(&d).map_err(|e| e.to_string()))
    {
        Ok(s) => s,
        Err(e) => {
            log::error!("GAP: the opening screen's movie {PATH} did not read: {e}");
            return None;
        }
    };
    let movie: Arc<Movie> = Movie::new(PATH, swf);
    let lines = aerugo_sim::main_menu::tables::lockit(vfs, lang);
    let notice = match lines.get(NOTICE_LINE) {
        Some(l) => aerugo_sim::flash::line_breaks(&String::from_utf8_lossy(l)),
        None => {
            log::error!("GAP: LocKit line {NOTICE_LINE:#x} (the opening's autosave notice) is missing");
            String::new()
        }
    };
    let language_type = aerugo_sim::field::language_type(lang).unwrap_or(0);
    log::info!("the opening screen starts");
    Some(OpeningView::new(movie, notice, language_type))
}

/// The pause screen's movie as the game makes it at boot (FFIggyPauseMenu, hidden until a pause shows it).
pub fn pause_screen(vfs: &Vfs) -> Option<aerugo_sim::flash::pause::PauseView> {
    use aerugo_sim::flash::pause::{PATH, PauseView};
    let swf = match vfs
        .read(PATH)
        .map_err(|e| e.to_string())
        .and_then(|d| aerugo_formats::swf::Swf::parse(&d).map_err(|e| e.to_string()))
    {
        Ok(s) => s,
        Err(e) => {
            log::error!("GAP: the pause screen's movie {PATH} did not read: {e}");
            return None;
        }
    };
    Some(PauseView::new(Movie::new(PATH, swf)))
}

/// The autosave prompt's movie (PhyreScene::showAutoSavingPrompt makes the prompt from it at each autosave).
pub fn autosave_movie(vfs: &Vfs) -> Option<Arc<Movie>> {
    use aerugo_sim::flash::autosave::{PATH, SCREEN_SHARE};
    match vfs
        .read(PATH)
        .map_err(|e| e.to_string())
        .and_then(|d| aerugo_formats::swf::Swf::parse(&d).map_err(|e| e.to_string()))
    {
        Ok(swf) => Some(Movie::placed(PATH, swf, SCREEN_SHARE)),
        Err(e) => {
            log::error!("GAP: the autosave prompt's movie {PATH} did not read: {e}");
            None
        }
    }
}

/// The Esc menu as the game makes it at boot (FFEscMenu: its movie, its pages' texts from the LocKit).
pub fn esc_menu(
    vfs: &Vfs,
    lang: Language,
    bindings: Vec<i32>,
    pages: aerugo_sim::escmenu::EscPages,
) -> Option<aerugo_sim::escmenu::EscMenu> {
    use aerugo_sim::flash::escmenu::PATH;
    let swf = match vfs
        .read(PATH)
        .map_err(|e| e.to_string())
        .and_then(|d| aerugo_formats::swf::Swf::parse(&d).map_err(|e| e.to_string()))
    {
        Ok(s) => s,
        Err(e) => {
            log::error!("GAP: the Esc menu's movie {PATH} did not read: {e}");
            return None;
        }
    };
    let lockit = aerugo_sim::main_menu::tables::lockit(vfs, lang)
        .iter()
        .map(|l| String::from_utf8_lossy(l).into_owned())
        .collect();
    let language_type = aerugo_sim::field::language_type(lang).unwrap_or(0);
    let menu =
        aerugo_sim::escmenu::EscMenu::new(Movie::new(PATH, swf), language_type, lockit, bindings, pages);
    if menu.is_none() {
        log::error!("GAP: the Esc menu's movie has no screen");
    }
    menu
}
