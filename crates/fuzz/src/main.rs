//! ```text
//! infinigram-fuzz [--from SEED] [--cases N] [--minutes N] [--each N] [--out FOLDER]
//! infinigram-fuzz [--draw] FILE...   tries saved cases again, and draws those that are fine too
//! ```

use std::collections::BTreeMap;
use std::error::Error;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use infinigram_fuzz::{Case, Failure};
use infinigram_gpu::Image;

/// The two pictures that should have been alike, side by side, or what the case looks like.
fn save_picture(case: &Case, failure: &Failure, to: &Path) {
    let both = match failure.pair.as_deref() {
        Some([a, b]) => vec![a, b],
        None if failure.rule.starts_with("no panic") => return,
        None => match &infinigram_fuzz::picture(case) {
            Some(p) => return save(&[p], to),
            None => return,
        },
    };
    save(&both, to);
}

fn save(pictures: &[&Image], to: &Path) {
    let wide = pictures.iter().map(|p| p.width + 8).sum::<u32>() - 8;
    let high = pictures.iter().map(|p| p.height).max().unwrap_or(1);
    let mut all = image::RgbaImage::new(wide, high);
    let mut left = 0;
    for p in pictures {
        for y in 0..p.height {
            for x in 0..p.width {
                all.put_pixel(left + x, y, image::Rgba(p.pixel(x, y)));
            }
        }
        left += p.width + 8;
    }
    if let Err(e) = all.save(to) {
        eprintln!("{}: {e}", to.display());
    }
}

fn replay(files: &[String], draw: bool) -> Result<bool, Box<dyn Error>> {
    let mut good = true;
    for file in files {
        let case: Case = serde_json::from_str(&std::fs::read_to_string(file)?)?;
        match infinigram_fuzz::check(&case) {
            Ok(()) => {
                println!("{file}: fine");
                if draw && let Some(p) = infinigram_fuzz::picture(&case) {
                    save(&[&p], &Path::new(file).with_extension("png"));
                }
            }
            Err(failure) => {
                good = false;
                println!("{file}: broke \"{}\"\n  {}", failure.rule, failure.why);
                save_picture(&case, &failure, &Path::new(file).with_extension("png"));
            }
        }
    }
    Ok(good)
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let mut files = Vec::new();
    let mut draw = false;
    let (mut from, mut cases, mut minutes, mut each) = (0u64, u64::MAX, None, 3usize);
    let mut out = PathBuf::from("target/fuzz");
    while let Some(a) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{a} needs a value"));
        match a.as_str() {
            "--draw" => draw = true,
            "--from" => from = value()?.parse()?,
            "--cases" => cases = value()?.parse()?,
            "--minutes" => minutes = Some(value()?.parse::<f64>()?),
            "--each" => each = value()?.parse()?,
            "--out" => out = value()?.into(),
            _ if a.starts_with("--") => return Err(format!("{a}?").into()),
            _ => files.push(a),
        }
    }
    if !files.is_empty() {
        std::process::exit(i32::from(!replay(&files, draw)?));
    }
    if cases == u64::MAX && minutes.is_none() {
        minutes = Some(1.0);
    }
    let end = minutes.map(|m| Instant::now() + Duration::from_secs_f64(m * 60.0));
    std::fs::create_dir_all(&out)?;
    let mut broken: BTreeMap<String, usize> = BTreeMap::new();
    let mut tried = 0;
    while tried < cases && end.is_none_or(|end| Instant::now() < end) {
        let seed = from + tried;
        tried += 1;
        let case = infinigram_fuzz::make(seed);
        let Err(failure) = infinigram_fuzz::check(&case) else {
            continue;
        };
        let n = broken.entry(failure.rule.clone()).or_default();
        *n += 1;
        if *n > each {
            continue;
        }
        let small = infinigram_fuzz::shrink(&case, &failure);
        let failure = infinigram_fuzz::check(&small).err().unwrap_or(failure);
        let name: String = failure
            .rule
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { '-' })
            .collect();
        let file = out.join(format!("{name}-{seed}.json"));
        std::fs::write(
            &file,
            format!("{}\n", serde_json::to_string_pretty(&small)?),
        )?;
        save_picture(&case, &failure, &file.with_extension("png"));
        println!(
            "seed {seed} broke \"{}\": {}\n  {}",
            failure.rule,
            failure.why,
            file.display()
        );
    }
    println!("{tried} cases tried");
    for (rule, n) in &broken {
        println!("{n:6} broke \"{rule}\"");
    }
    std::process::exit(i32::from(!broken.is_empty()));
}
