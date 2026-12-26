//! What the panels cost, per frame. Run by hand, on a quiet machine:
//! `cargo test --release -p infinigram-app --test ui_perf -- --ignored --nocapture`

use egui::Event;
use infinigram_app::ui::testing::Screen;

/// The middle of many times of `Ui::show`, with the pointer moving so that nothing is skipped.
fn measure(what: &str, s: &mut Screen) {
    let mut times: Vec<f64> = (0..200)
        .map(|i| {
            let at = egui::pos2(100.0 + (i % 7) as f32, 300.0);
            s.frame(vec![Event::PointerMoved(at)]);
            s.show_ms
        })
        .collect();
    times.sort_by(f64::total_cmp);
    println!(
        "{what}: median {:.3} ms, 95th {:.3} ms",
        times[100], times[190]
    );
}

#[test]
#[ignore = "prints times; nothing to assert on a shared machine"]
fn cost_of_show() {
    let mut first = Screen::sample(1280.0, 800.0);
    println!(
        "first frames, fonts and icons made: {:.3} ms at most",
        first.slowest_ms
    );
    first.slowest_ms = 0.0;
    first.click("Shapes");
    first.click("Outline");
    first.click("Shapes");
    println!("panels opened again: {:.3} ms at most", first.slowest_ms);

    // Screen readers are on in these, which costs a little more than a window without one.
    let mut s = Screen::sample(1280.0, 800.0);
    measure("sample, shapes open", &mut s);
    s.click("Shapes");
    measure("sample, no side panel", &mut s);
    s.select(&["Card provider"]);
    measure("sample, a box selected", &mut s);
    s.click("Shapes");
    s.click("Search shapes and icons");
    s.type_text("a");
    measure("sample, a search in the shapes panel", &mut s);

    let mut s = Screen::new(1280.0, 800.0, infinigram_core::stress::stress());
    measure("stress, shapes open", &mut s);
    s.slowest_ms = 0.0;
    s.click("Outline");
    println!(
        "stress, opening the outline: {:.3} ms at most",
        s.slowest_ms
    );
    measure("stress, outline open", &mut s);
    for _ in 0..3 {
        let closed: Vec<_> = s
            .nodes()
            .into_iter()
            .filter(|n| n.name.starts_with("Open ") && n.rect.bottom() < 700.0)
            .collect();
        let Some(n) = closed.last() else { break };
        s.click(&n.name);
    }
    measure("stress, outline with rows opened", &mut s);
}
