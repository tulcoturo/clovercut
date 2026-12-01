// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Clovercut contributors
//! Regenerate selected bundled cards with the application's actual painter.
use concat_effects::Catalogue;
use concat_host::cards::{Card, HEIGHT, Painter, STILL_CITY, STILL_SUNSET, WIDTH};
use concat_render::WgpuCompositor;
use std::path::PathBuf;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let output = PathBuf::from(
        args.next()
            .ok_or("expected output directory and package ids")?,
    );
    let selected: Vec<_> = args.map(|id| id.to_string_lossy().into_owned()).collect();
    if selected.is_empty() {
        return Err("name the packages to regenerate".into());
    }
    let scratch = tempfile::tempdir()?;
    let sunset = scratch.path().join("sunset.jpg");
    let city = scratch.path().join("city.jpg");
    std::fs::write(&sunset, STILL_SUNSET)?;
    std::fs::write(&city, STILL_CITY)?;
    std::fs::create_dir_all(&output)?;
    let catalogue = Catalogue::builtin();
    let gpu = WgpuCompositor::new().ok_or("no usable GPU adapter")?;
    let mut painter = Painter::with_city(gpu, &sunset, Some(&city), WIDTH, HEIGHT)?;
    for id in selected {
        let package = catalogue
            .get(&id)
            .ok_or_else(|| format!("unknown package {id}"))?;
        let card = Card::of(catalogue, package, scratch.path()).ok_or("not a visual package")?;
        painter.draw_to(&card, &output.join(format!("{id}.jpg")))?;
        println!("{id}: {WIDTH}x{HEIGHT}");
    }
    Ok(())
}
