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
use infinigram_desk::files::{Event, Files, Prefs, Restored, SaveStep, Settings, pictures};

/// A folder that is removed afterwards.
struct Temp(PathBuf);

impl Temp {
    fn new(name: &str) -> Temp {
        let dir = env::temp_dir().join(format!("desk-{name}-{}", process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("a folder is made");
        Temp(dir)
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

fn launch(t: &Temp) -> (Files, Restored) {
    Files::start(t.settings(), || {})
}

fn rename(files: &mut Files, d: &mut Diagram, name: &str) {
    d.apply(vec![Op::set("orders", BoxPatch::default().name(name))])
        .expect("the change is made");
    files.edited(d.len(), Instant::now());
}

fn orders(d: &Diagram) -> String {
    d[d.find("orders").expect("it is there")].name.clone()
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

fn save(files: &mut Files, d: &Diagram, to: &Path) {
    files.save_to(to, d.clone());
    assert!(files.save_step(false, "x.izd").is_none(), "one at a time");
    let name = to
        .file_name()
        .expect("the path has a name")
        .to_string_lossy()
        .into_owned();
    assert_eq!(finish(files), [Event::Saved { name }]);
}

fn later(path: &Path) {
    let f = fs::OpenOptions::new()
        .write(true)
        .open(path)
        .expect("the file opens");
    f.set_modified(SystemTime::now() + Duration::from_secs(5))
        .expect("the time is set");
}

#[test]
fn saving_unsaved_work_a_crash_and_another_program() {
    let t = Temp::new("desktop");
    let f = t.path("shop.izd");

    let (mut files, restored) = launch(&t);
    assert!(matches!(restored, Restored::FirstLaunch));
    let mut d = files::sample();
    assert_eq!(files.document().title(), "Untitled - Infinigram");
    files.forget();
    rename(&mut files, &mut d, "Orders two");
    let SaveStep::AskWhere(offered) = files
        .save_step(false, "Online shop.izd")
        .expect("no save is running")
    else {
        panic!("a new diagram has no file");
    };
    assert_eq!(offered, PathBuf::from("Online shop.izd"));
    save(&mut files, &d, &f);
    assert_eq!(on_disk(&f), "Orders two");
    assert_eq!(files.document().title(), "shop.izd - Infinigram");

    rename(&mut files, &mut d, "Orders three");
    assert_eq!(files.document().title(), "• shop.izd - Infinigram");
    assert!(files.document().is_dirty());
    let mut d = files.open(&f).expect("the file opens");
    assert_eq!(orders(&d), "Orders two");
    assert!(!files.document().is_dirty());

    // Changes made while a save is written stay unsaved.
    rename(&mut files, &mut d, "First");
    files.save_to(&f, d.clone());
    rename(&mut files, &mut d, "Second");
    finish(&mut files);
    assert_eq!(on_disk(&f), "First");
    assert!(files.document().is_dirty());

    // The recovery copy is due a while after the last change, then survives an end without warning.
    rename(&mut files, &mut d, "Never saved");
    let due = files.draft_due().expect("a copy is waiting");
    assert!(due > Instant::now());
    files.keep(d.clone());
    assert!(files.draft_due().is_none());
    files.flush();
    drop(files);

    let (mut files, restored) = launch(&t);
    let Restored::Draft(d) = restored else {
        panic!("{restored:?}");
    };
    let mut d = *d;
    assert_eq!(orders(&d), "Never saved");
    assert_eq!(files.document().title(), "• shop.izd - Infinigram");
    assert_eq!(
        files.save_step(false, "x.izd"),
        Some(SaveStep::Write(f.clone()))
    );
    save(&mut files, &d, &f);
    assert_eq!(on_disk(&f), "Never saved");

    rename(&mut files, &mut d, "Mine");
    let theirs = fs::read_to_string(&f)
        .expect("the file is read")
        .replace("Never saved", "Theirs");
    fs::write(&f, theirs).expect("the file is written");
    later(&f);
    let Some(SaveStep::ChangedElsewhere { path, message }) = files.save_step(false, "x.izd") else {
        panic!("not noticed");
    };
    assert_eq!(message, "shop.izd was changed by another program.");
    assert!(matches!(
        files.save_step(true, "x.izd"),
        Some(SaveStep::AskWhere(_))
    ));
    assert_eq!(on_disk(&f), "Theirs");
    save(&mut files, &d, &path);
    assert_eq!(on_disk(&f), "Mine");

    // A saved diagram comes back from its file at the next start.
    drop(files);
    let (files, restored) = launch(&t);
    assert!(matches!(&restored, Restored::File(d) if orders(d) == "Mine"));
    drop(files);

    let g = t.path("other file.izd");
    fs::write(
        &g,
        fs::read_to_string(&f)
            .expect("the file is read")
            .replace("Mine", "From the desktop"),
    )
    .expect("the file is written");
    let (mut files, _) = launch(&t);
    let d = files.open(&g).expect("the file opens");
    assert_eq!(orders(&d), "From the desktop");
    let names: Vec<_> = files.recent().into_iter().map(|r| r.name).collect();
    assert_eq!(names, ["other file.izd", "shop.izd"]);
    files.open(&f).expect("the file opens");
    fs::remove_file(&g).expect("the file is removed");
    assert_eq!(files.recent().len(), 1, "missing ones are left out");
    fs::write(&f, "{\"nope\":1}").expect("the file is written");
    assert_eq!(
        files.open(&f).expect_err("it is refused"),
        "shop.izd is not a diagram file."
    );
    assert_eq!(files.document().name(), "shop.izd");
    assert_eq!(
        files.open(&g).expect_err("it is refused"),
        "other file.izd could not be found."
    );
}

#[test]
fn closing_without_saving_lets_a_diagram_without_a_file_go() {
    let t = Temp::new("discard");
    let (mut files, _) = launch(&t);
    let mut d = files::sample();
    files.forget();
    rename(&mut files, &mut d, "Gone");
    files.keep(d.clone());
    files.flush();
    assert!(t.settings().path("draft.json").exists());
    files.discard();
    drop(files);
    assert!(!t.settings().path("draft.json").exists());
    let (_, restored) = launch(&t);
    assert!(matches!(restored, Restored::Nothing), "{restored:?}");
}

#[test]
fn the_session_is_the_electron_apps() {
    let t = Temp::new("session");
    let s = t.settings();
    s.create().expect("the folder is made");
    let f = t.path("a.izd");
    fs::write(&f, files::sample().to_json()).expect("the file is written");
    let json = serde_json::json!({
        "file": f, "stamp": 1766600000000.5_f64, "dirty": false,
        "recent": [f, t.path("gone.izd")], "ai": false
    });
    fs::write(s.path("session.json"), json.to_string()).expect("the file is written");
    let (mut files, restored) = launch(&t);
    assert!(matches!(restored, Restored::File(_)));
    assert!(!files.session().ai);
    assert_eq!(files.recent().len(), 1);
    files.flush();
    let now = Session::load(&s).expect("the session is read");
    assert_eq!(now.file.as_deref(), f.to_str());
    assert_eq!(now.recent.len(), 2);
    assert!(now.stamp > 0.0);
    for i in 0..12 {
        let p = t.path(&format!("{i}.izd"));
        fs::write(&p, files::sample().to_json()).expect("the file is written");
        files.open(&p).expect("the file opens");
    }
    assert_eq!(files.session().recent.len(), 10);
    assert!(files.session().recent[0].ends_with("11.izd"));

    // A damaged recovery copy is said, not opened.
    drop(files);
    fs::write(s.path("session.json"), "{\"dirty\":true}").expect("the file is written");
    fs::write(s.path("draft.json"), "half").expect("the file is written");
    let (_, restored) = launch(&t);
    assert!(matches!(restored, Restored::Unreadable(_)));
}

#[test]
fn older_files_open_and_bad_ones_are_refused() {
    let t = Temp::new("old");
    let (mut files, _) = launch(&t);
    let old = r#"{"version":2,"root":{"id":"root","kind":"system","name":"Old one","w":1000,"h":600,"kids":[
      {"id":"a","kind":"service","name":"A","x":10,"y":10,"w":100,"h":80},
      {"id":"b","kind":"service","name":"B","x":300,"y":10,"w":100,"h":80,"kids":[]}]},
      "edges":[{"id":"e","from":"a","to":"b","heads":"both"}]}"#;
    fs::write(t.path("old.json"), old).expect("the file is written");
    let d = files.open(&t.path("old.json")).expect("the file opens");
    assert_eq!(d[d.root()].name, "Old one");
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
        fs::write(t.path("bad.json"), text).expect("the file is written");
        assert_eq!(
            files.open(&t.path("bad.json")).expect_err("it is refused"),
            error
        );
    }
    assert_eq!(files.document().name(), "old.json");
}

#[cfg(unix)]
#[test]
fn a_safe_write_keeps_permissions_and_links() {
    use infinigram_desk::files::settings;
    use std::os::unix::fs::{PermissionsExt as _, symlink};
    let t = Temp::new("write");
    let f = t.path("a.izd");
    fs::write(&f, "old").expect("the file is written");
    fs::set_permissions(&f, fs::Permissions::from_mode(0o640)).expect("the permissions are set");
    let link = t.path("link.izd");
    symlink(&f, &link).expect("a link is made");
    settings::write_safely(&link, b"new").expect("the file is written");
    assert!(link.is_symlink());
    assert_eq!(fs::read(&f).expect("the file is read"), b"new");
    assert_eq!(
        fs::metadata(&f)
            .expect("the file is there")
            .permissions()
            .mode()
            & 0o777,
        0o640
    );
    assert!(!t.path("a.izd.saving").exists());

    let (mut files, _) = launch(&t);
    files.save_to(&t.path("no/where.izd"), files::sample());
    let events = finish(&mut files);
    assert!(matches!(&events[..], [Event::NotSaved(m)] if m.starts_with("Not saved: ")));
}

#[test]
fn new_keeps_your_icons_and_settings_can_be_moved() {
    let mut d = files::sample();
    let asset = pictures::picture_asset(
        Path::new("dot.svg"),
        b"<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 10 10\"/>",
    )
    .expect("the picture is taken");
    d.apply(vec![Op::asset("a1", Some(asset))])
        .expect("the change is made");
    let b = files::blank(Some(&d));
    assert_eq!((b.len(), b.assets().len()), (1, 1));
    assert_eq!(b[b.root()].name, "Untitled");

    let t = Temp::new("prefs");
    let args = [
        "app".into(),
        format!("--user-data-dir={}", t.0.display()).into(),
    ];
    let s = Settings::locate(&args).expect("a folder is named");
    assert_eq!(s.dir(), t.0);
    assert_eq!(Prefs::load(&s), Prefs::default());
    let prefs = Prefs {
        theme: "dark".into(),
        wheel: "pan".into(),
        ..Prefs::default()
    };
    prefs.save(&s).expect("the preferences are saved");
    assert_eq!(Prefs::load(&s), prefs);
    assert!(Prefs::load(&s).wheel_pans());
}

#[test]
fn dropped_files_are_sorted_out() {
    let t = Temp::new("drop");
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
    fs::write(t.path("x.excalidrawlib"), lib).expect("the file is written");
    fs::write(
        t.path("dot.svg"),
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 10 10\"><circle cx=\"5\" cy=\"5\" r=\"4\"/></svg>",
    )
    .expect("the file is written");
    fs::write(t.path("page.html"), "<!doctype html>").expect("the file is written");
    fs::write(t.path("shop.sql"), "CREATE TABLE a (id int);").expect("the file is written");
    fs::write(t.path("broken.png"), "no").expect("the file is written");
    let all: Vec<_> = ["x.excalidrawlib", "dot.svg", "page.html", "broken.png"]
        .map(|n| t.path(n))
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
    let Taken::Sql { name, text } = pictures::take(&[t.path("dot.svg"), t.path("shop.sql")]) else {
        panic!("a script comes before icons");
    };
    assert_eq!((name.as_str(), text.starts_with("CREATE")), ("shop", true));
    assert!(matches!(
        pictures::take(&[t.path("shop.sql"), t.path("z.izd")]),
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
        let a = pictures::picture_asset(Path::new(name), &encoded(&small, format))
            .expect("the picture is taken");
        assert!(a.src.starts_with(mime), "{name}");
        assert_eq!((a.name.as_str(), a.ratio), ("a", Some(0.5)));
    }
    let wide = DynamicImage::ImageRgb8(RgbImage::from_pixel(3000, 1000, Rgb([9, 9, 9])));
    let a = pictures::picture_asset(Path::new("w.png"), &encoded(&wide, ImageFormat::Png))
        .expect("the picture is taken");
    assert_eq!(size_of(&a.src), (1024, 341));
    assert_eq!(a.ratio, Some(341.0 / 1024.0));
    // Small on screen but long as text: written anew, and what is see-through stays so.
    let noise = RgbaImage::from_fn(400, 400, |x, y| {
        let v = x.wrapping_mul(7919) ^ y.wrapping_mul(104_729);
        Rgba([v as u8, (v >> 3) as u8, (v >> 5) as u8, 128])
    });
    let png = encoded(&DynamicImage::ImageRgba8(noise), ImageFormat::Png);
    let a = pictures::picture_asset(Path::new("n.png"), &png).expect("the picture is taken");
    assert!(a.src.starts_with("data:image/webp;base64,"));
    assert_eq!(size_of(&a.src), (400, 400));
    let a = pictures::picture_asset(Path::new("b.bmp"), &encoded(&small, ImageFormat::Bmp))
        .expect("the picture is taken");
    assert!(!a.src.starts_with("data:image/bmp"));
    assert!(pictures::picture_asset(Path::new("x.svg"), b"<p/>").is_err());
}

/// Saving and the recovery copy happen elsewhere, but the copy of the diagram is taken on the drawing thread.
/// `cargo test -p infinigram-desk --release --test files -- --ignored --nocapture` says how long that is.
#[test]
#[ignore = "a measurement"]
fn how_long_a_copy_of_a_big_diagram_takes() {
    let d = infinigram_core::stress::stress();
    let mut times: Vec<_> = (0..15)
        .map(|_| {
            let t = Instant::now();
            let copy = d.clone();
            let took = t.elapsed();
            hint::black_box(&copy);
            drop(copy);
            (took, t.elapsed() - took)
        })
        .collect();
    times.sort();
    let t = Instant::now();
    let text = d.to_json();
    println!(
        "{} boxes, {} arrows: copy {:?} median, freeing it {:?}, writing as text {:?} ({} bytes)",
        d.len(),
        d.edges().len(),
        times[7].0,
        times[7].1,
        t.elapsed(),
        text.len()
    );
}
