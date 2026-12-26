//! Counterparts of the parts of the TypeScript app's `test/desktop.mjs` and `test/ui.mjs` about files, without a window.

use base64::engine::general_purpose::STANDARD;
use image::{DynamicImage, ImageFormat};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};
use std::{env, fs, hint, process};

use infinigram_core::model::{BoxPatch, Diagram, Op};
use infinigram_desk::files;
use infinigram_desk::files::pictures::{FileKind, Taken};
use infinigram_desk::files::session::Session;
use infinigram_desk::files::{
    Event, Files, Prefs, Restored, SaveKind, SaveStep, Settings, pictures,
};

/// A folder that is removed afterwards.
struct Temp(PathBuf);

impl Temp {
    fn new(name: &str) -> Self {
        let dir = env::temp_dir().join(format!("desk-{name}-{}", process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("a folder is made");
        Self(dir)
    }
    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
    fn settings(&self) -> Settings {
        Settings::at(self.path("data"))
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn launch(temp: &Temp) -> (Files, Restored) {
    Files::start(temp.settings(), || {})
}

fn rename(files: &mut Files, diagram: &mut Diagram, name: &str) {
    diagram
        .apply(vec![Op::set("orders", BoxPatch::default().name(name))])
        .expect("the change is made");
    files.edited(diagram.len(), Instant::now());
}

fn orders(diagram: &Diagram) -> String {
    diagram[diagram.find("orders").expect("it is there")]
        .name
        .clone()
}

fn on_disk(path: &Path) -> String {
    orders(
        &Diagram::from_json(&fs::read_to_string(path).expect("the file is read"))
            .expect("it is a diagram"),
    )
}

fn finish(files: &mut Files) -> Vec<Event> {
    files.flush();
    files.poll()
}

fn save(files: &mut Files, diagram: &Diagram, to: &Path) {
    files.save_to(to, diagram.clone());
    assert!(
        files.save_step(SaveKind::Save, "x.izd").is_none(),
        "one at a time"
    );
    let name = to
        .file_name()
        .expect("the path has a name")
        .to_string_lossy()
        .into_owned();
    assert_eq!(finish(files), [Event::Saved { name }]);
}

fn later(path: &Path) {
    let file = fs::OpenOptions::new()
        .write(true)
        .open(path)
        .expect("the file opens");
    file.set_modified(SystemTime::now() + Duration::from_secs(5))
        .expect("the time is set");
}

#[test]
fn saving_unsaved_work_a_crash_and_another_program() {
    let temp = Temp::new("desktop");
    let file = temp.path("shop.izd");

    let (mut files, restored) = launch(&temp);
    assert!(matches!(restored, Restored::FirstLaunch));
    let mut diagram = files::sample();
    assert_eq!(files.document().title(), "Untitled - Infinigram");
    files.forget();
    rename(&mut files, &mut diagram, "Orders two");
    let SaveStep::AskWhere(offered) = files
        .save_step(SaveKind::Save, "Online shop.izd")
        .expect("no save is running")
    else {
        panic!("a new diagram has no file");
    };
    assert_eq!(offered, PathBuf::from("Online shop.izd"));
    save(&mut files, &diagram, &file);
    assert_eq!(on_disk(&file), "Orders two");
    assert_eq!(files.document().title(), "shop.izd - Infinigram");

    rename(&mut files, &mut diagram, "Orders three");
    assert_eq!(files.document().title(), "• shop.izd - Infinigram");
    assert!(files.document().is_dirty());
    let mut diagram = files.open(&file).expect("the file opens");
    assert_eq!(orders(&diagram), "Orders two");
    assert!(!files.document().is_dirty());

    // Changes made while a save is written stay unsaved.
    rename(&mut files, &mut diagram, "First");
    files.save_to(&file, diagram.clone());
    rename(&mut files, &mut diagram, "Second");
    finish(&mut files);
    assert_eq!(on_disk(&file), "First");
    assert!(files.document().is_dirty());

    // The recovery copy is due a while after the last change, then survives an end without warning.
    rename(&mut files, &mut diagram, "Never saved");
    let due = files.draft_due().expect("a copy is waiting");
    assert!(due > Instant::now());
    files.keep(diagram.clone());
    assert!(files.draft_due().is_none());
    files.flush();
    drop(files);

    let (mut files, restored) = launch(&temp);
    let Restored::Draft(diagram) = restored else {
        panic!("{restored:?}");
    };
    let mut diagram = *diagram;
    assert_eq!(orders(&diagram), "Never saved");
    assert_eq!(files.document().title(), "• shop.izd - Infinigram");
    assert_eq!(
        files.save_step(SaveKind::Save, "x.izd"),
        Some(SaveStep::Write(file.clone()))
    );
    save(&mut files, &diagram, &file);
    assert_eq!(on_disk(&file), "Never saved");

    rename(&mut files, &mut diagram, "Mine");
    let theirs = fs::read_to_string(&file)
        .expect("the file is read")
        .replace("Never saved", "Theirs");
    fs::write(&file, theirs).expect("the file is written");
    later(&file);
    let Some(SaveStep::ChangedElsewhere { path, message }) =
        files.save_step(SaveKind::Save, "x.izd")
    else {
        panic!("not noticed");
    };
    assert_eq!(message, "shop.izd was changed by another program.");
    assert!(matches!(
        files.save_step(SaveKind::SaveAs, "x.izd"),
        Some(SaveStep::AskWhere(_))
    ));
    assert_eq!(on_disk(&file), "Theirs");
    save(&mut files, &diagram, &path);
    assert_eq!(on_disk(&file), "Mine");

    // A saved diagram comes back from its file at the next start.
    drop(files);
    let (files, restored) = launch(&temp);
    assert!(matches!(&restored, Restored::File(diagram) if orders(diagram) == "Mine"));
    drop(files);

    let other = temp.path("other file.izd");
    fs::write(
        &other,
        fs::read_to_string(&file)
            .expect("the file is read")
            .replace("Mine", "From the desktop"),
    )
    .expect("the file is written");
    let (mut files, _) = launch(&temp);
    let diagram = files.open(&other).expect("the file opens");
    assert_eq!(orders(&diagram), "From the desktop");
    let names: Vec<_> = files.recent().into_iter().map(|r| r.name).collect();
    assert_eq!(names, ["other file.izd", "shop.izd"]);
    files.open(&file).expect("the file opens");
    fs::remove_file(&other).expect("the file is removed");
    assert_eq!(files.recent().len(), 1, "missing ones are left out");
    fs::write(&file, "{\"nope\":1}").expect("the file is written");
    assert_eq!(
        files.open(&file).expect_err("it is refused").to_string(),
        "shop.izd is not a diagram file."
    );
    assert_eq!(files.document().name(), "shop.izd");
    assert_eq!(
        files.open(&other).expect_err("it is refused").to_string(),
        "other file.izd could not be found."
    );
}

#[test]
fn closing_without_saving_lets_a_diagram_without_a_file_go() {
    let temp = Temp::new("discard");
    let (mut files, _) = launch(&temp);
    let mut diagram = files::sample();
    files.forget();
    rename(&mut files, &mut diagram, "Gone");
    files.keep(diagram.clone());
    files.flush();
    assert!(temp.settings().path("draft.json").exists());
    files.discard();
    drop(files);
    assert!(!temp.settings().path("draft.json").exists());
    let (_, restored) = launch(&temp);
    assert!(matches!(restored, Restored::Nothing), "{restored:?}");
}

#[test]
fn the_session_is_the_electron_apps() {
    let temp = Temp::new("session");
    let settings = temp.settings();
    settings.create().expect("the folder is made");
    let file = temp.path("a.izd");
    fs::write(&file, files::sample().to_json()).expect("the file is written");
    let json = serde_json::json!({
        "file": file, "stamp": 1766600000000.5_f64, "dirty": false,
        "recent": [file, temp.path("gone.izd")], "ai": false
    });
    fs::write(settings.path("session.json"), json.to_string()).expect("the file is written");
    let (mut files, restored) = launch(&temp);
    assert!(matches!(restored, Restored::File(_)));
    assert!(!files.session().ai);
    assert_eq!(files.recent().len(), 1);
    files.flush();
    let now = Session::load(&settings).expect("the session is read");
    assert_eq!(now.file.as_deref(), file.to_str());
    assert_eq!(now.recent.len(), 2);
    assert!(now.stamp > 0.0);
    for i in 0..12 {
        let path = temp.path(&format!("{i}.izd"));
        fs::write(&path, files::sample().to_json()).expect("the file is written");
        files.open(&path).expect("the file opens");
    }
    assert_eq!(files.session().recent.len(), 10);
    assert!(files.session().recent[0].ends_with("11.izd"));

    // A damaged recovery copy is said, not opened.
    drop(files);
    fs::write(settings.path("session.json"), "{\"dirty\":true}").expect("the file is written");
    fs::write(settings.path("draft.json"), "half").expect("the file is written");
    let (_, restored) = launch(&temp);
    assert!(matches!(restored, Restored::Unreadable(_)));
}

#[test]
fn older_files_open_and_bad_ones_are_refused() {
    let temp = Temp::new("old");
    let (mut files, _) = launch(&temp);
    let old = r#"{"version":2,"root":{"id":"root","kind":"system","name":"Old one","w":1000,"h":600,"kids":[
      {"id":"a","kind":"service","name":"A","x":10,"y":10,"w":100,"h":80},
      {"id":"b","kind":"service","name":"B","x":300,"y":10,"w":100,"h":80,"kids":[]}]},
      "edges":[{"id":"e","from":"a","to":"b","heads":"both"}]}"#;
    fs::write(temp.path("old.json"), old).expect("the file is written");
    let diagram = files.open(&temp.path("old.json")).expect("the file opens");
    assert_eq!(diagram[diagram.root()].name, "Old one");
    let bad = [
        ("{\"a\":1}", "bad.json is not a diagram file."),
        ("nonsense", "bad.json is not a diagram file."),
        (
            r#"{"root":{"id":"root","kids":[{"id":"a","name":"A","x":0,"y":0,"w":1,"h":1},{"id":"a","x":0,"y":0,"w":1,"h":1}]}}"#,
            "Two boxes share the id a",
        ),
        (
            r#"{"root":{"id":"root","kids":[{"id":"a","name":"A"}]}}"#,
            "Box \"A\" has no usable size or position.",
        ),
    ];
    for (text, error) in bad {
        fs::write(temp.path("bad.json"), text).expect("the file is written");
        assert_eq!(
            files
                .open(&temp.path("bad.json"))
                .expect_err("it is refused")
                .to_string(),
            error
        );
    }
    assert_eq!(files.document().name(), "old.json");
}

#[cfg(unix)]
#[test]
fn a_safe_write_keeps_permissions_and_links() {
    use infinigram_desk::files::settings;
    use std::os::unix::fs::{self as unix_fs, PermissionsExt as _};
    let temp = Temp::new("write");
    let file = temp.path("a.izd");
    fs::write(&file, "old").expect("the file is written");
    fs::set_permissions(&file, fs::Permissions::from_mode(0o640)).expect("the permissions are set");
    let link = temp.path("link.izd");
    unix_fs::symlink(&file, &link).expect("a link is made");
    settings::write_safely(&link, b"new").expect("the file is written");
    assert!(link.is_symlink());
    assert_eq!(fs::read(&file).expect("the file is read"), b"new");
    assert_eq!(
        fs::metadata(&file)
            .expect("the file is there")
            .permissions()
            .mode()
            & 0o777,
        0o640
    );
    assert!(!temp.path("a.izd.saving").exists());

    let (mut files, _) = launch(&temp);
    files.save_to(&temp.path("no/where.izd"), files::sample());
    let events = finish(&mut files);
    assert!(matches!(&events[..], [Event::NotSaved(m)] if m.starts_with("Not saved: ")));
}

#[test]
fn new_keeps_your_icons_and_settings_can_be_moved() {
    let mut diagram = files::sample();
    let asset = pictures::picture_asset(
        Path::new("dot.svg"),
        b"<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 10 10\"/>",
    )
    .expect("the picture is taken");
    diagram
        .apply(vec![Op::asset("a1", Some(asset))])
        .expect("the change is made");
    let bytes = files::blank(Some(&diagram));
    assert_eq!((bytes.len(), bytes.assets().len()), (1, 1));
    assert_eq!(bytes[bytes.root()].name, "Untitled");

    let temp = Temp::new("prefs");
    let args = [
        "app".into(),
        format!("--user-data-dir={}", temp.0.display()).into(),
    ];
    let settings = Settings::locate(&args).expect("a folder is named");
    assert_eq!(settings.dir(), temp.0);
    assert_eq!(Prefs::load(&settings), Prefs::default());
    let prefs = Prefs {
        theme: "dark".into(),
        wheel: "pan".into(),
        ..Prefs::default()
    };
    prefs.save(&settings).expect("the preferences are saved");
    assert_eq!(Prefs::load(&settings), prefs);
    assert!(Prefs::load(&settings).wheel_pans());
}

#[test]
fn dropped_files_are_sorted_out() {
    let temp = Temp::new("drop");
    for (name, kind) in [
        ("a.IZD", FileKind::Diagram),
        ("a.json", FileKind::Diagram),
        ("a.ddl", FileKind::Sql),
        ("a.excalidrawlib", FileKind::Library),
        ("a.Png", FileKind::Picture),
        ("a.svg", FileKind::Picture),
        ("page.html", FileKind::Other),
    ] {
        assert_eq!(pictures::kind_of(Path::new(name)), kind, "{name}");
    }
    let lib = r##"{"libraryItems":[{"name":"Line","elements":[{"type":"line","x":0,"y":0,"width":80,"height":0,"points":[[0,0],[80,0]],"strokeColor":"#e03131"}]}]}"##;
    fs::write(temp.path("x.excalidrawlib"), lib).expect("the file is written");
    fs::write(
        temp.path("dot.svg"),
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 10 10\"><circle cx=\"5\" cy=\"5\" r=\"4\"/></svg>",
    )
    .expect("the file is written");
    fs::write(temp.path("page.html"), "<!doctype html>").expect("the file is written");
    fs::write(temp.path("shop.sql"), "CREATE TABLE a (id int);").expect("the file is written");
    fs::write(temp.path("broken.png"), "no").expect("the file is written");
    let all: Vec<_> = ["x.excalidrawlib", "dot.svg", "page.html", "broken.png"]
        .map(|n| temp.path(n))
        .to_vec();
    let Taken::Icons {
        added: list,
        errors,
    } = pictures::take(&all)
    else {
        panic!("the files are icons");
    };
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].asset.name, "Line");
    assert_eq!(list[1].asset.name, "dot");
    assert_eq!(pictures::added(list.len()), "Added 2 icons to Your icons.");
    assert_eq!(
        errors,
        [
            "page.html is not a picture, an icon library, a database schema or a diagram.",
            "That picture could not be read."
        ]
    );
    let Taken::Sql { name, text } = pictures::take(&[temp.path("dot.svg"), temp.path("shop.sql")])
    else {
        panic!("a script comes before icons");
    };
    assert_eq!((name.as_str(), text.starts_with("CREATE")), ("shop", true));
    assert!(matches!(
        pictures::take(&[temp.path("shop.sql"), temp.path("z.izd")]),
        Taken::Diagram(_)
    ));
    assert_eq!(pictures::placed_ratio(None), 1.25);
    assert_eq!(pictures::placed_ratio(Some(3.0)), 1.8);
}

fn encoded(img: &DynamicImage, format: ImageFormat) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, format)
        .expect("the picture is written");
    out.into_inner()
}

fn size_of(src: &str) -> (u32, u32) {
    use base64::Engine as _;
    let data = src.split_once(',').expect("the address has a comma").1;
    let bytes = STANDARD.decode(data).expect("it is base64");
    let img = image::load_from_memory(&bytes).expect("it is a picture");
    (img.width(), img.height())
}

#[test]
fn pictures_are_kept_or_made_smaller() {
    use image::{DynamicImage, ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};
    let small = DynamicImage::ImageRgb8(RgbImage::from_pixel(40, 20, Rgb([1, 2, 3])));
    for (name, format, mime) in [
        ("a.png", ImageFormat::Png, "data:image/png;base64,"),
        ("a.jpg", ImageFormat::Jpeg, "data:image/jpeg;base64,"),
        ("a.gif", ImageFormat::Gif, "data:image/gif;base64,"),
        ("a.webp", ImageFormat::WebP, "data:image/webp;base64,"),
    ] {
        let asset = pictures::picture_asset(Path::new(name), &encoded(&small, format))
            .expect("the picture is taken");
        assert!(asset.src.starts_with(mime), "{name}");
        assert_eq!((asset.name.as_str(), asset.ratio), ("a", Some(0.5)));
    }
    let wide = DynamicImage::ImageRgb8(RgbImage::from_pixel(3000, 1000, Rgb([9, 9, 9])));
    let asset = pictures::picture_asset(Path::new("w.png"), &encoded(&wide, ImageFormat::Png))
        .expect("the picture is taken");
    assert_eq!(size_of(&asset.src), (1024, 341));
    assert_eq!(asset.ratio, Some(341.0 / 1024.0));
    // Small on screen but long as text: written anew, and what is see-through stays so.
    let noise = RgbaImage::from_fn(400, 400, |x, y| {
        let value = x.wrapping_mul(7919) ^ y.wrapping_mul(104_729);
        Rgba([value as u8, (value >> 3) as u8, (value >> 5) as u8, 128])
    });
    let png = encoded(&DynamicImage::ImageRgba8(noise), ImageFormat::Png);
    let asset = pictures::picture_asset(Path::new("n.png"), &png).expect("the picture is taken");
    assert!(asset.src.starts_with("data:image/webp;base64,"));
    assert_eq!(size_of(&asset.src), (400, 400));
    let asset = pictures::picture_asset(Path::new("b.bmp"), &encoded(&small, ImageFormat::Bmp))
        .expect("the picture is taken");
    assert!(!asset.src.starts_with("data:image/bmp"));
    assert!(pictures::picture_asset(Path::new("x.svg"), b"<p/>").is_err());
}

/// Saving and the recovery copy happen elsewhere, but the copy of the diagram is taken on the drawing thread.
/// `cargo test -p infinigram-desk --release --test files -- --ignored --nocapture` says how long that is.
#[test]
#[ignore = "a measurement"]
fn how_long_a_copy_of_a_big_diagram_takes() {
    let diagram = infinigram_core::stress::stress();
    let mut times: Vec<_> = (0..15)
        .map(|_| {
            let temp = Instant::now();
            let copy = diagram.clone();
            let took = temp.elapsed();
            hint::black_box(&copy);
            drop(copy);
            (
                took,
                temp.elapsed()
                    .checked_sub(took)
                    .expect("no less than before"),
            )
        })
        .collect();
    times.sort();
    let temp = Instant::now();
    let text = diagram.to_json();
    println!(
        "{} boxes, {} arrows: copy {:?} median, freeing it {:?}, writing as text {:?} ({} bytes)",
        diagram.len(),
        diagram.edges().len(),
        times[7].0,
        times[7].1,
        temp.elapsed(),
        text.len()
    );
}
