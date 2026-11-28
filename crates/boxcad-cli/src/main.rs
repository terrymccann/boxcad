//! Command-line access to the core, so the document model and geometry can be
//! tested and swept without the app. Subcommands arrive with the features they
//! exercise.

use boxcad_core::file;
use clap::{Parser, Subcommand};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Parser)]
#[command(name = "boxcad-cli", version, about = "Box CAD from the command line")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Print the core library's version.
    Version,
    /// Write a project holding one rectangular panel.
    Sample {
        /// Where to write the project, for example panel.boxcad
        path: PathBuf,
        /// Panel width in mm
        #[arg(long, default_value_t = 200.0)]
        width: f64,
        /// Panel length in mm
        #[arg(long, default_value_t = 120.0)]
        length: f64,
        /// Material thickness in mm
        #[arg(long, default_value_t = 3.0)]
        thickness: f64,
        /// Laser kerf in mm
        #[arg(long, default_value_t = 0.15)]
        kerf: f64,
    },
    /// Turn a saved project into files a laser can cut, one per sheet.
    Export {
        /// The project file to read
        project: PathBuf,
        /// Where to write, ending in .svg or .lbrn2
        output: PathBuf,
    },
    /// Serve a design to the interface running in a web browser, for working on
    /// the interface without the app. Listens on this computer only.
    Serve {
        #[arg(long, default_value_t = 4175)]
        port: u16,
    },
    /// Open a project, check it, and list what it holds.
    Info {
        /// The project file to read
        path: PathBuf,
    },
}

fn main() -> ExitCode {
    let result = match Cli::parse().command {
        Command::Version => {
            println!("boxcad-core {}", boxcad_core::version());
            Ok(())
        }
        Command::Sample { path, width, length, thickness, kerf } => {
            sample(&path, width, length, thickness, kerf)
        }
        Command::Info { path } => info(&path),
        Command::Serve { port } => serve(port),
        Command::Export { project, output } => export(&project, &output),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => {
            eprintln!("boxcad-cli: {problem}");
            ExitCode::FAILURE
        }
    }
}

type Outcome = Result<(), Box<dyn std::error::Error>>;

fn sample(path: &Path, width: f64, length: f64, thickness: f64, kerf: f64) -> Outcome {
    let history = boxcad_core::sample::one_panel(width, length, thickness, kerf)?;
    file::save(path, history.document())?;
    println!("Wrote {}", path.display());
    Ok(())
}

fn info(path: &Path) -> Outcome {
    let doc = file::load(path)?;
    println!("{} ({})", doc.name, path.display());
    println!("  file layout version {}, valid", file::VERSION);
    println!("  materials: {}", doc.materials.len());
    for m in &doc.materials {
        println!(
            "    {}: {} mm thick, kerf {} mm, sheet {} × {} mm",
            m.name, m.thickness, m.kerf, m.sheet.width, m.sheet.length
        );
    }
    println!("  sketches: {}", doc.sketches.len());
    for s in &doc.sketches {
        println!("    {}: {} entities", s.name, s.entities.len());
    }
    println!("  panels: {}", doc.panels.len());
    let scene = boxcad_core::scene(&doc);
    for p in &doc.panels {
        let material = doc.material(p.material).map_or("?", |m| m.name.as_str());
        let sketch = doc.sketch(p.sketch).map_or("?", |s| s.name.as_str());
        println!("    {}: outline \"{}\", material \"{}\"", p.name, sketch, material);
        if let Some(view) = scene.panels.iter().find(|v| v.id == p.id) {
            match &view.problem {
                Some(problem) => println!("      cannot be drawn: {problem}"),
                None => println!(
                    "      {} corner points, {} holes, {} mm thick",
                    view.outline.len(),
                    view.holes.len(),
                    view.thickness
                ),
            }
        }
    }
    println!("  parameters: {}", doc.parameters.len());
    for p in &doc.parameters {
        println!("    {} = {}", p.name, p.value);
    }
    Ok(())
}

/// Answer the interface's requests over HTTP, exactly as the app's shell does.
fn serve(port: u16) -> Outcome {
    use tiny_http::{Header, Method, Response, Server};

    let server = Server::http(("127.0.0.1", port)).map_err(|e| format!("could not listen on port {port}: {e}"))?;
    println!("Serving a new design at http://127.0.0.1:{port}/request");
    let mut design = boxcad_core::session::new_design();
    let header = |name: &str, value: &str| Header::from_bytes(name, value).expect("a valid header");

    for mut incoming in server.incoming_requests() {
        let mut body = String::new();
        let (status, answer) = if *incoming.method() != Method::Post {
            // A browser asking permission before it posts.
            (204, String::new())
        } else if incoming.as_reader().read_to_string(&mut body).is_err() {
            (400, "\"The request could not be read\"".to_owned())
        } else {
            match serde_json::from_str(&body) {
                Err(problem) => (400, serde_json::to_string(&format!("Not a request: {problem}"))?),
                Ok(request) => match design.request(request) {
                    Ok(snapshot) => (200, serde_json::to_string(&snapshot)?),
                    Err(refusal) => (422, serde_json::to_string(&refusal)?),
                },
            }
        };
        let response = Response::from_string(answer)
            .with_status_code(status)
            .with_header(header("Content-Type", "application/json"))
            .with_header(header("Access-Control-Allow-Origin", "*"))
            .with_header(header("Access-Control-Allow-Headers", "Content-Type"));
        let _ = incoming.respond(response);
    }
    Ok(())
}

fn export(project: &Path, output: &Path) -> Outcome {
    use boxcad_core::export::{Format, write};
    let format = Format::of(output).ok_or("the output must end in .svg or .lbrn2")?;
    let flat = boxcad_core::flat::flat(&file::load(project)?);
    for warning in &flat.warnings {
        eprintln!("warning: {warning}");
    }
    for written in write(&flat, output, format)? {
        println!("Wrote {}", written.display());
    }
    Ok(())
}
