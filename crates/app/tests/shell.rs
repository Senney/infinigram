//! The whole app on a pretend system: what the TypeScript app's `test/desktop.mjs` checks with the real one, and the parts of
//! `test/ui.mjs` that go through the window, files and updates.

mod shell_support;

use std::time::{Duration, SystemTime};
use std::{fs, mem};

use infinigram_app::shell::{About, Clip, Event, MenuAction, Picture, Purpose, page};
use infinigram_draw::Pt;
use infinigram_editor::{Command, Key, Mods, Tool, Wheel};
use shell_support::{Folder, Run};

/// A first start shows the sample behind the start window.
fn sample(dir: &Folder) -> Run {
    let mut run = Run::start(dir);
    run.click("Sample shop Explore a finished example");
    run
}

#[test]
fn a_first_start_offers_the_sample_and_nothing_is_unsaved() {
    let dir = Folder::new();
    let mut run = Run::start(&dir);
    assert!(run.app.ui().in_dialog(), "{:?}", run.names());
    assert_eq!(run.name(), "Online shop");
    assert!(!run.app.files().document().is_dirty());
    let title = run.app.files().document().title();
    assert_eq!(run.host().title, title);
    // Nothing moves, so nothing is drawn.
    run.wait(10_000.0);
    assert!(!run.app.needs_frame());
    assert_eq!(run.app.next_wake(), None);
}

#[test]
fn a_system_with_no_file_window_is_told_so() {
    let dir = Folder::new();
    let mut run = sample(&dir);
    run.ctrl('s');
    run.choose(None);
    run.tell(Event::NoFileWindow);
    run.settle();
    assert!(
        run.names()
            .iter()
            .any(|n| n.starts_with("No file window could be opened.")),
        "{:?}",
        run.names()
    );
}

#[test]
fn saves_to_disk_and_shows_unsaved_changes_in_the_title() {
    let dir = Folder::new();
    let file = dir.join("shop.izd");
    let mut run = sample(&dir);
    assert!(!run.app.ui().in_dialog());
    run.rename("Orders two");
    run.save_to(&file);
    assert_eq!(shell_support::name_in(&file), "Orders two");
    assert!(
        run.host().title.starts_with("shop.izd"),
        "{}",
        run.host().title
    );
    assert!(run.has("Saved shop.izd"), "{:?}", run.names());

    run.rename("Orders three");
    assert!(
        run.host().title.starts_with("• shop"),
        "{}",
        run.host().title
    );
    // Saving again needs no window.
    run.ctrl('s');
    run.until("saved", |r| !r.app.files().document().is_dirty());
    assert_eq!(
        run.host().asked,
        [] as [infinigram_app::shell::FileDialog; 0]
    );
    assert_eq!(shell_support::name_in(&file), "Orders three");
}

#[test]
fn asks_about_unsaved_work_before_opening_another() {
    let dir = Folder::new();
    let file = dir.join("shop.izd");
    let mut run = sample(&dir);
    run.rename("Saved");
    run.save_to(&file);
    run.rename("Not saved");

    run.ctrl('o');
    assert!(run.app.ui().in_dialog());
    assert!(run.host().asked.is_empty(), "asked for a file first");
    run.click("Cancel");
    assert!(!run.app.ui().in_dialog());
    assert_eq!(run.name(), "Not saved");

    run.ctrl('o');
    run.click("Don't save");
    let asked = run.choose(Some(&file));
    assert_eq!(asked.purpose, Purpose::Open);
    assert_eq!(asked.filters[0].1, ["izd", "json"]);
    assert_eq!(run.name(), "Saved");
    assert!(run.has("Opened shop.izd"));
}

#[test]
fn exports_svg_png_and_a_web_page() {
    let dir = Folder::new();
    let mut run = sample(&dir);
    run.rename("Orders two");

    for (action, ending, starts) in [
        (MenuAction::ExportSvg, "svg", &b"<svg"[..]),
        (MenuAction::ExportPng, "png", &b"\x89PNG"[..]),
        (MenuAction::ExportHtml, "html", &b"<!doctype html>"[..]),
    ] {
        if ending == "html" && page::PARTS.is_none() {
            continue;
        }
        let to = dir.join(&format!("out.{ending}"));
        run.tell(Event::Menu(action));
        let asked = run.choose(Some(&to));
        assert_eq!(asked.purpose, Purpose::Export);
        assert_eq!(asked.filters[0].1, [ending]);
        assert_eq!(
            asked.start.as_deref().and_then(|p| p.to_str()),
            Some(format!("Orders two.{ending}").as_str())
        );
        run.until("written", |r| r.has(&format!("Saved out.{ending}")));
        let data = fs::read(&to).expect("the export was written");
        assert!(
            data.starts_with(starts),
            "{ending}: {:?}",
            String::from_utf8_lossy(&data[..data.len().min(120)])
        );
        if ending != "png" {
            let text = String::from_utf8(data).expect("an SVG or a page is text");
            // The page holds the whole diagram with its name; the drawing what is on screen.
            let drawn = if ending == "svg" {
                "Orders service"
            } else {
                "Orders two"
            };
            assert!(text.contains("font-face"), "{ending} has no fonts");
            assert!(text.contains(drawn), "{ending} lacks {drawn}");
        }
    }
    // Exporting is not saving.
    assert!(run.app.files().document().path().is_none());
}

#[test]
fn a_build_without_the_page_says_so() {
    let dir = Folder::new();
    let mut config = shell_support::config(&dir);
    config.page = None;
    let mut run = Run::with(config);
    run.click("Sample shop Explore a finished example");
    run.tell(Event::Menu(MenuAction::ExportHtml));
    assert_eq!(
        run.host().asked,
        [] as [infinigram_app::shell::FileDialog; 0]
    );
    assert!(
        run.has("built without the parts of a web page"),
        "{:?}",
        run.names()
    );
}

#[test]
fn unsaved_work_survives_a_crash_and_still_belongs_to_its_file() {
    let dir = Folder::new();
    let file = dir.join("shop.izd");
    let mut run = sample(&dir);
    run.rename("Saved once");
    run.save_to(&file);
    run.rename("Never saved");
    run.wait(1200.0);
    // Both are written on another thread: the copy, and the note that it has unsaved changes.
    run.until("the recovery copy", |_| {
        let has =
            |file, what| fs::read_to_string(dir.join(file)).is_ok_and(|t: String| t.contains(what));
        has("data/draft.json", "Never saved") && has("data/session.json", "\"dirty\":true")
    });
    // Gone without a word.
    mem::forget(run);

    let mut run = Run::start(&dir);
    assert_eq!(run.name(), "Never saved");
    assert!(
        run.host().title.starts_with("• shop.izd"),
        "{}",
        run.host().title
    );
    assert!(!run.app.ui().in_dialog());
    run.ctrl('s');
    run.until("saved", |r| !r.app.files().document().is_dirty());
    assert_eq!(shell_support::name_in(&file), "Never saved");
}

#[test]
fn a_fault_keeps_the_work_at_once() {
    let dir = Folder::new();
    let mut run = sample(&dir);
    run.rename("About to fail");
    // Sooner than the recovery copy is due.
    run.app.keep_after_crash();
    drop(run);
    let run = Run::start(&dir);
    assert_eq!(run.name(), "About to fail");
    assert!(run.app.files().document().is_dirty());
}

#[test]
fn warns_before_replacing_what_another_program_changed() {
    let dir = Folder::new();
    let file = dir.join("shop.izd");
    let mut run = sample(&dir);
    run.rename("First");
    run.save_to(&file);
    run.rename("Mine");
    shell_support::write_diagram(&file, "Theirs");
    let later = SystemTime::now() + Duration::from_secs(5);
    fs::File::options()
        .write(true)
        .open(&file)
        .expect("the file that was saved opens")
        .set_modified(later)
        .expect("the file takes another time");

    run.ctrl('s');
    let asked = run.host().questions.pop().expect("a question was asked");
    assert_eq!(asked.about, About::ChangedElsewhere);
    assert_eq!(asked.buttons, ["Replace", "Save a copy…", "Cancel"]);
    assert_eq!((asked.default, asked.cancel), (1, 2));
    run.tell(Event::Answered(About::ChangedElsewhere, Some(2)));
    assert_eq!(shell_support::name_in(&file), "Theirs");
    assert!(run.app.files().document().is_dirty());

    run.ctrl('s');
    run.host().questions.pop().expect("a question was asked");
    run.tell(Event::Answered(About::ChangedElsewhere, Some(0)));
    run.until("replaced", |r| !r.app.files().document().is_dirty());
    assert_eq!(shell_support::name_in(&file), "Mine");

    // Without a box to ask in, only the save window can replace it.
    run.rename("Mine again");
    shell_support::write_diagram(&file, "Theirs again");
    let later = SystemTime::now() + Duration::from_secs(10);
    fs::File::options()
        .write(true)
        .open(&file)
        .expect("the file that was saved opens")
        .set_modified(later)
        .expect("the file takes another time");
    run.ctrl('s');
    run.host().questions.pop().expect("a question was asked");
    run.tell(Event::Answered(About::ChangedElsewhere, None));
    assert_eq!(shell_support::name_in(&file), "Theirs again");
    assert_eq!(run.choose(None).purpose, Purpose::Save);
    assert!(run.app.files().document().is_dirty());
}

#[test]
fn a_file_named_at_the_start_opens_and_recent_files_are_listed() {
    let dir = Folder::new();
    let file = dir.join("shop.izd");
    let other = dir.join("other file.izd");
    let mut run = sample(&dir);
    run.rename("Mine");
    run.save_to(&file);
    run.tell(Event::CloseRequested);
    assert_eq!(run.host().quit, 1);
    drop(run);

    shell_support::write_diagram(&other, "From the desktop");
    let mut config = shell_support::config(&dir);
    config.open = Some(other);
    let mut run = Run::with(config);
    assert_eq!(run.name(), "From the desktop");
    assert!(run.host().title.starts_with("other file.izd"));
    let names: Vec<&str> = run
        .app
        .facts()
        .recent
        .iter()
        .map(|r| r.name.as_str())
        .collect();
    assert_eq!(names, ["other file.izd", "shop.izd"]);

    // A second start hands its file over.
    run.tell(Event::Second(vec![file.clone()]));
    assert_eq!(run.host().focused, 1);
    assert_eq!(run.name(), "Mine");

    // A bad file is refused and the work is kept.
    let bad = dir.join("bad.izd");
    fs::write(&bad, "{\"nope\":1}").expect("the bad file can be written");
    run.ctrl('o');
    run.choose(Some(&bad));
    assert_eq!(run.name(), "Mine");
    assert!(run.has("not a diagram file"), "{:?}", run.names());
}

#[test]
fn a_file_dropped_on_the_window_opens_as_a_copy() {
    let dir = Folder::new();
    let file = dir.join("shop.izd");
    shell_support::write_diagram(&file, "Dropped");
    let mut run = sample(&dir);
    run.tell(Event::Dropped {
        paths: vec![file],
        at: Pt { x: 600.0, y: 400.0 },
    });
    assert_eq!(run.name(), "Dropped");
    assert!(run.app.files().document().path().is_none());
}

#[test]
fn closing_asks_about_unsaved_work_in_the_systems_box() {
    let dir = Folder::new();
    let file = dir.join("shop.izd");
    let mut run = sample(&dir);
    run.rename("Kept");
    run.save_to(&file);
    run.rename("Unsaved");

    run.tell(Event::CloseRequested);
    let asked = run.host().questions.pop().expect("a question was asked");
    assert_eq!(asked.message, "Save your changes before closing?");
    assert_eq!(asked.buttons, ["Save", "Don't save", "Cancel"]);
    assert_eq!((asked.default, asked.cancel), (0, 2));
    run.tell(Event::Answered(About::Closing, Some(2)));
    assert_eq!(run.host().quit, 0);
    assert!(run.app.window_open());

    run.tell(Event::QuitRequested);
    run.host().questions.pop().expect("a question was asked");
    run.tell(Event::Answered(About::Closing, Some(0)));
    run.until("saved and gone", |r| r.app.host().quit == 1);
    assert_eq!(shell_support::name_in(&file), "Unsaved");
}

#[test]
fn closing_without_saving_throws_away_only_what_was_never_in_a_file() {
    let dir = Folder::new();
    let mut run = sample(&dir);
    run.rename("Thrown away");
    run.wait(1000.0);
    run.tell(Event::CloseRequested);
    run.tell(Event::Answered(About::Closing, Some(1)));
    assert_eq!(run.host().quit, 1);
    drop(run);
    let run = Run::start(&dir);
    assert_eq!(run.name(), "Online shop");
}

#[test]
fn without_a_box_of_the_systems_the_panels_ask() {
    let dir = Folder::new();
    let mut run = sample(&dir);
    run.rename("Unsaved");
    run.tell(Event::CloseRequested);
    run.tell(Event::Answered(About::Closing, None));
    assert!(run.app.ui().in_dialog());
    run.click("Don't save");
    assert_eq!(run.host().quit, 1);
}

#[test]
fn a_mac_app_stays_without_its_window() {
    let dir = Folder::new();
    let mut config = shell_support::config(&dir);
    config.mac = true;
    let mut run = Run::with(config);
    run.click("Sample shop Explore a finished example");
    run.rename("On a Mac");
    run.wait(1000.0);
    run.tell(Event::CloseRequested);
    run.tell(Event::Answered(About::Closing, Some(2)));
    run.tell(Event::CloseRequested);
    // Saved to a file, it closes and comes back with it.
    run.tell(Event::Answered(About::Closing, Some(0)));
    let file = dir.join("mac.izd");
    run.choose(Some(&file));
    run.until("closed", |r| r.app.host().closed == 1);
    assert_eq!(run.host().quit, 0);
    assert!(!run.app.window_open());
    assert!(!run.app.needs_frame());

    run.tell(Event::Reopen);
    assert_eq!(run.host().reshown, 1);
    assert!(run.app.window_open());
    assert_eq!(run.name(), "On a Mac");
    assert!(run.host().title.starts_with("mac.izd"));

    run.tell(Event::QuitRequested);
    assert_eq!(run.host().quit, 1);
}

#[test]
fn draws_a_box_with_the_pointer_and_zooms_with_the_wheel() {
    let dir = Folder::new();
    let mut run = sample(&dir);
    let before = run.app.editor().store().real().len();
    run.key(Key::Char('b'), Mods::default());
    run.drag((500.0, 700.0), (700.0, 800.0));
    assert_eq!(run.app.editor().store().real().len(), before + 1);
    assert!(run.app.files().document().is_dirty());

    let k = run.app.editor().view().camera.scale;
    let turn = Wheel {
        delta_mode: 0,
        delta_x: 0.0,
        delta_y: -100.0,
        ctrl: false,
        meta: false,
        shift: false,
    };
    run.tell(Event::Wheel(turn, Pt { x: 700.0, y: 500.0 }));
    assert!(run.app.editor().view().camera.scale > k);
    // Over a panel the wheel is the panel's.
    let k = run.app.editor().view().camera.scale;
    assert!(!run.tell(Event::Wheel(turn, Pt { x: 100.0, y: 400.0 })));
    assert_eq!(run.app.editor().view().camera.scale, k);
}

#[test]
fn the_systems_menu_does_what_the_keys_do() {
    let dir = Folder::new();
    let mut run = sample(&dir);
    run.rename("Changed");
    run.tell(Event::Menu(MenuAction::Undo));
    assert_eq!(run.name(), "Online shop");
    run.tell(Event::Menu(MenuAction::Redo));
    assert_eq!(run.name(), "Changed");
    run.tell(Event::Menu(MenuAction::Shortcuts));
    assert!(run.app.ui().in_dialog());
    // A dialog is in the way of all but saving.
    run.tell(Event::Menu(MenuAction::Undo));
    assert_eq!(run.name(), "Changed");
    run.tell(Event::Menu(MenuAction::Save));
    assert_eq!(run.choose(None).purpose, Purpose::Save);
    run.key(Key::Escape, Mods::default());
    assert!(!run.app.ui().in_dialog());
    // Full screen is the window's own.
    assert!(!run.tell(Event::Menu(MenuAction::Fullscreen)));
}

#[test]
fn copies_and_pastes_through_the_systems_clipboard() {
    let dir = Folder::new();
    let mut run = sample(&dir);
    let before = run.app.editor().store().real().len();
    run.app.editor_mut().run(Command::SelectAll);
    run.app.sync();
    run.ctrl('c');
    let copied = run.host().clipboard.clone().expect("nothing was copied");
    run.ctrl('v');
    assert_eq!(run.host().reads, 1);
    run.tell(Event::Clipboard(Clip {
        text: Some(copied),
        ..Clip::default()
    }));
    assert!(run.app.editor().store().real().len() > before);

    // A picture becomes an icon.
    let assets = run.app.editor().store().real().assets().len();
    run.app.editor_mut().run(Command::Tool(Tool::Move));
    run.tell(Event::Clipboard(Clip {
        image: Some(Picture {
            width: 2,
            height: 2,
            rgba: vec![200; 16],
        }),
        ..Clip::default()
    }));
    assert_eq!(run.app.editor().store().real().assets().len(), assets + 1);
}

#[test]
fn choices_of_theme_and_wheel_are_remembered() {
    use infinigram_app::ui::{Ask, ThemeChoice};
    let dir = Folder::new();
    let mut run = sample(&dir);
    assert!(!run.app.facts().dark);
    run.tell(Event::SystemDark(true));
    assert!(run.app.facts().dark);
    run.app.ask(Ask::Theme(ThemeChoice::Light), run.now);
    assert!(!run.app.facts().dark);
    run.app.editor_mut().set_wheel_pans(true);
    run.app.ask(Ask::WheelChanged, run.now);
    drop(run);

    let run = Run::start(&dir);
    assert_eq!(run.app.facts().theme, ThemeChoice::Light);
    assert!(run.app.editor().wheel_pans());
}
