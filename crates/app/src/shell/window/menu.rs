//! The system's menu bar on Windows and the Mac, with the entries, order and shortcuts of today's. On Linux it
//! would take GTK, so there the menu in the window is the only one.

use muda::accelerator::{Accelerator, CMD_OR_CTRL, Code, Modifiers};
use muda::{IsMenuItem, Menu, MenuId, MenuItem, PredefinedMenuItem, Submenu};

use crate::shell::event::MenuAction;

const ACTIONS: [(&str, MenuAction); 22] = [
    ("new", MenuAction::New),
    ("open", MenuAction::Open),
    ("save", MenuAction::Save),
    ("saveas", MenuAction::SaveAs),
    ("sql", MenuAction::ImportSql),
    ("html", MenuAction::ExportHtml),
    ("svg", MenuAction::ExportSvg),
    ("png", MenuAction::ExportPng),
    ("connect", MenuAction::Connect),
    ("close", MenuAction::Close),
    ("quit", MenuAction::Quit),
    ("undo", MenuAction::Undo),
    ("redo", MenuAction::Redo),
    ("cut", MenuAction::Cut),
    ("copy", MenuAction::Copy),
    ("paste", MenuAction::Paste),
    ("tidy", MenuAction::Tidy),
    ("find", MenuAction::Find),
    ("fit", MenuAction::Fit),
    ("fullscreen", MenuAction::Fullscreen),
    ("keys", MenuAction::Shortcuts),
    ("update", MenuAction::CheckForUpdates),
];

/// What an entry of the menu stands for.
pub(super) fn action(id: &MenuId) -> Option<MenuAction> {
    ACTIONS.iter().find(|(name, _)| id.0 == *name).map(|a| a.1)
}

fn item(id: &str, text: &str, keys: Option<(Modifiers, Code)>) -> MenuItem {
    let keys = keys.map(|(m, k)| Accelerator::new(m, k));
    MenuItem::with_id(id, text, true, keys)
}

fn submenu(menu: &Menu, title: &str, items: &[&dyn IsMenuItem]) -> muda::Result<Submenu> {
    let sub = Submenu::with_items(title, true, items)?;
    menu.append(&sub)?;
    Ok(sub)
}

/// The menu bar. Windows only shows the shortcuts, which the app reads for itself. A Mac's menu takes its keys,
/// so the two that are plain typing are left out there.
pub(super) fn build() -> muda::Result<Menu> {
    let mac = cfg!(target_os = "macos");
    let cmd = |code| Some((CMD_OR_CTRL, code));
    let shown = |mods, code| (!mac).then_some((mods, code));
    let line = PredefinedMenuItem::separator;
    let menu = Menu::new();

    if mac {
        let quit = item("quit", "Quit Infinigram", cmd(Code::KeyQ));
        submenu(
            &menu,
            "Infinigram",
            &[
                &PredefinedMenuItem::about(None, None),
                &line(),
                &PredefinedMenuItem::services(None),
                &line(),
                &PredefinedMenuItem::hide(None),
                &PredefinedMenuItem::hide_others(None),
                &PredefinedMenuItem::show_all(None),
                &line(),
                &quit,
            ],
        )?;
    }

    let file = submenu(
        &menu,
        if mac { "File" } else { "&File" },
        &[
            &item("new", "New…", cmd(Code::KeyN)),
            &item("open", "Open…", cmd(Code::KeyO)),
            &line(),
            &item("save", "Save", cmd(Code::KeyS)),
            &item(
                "saveas",
                "Save as…",
                Some((CMD_OR_CTRL | Modifiers::SHIFT, Code::KeyS)),
            ),
            &line(),
            &item("sql", "Import a database schema…", None),
            &item("html", "Export as interactive HTML…", None),
            &item("svg", "Export this view as SVG…", None),
            &item("png", "Export this view as PNG…", None),
            &line(),
            &item("connect", "Connect Claude…", None),
            &line(),
        ],
    )?;
    if mac {
        file.append(&item("close", "Close Window", cmd(Code::KeyW)))?;
    } else if cfg!(windows) {
        file.append(&item("quit", "Exit", None))?;
    }

    submenu(
        &menu,
        if mac { "Edit" } else { "&Edit" },
        &[
            &item("undo", "Undo", cmd(Code::KeyZ)),
            &item(
                "redo",
                "Redo",
                Some((CMD_OR_CTRL | Modifiers::SHIFT, Code::KeyZ)),
            ),
            &line(),
            &item("cut", "Cut", cmd(Code::KeyX)),
            &item("copy", "Copy", cmd(Code::KeyC)),
            &item("paste", "Paste", cmd(Code::KeyV)),
            &line(),
            &item(
                "tidy",
                "Tidy this level",
                shown(Modifiers::SHIFT, Code::KeyT),
            ),
            &item("find", "Find…", cmd(Code::KeyK)),
        ],
    )?;

    let full = if mac {
        Some((Modifiers::META | Modifiers::CONTROL, Code::KeyF))
    } else {
        Some((Modifiers::empty(), Code::F11))
    };
    submenu(
        &menu,
        if mac { "View" } else { "&View" },
        &[
            &item(
                "fit",
                "Fit everything",
                shown(Modifiers::empty(), Code::Digit0),
            ),
            &item("fullscreen", "Toggle Full Screen", full),
        ],
    )?;

    let help = submenu(
        &menu,
        if mac { "Help" } else { "&Help" },
        &[
            &item("keys", "Keyboard shortcuts", None),
            &item("update", "Check for updates", None),
        ],
    )?;
    #[cfg(target_os = "macos")]
    help.set_as_help_menu_for_nsapp();
    let _ = help;
    Ok(menu)
}
