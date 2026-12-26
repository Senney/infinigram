//! A short look for mistakes with every test run, and the cases that went wrong before.

use std::path::Path;

use infinigram_fuzz::Case;

#[test]
fn what_went_wrong_before_is_fine() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("cases");
    let mut broken = Vec::new();
    let mut tried = 0;
    for file in std::fs::read_dir(folder).expect("the folder of cases") {
        let path = file.expect("a file").path();
        let case: Case =
            serde_json::from_str(&std::fs::read_to_string(&path).expect("a file that reads"))
                .expect("a saved case");
        tried += 1;
        if let Err(f) = infinigram_fuzz::check(&case) {
            let name = path
                .file_stem()
                .expect("a file has a name")
                .to_string_lossy();
            broken.push(format!("{name} broke \"{}\": {}", f.rule, f.why));
        }
    }
    assert!(tried > 0);
    assert!(broken.is_empty(), "{}", broken.join("\n"));
}

/// Always the same cases, so that a change is to blame when this fails. The program tries new ones.
#[test]
fn a_few_random_cases_are_fine() {
    for seed in 0..12 {
        if let Err(f) = infinigram_fuzz::check(&infinigram_fuzz::make(seed)) {
            panic!(
                "seed {seed} broke \"{}\": {}\n`cargo run --profile fuzz -p infinigram-fuzz -- --from {seed} --cases 1` \
                 makes it smaller and draws it",
                f.rule, f.why
            );
        }
    }
}
