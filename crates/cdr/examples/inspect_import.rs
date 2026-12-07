//! Export an independently imported CDR as SVG for visual fidelity checks.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let input = args.next().ok_or("missing input CDR")?;
    let output = args.next().ok_or("missing output SVG")?;
    if args.next().is_some() {
        return Err("expected exactly an input and output path".into());
    }
    let imported = vectorcraft_cdr::import(&std::fs::read(input)?, "CDR visual check")?;
    let svg = vectorcraft_svg::export(&imported.document, &vectorcraft_svg::ExportOptions::default());
    std::fs::write(output, svg)?;
    Ok(())
}
