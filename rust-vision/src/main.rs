mod args;
mod debug;
mod draw;
mod gt;

use args::Args;
use draw::{Overlay, draw_overlays};
use mcoc_vision::{
    config::{GalleryConfig, ModelPaths, Models},
    gallery,
    pipeline::{Laps, Matrix},
};
use ultralytics_inference::{
    annotate::{annotate_image, load_image},
    logging::set_verbose,
};

use crate::{
    debug::{get_and_create_debug_path, stem, write_bands, write_rust_cards},
    gt::{Score, bootstrap, cells, validate},
};

fn main() -> anyhow::Result<()> {
    let _ = dotenvy::dotenv();
    let Args {
        paths,
        overlays,
        boxes: box_kinds,
        save_bands,
        quiet,
        save_image,
        is_bootstrap,
        is_validate,
    } = Args::parse()?;
    if is_validate {
        return paths.iter().try_for_each(|path| validate(stem(path)));
    }
    set_verbose(!quiet);
    let gallery_config = GalleryConfig::default();
    let Models {
        gallery,
        area: mut yolo_area,
        digits: mut yolo_digits,
    } = ModelPaths::from_env()?.load()?;
    let mut score = Score::default();
    // One image at a time: decoding the whole set up front cost ~15 MB per shot.
    let mut samples: Vec<(&str, Vec<f64>)> = Vec::new();
    let mut totals = Vec::new();
    for path in &paths {
        let image = load_image(path)?;
        // Decoding the file is the caller's I/O, not the pipeline: timed from here.
        let mut laps = Laps::default();
        let (card_matrix, raw) = Matrix::with_raw(
            &image,
            &mut yolo_area,
            &mut yolo_digits,
            &gallery,
            &mut laps,
        )?;
        record_laps(&mut samples, &mut totals, &laps.steps);
        if !quiet {
            print_laps(stem(path), card_matrix.cards().count(), &laps.steps);
        }
        let Some((result, boxes)) = raw.yolo.as_ref().and_then(|r| Some((r, r.boxes.as_ref()?)))
        else {
            if !is_bootstrap {
                score.add(stem(path), &card_matrix)?;
            }
            continue;
        };
        if is_bootstrap {
            bootstrap(stem(path), &card_matrix)?;
        } else {
            score.add(stem(path), &card_matrix)?;
        }

        if !save_image {
            continue;
        }
        write_rust_cards(path, &card_matrix)?;
        let debug_path = get_and_create_debug_path(path)?;
        if save_bands {
            write_bands(&debug_path, &card_matrix)?;
        }
        let mut canvas = if overlays.contains(&Overlay::Yolo) {
            annotate_image(&image, result, None).to_rgb8()
        } else {
            image.to_rgb8()
        };
        let size = canvas.dimensions();
        draw_overlays(
            &mut canvas,
            size,
            &overlays,
            &box_kinds,
            &card_matrix.cards().cloned().collect::<Vec<_>>(),
            boxes,
            &raw.digits,
        );
        if overlays.contains(&Overlay::Matrix) {
            let names: Vec<&str> = card_matrix
                .cards()
                .filter_map(|card| card.champion_name.as_deref())
                .collect();
            let gt_cells = cells(stem(path));
            canvas = draw::draw_matrix(
                &canvas,
                &card_matrix,
                gt_cells.as_ref(),
                &gallery::bands(&gallery_config, &names)?,
            )?;
        }
        canvas.save(&debug_path)?;
        println!(
            "{path} -> {} (debug draw+save {:.1} ms)",
            debug_path.display(),
            laps.lap("debug")
        );
    }
    samples.push(("TOTAL", totals));
    print_summary(&samples);
    if is_bootstrap {
        return Ok(());
    }
    score.check(quiet)
}

/// Adds one shot's steps to the run's samples, for `print_summary`.
fn record_laps(
    samples: &mut Vec<(&'static str, Vec<f64>)>,
    totals: &mut Vec<f64>,
    steps: &[(&'static str, f64)],
) {
    totals.push(steps.iter().map(|(_, ms)| ms).sum());
    for &(name, ms) in steps {
        match samples.iter_mut().find(|(n, _)| *n == name) {
            Some((_, v)) => v.push(ms),
            None => samples.push((name, vec![ms])),
        }
    }
}

/// One line: the cards found, the pipeline's total, then every step.
fn print_laps(label: &str, cards: usize, steps: &[(&str, f64)]) {
    let total: f64 = steps.iter().map(|(_, ms)| ms).sum();
    let detail: Vec<String> = steps.iter().map(|(n, ms)| format!("{n} {ms:.1}")).collect();
    println!(
        "⏱ {label}: {cards} cards, {total:.1} ms | {}",
        detail.join(" | ")
    );
}

/// Mean, min and max of every step over the run, in ms; `n` is how many shots ran the step.
#[allow(clippy::cast_precision_loss)]
fn print_summary(samples: &[(&str, Vec<f64>)]) {
    let header = "step (ms)";
    let width = samples
        .iter()
        .map(|(name, _)| name.len())
        .chain([header.len()])
        .max()
        .unwrap_or_default();
    println!(
        "\n{header:<width$} {:>8} {:>8} {:>8} {:>5}",
        "mean", "min", "max", "n"
    );
    for (name, v) in samples.iter().filter(|(_, v)| !v.is_empty()) {
        let mean = v.iter().sum::<f64>() / v.len() as f64;
        let (min, max) = v
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &x| {
                (lo.min(x), hi.max(x))
            });
        println!(
            "{name:<width$} {mean:>8.1} {min:>8.1} {max:>8.1} {:>5}",
            v.len()
        );
    }
}
