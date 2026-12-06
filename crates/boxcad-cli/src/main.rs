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
enum LicenseCommand {
    /// Create a new signing key. Run this once, on a computer you trust. The
    /// private half is written to a file that only you should ever hold.
    NewKey {
        /// The folder to write the private key file into
        folder: PathBuf,
    },
    /// Issue a license key for a buyer, signed with the private key.
    Issue {
        /// The private key file made by `license new-key`
        #[arg(long)]
        key: PathBuf,
        #[arg(long)]
        name: String,
        #[arg(long)]
        email: String,
        /// The last day whose releases the license unlocks, as YYYY-MM-DD
        #[arg(long)]
        updates_until: String,
        /// The store's reference for the purchase
        #[arg(long, default_value = "")]
        order: String,
        /// A product the license covers. Repeat for a bundle.
        #[arg(long = "product", default_values_t = [boxcad_core::license::PRODUCT.to_owned()])]
        products: Vec<String>,
    },
    /// Read a license key and say whether this build of the app would accept it.
    Check {
        license: String,
        /// Check against this public key instead of the ones built into the app
        #[arg(long)]
        public_key: Option<String>,
    },
}

/// How a sample panel sits in space.
#[derive(Clone, Copy, clap::ValueEnum)]
enum Sits {
    Flat,
    Front,
    Side,
}

/// How a sample box's floor meets its walls.
#[derive(Clone, Copy, clap::ValueEnum)]
enum Floor {
    Under,
    Inside,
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
        /// How the panel sits: flat on the ground, or upright facing the front or the side
        #[arg(long, value_enum, default_value_t = Sits::Flat)]
        sits: Sits,
    },
    /// Write a project holding an open box: a floor and four walls.
    Box {
        /// Where to write the project, for example tray.boxcad
        path: PathBuf,
        /// Box width in mm, outside
        #[arg(long, default_value_t = 200.0)]
        width: f64,
        /// Box length in mm, outside
        #[arg(long, default_value_t = 120.0)]
        length: f64,
        /// Box height in mm, outside
        #[arg(long, default_value_t = 80.0)]
        height: f64,
        /// Material thickness in mm
        #[arg(long, default_value_t = 3.0)]
        thickness: f64,
        /// Laser kerf in mm
        #[arg(long, default_value_t = 0.15)]
        kerf: f64,
        /// How the floor meets the walls: under them, or inside them
        #[arg(long, value_enum, default_value_t = Floor::Under)]
        floor: Floor,
        /// How far a floor inside the walls is lifted off the ground, in mm
        #[arg(long, default_value_t = 0.0)]
        raised: f64,
        /// How many dividers stand across the box, evenly spaced
        #[arg(long, default_value_t = 0)]
        dividers: u32,
        /// How many more dividers run front to back, crossing those
        #[arg(long, default_value_t = 0)]
        crossing: u32,
        /// Cut the floor from a second material this thick, in mm
        #[arg(long)]
        floor_thickness: Option<f64>,
        /// Cut the dividers from another material this thick, in mm
        #[arg(long)]
        divider_thickness: Option<f64>,
    },
    /// Write a project holding an open box with a floor of equal sides: the
    /// floor, and a wall raised on each of its edges.
    Polygon {
        /// Where to write the project, for example hexagon.boxcad
        path: PathBuf,
        /// How many sides the box has
        #[arg(long, default_value_t = 6)]
        sides: u32,
        /// How far each corner of the floor is from its centre, in mm
        #[arg(long, default_value_t = 60.0)]
        radius: f64,
        /// Size the box by the length of one side instead, in mm
        #[arg(long, conflicts_with_all = ["box_width", "box_length"])]
        side_length: Option<f64>,
        /// Size the box by its width instead: its reach from left to right, in mm
        #[arg(long, conflicts_with = "box_length")]
        box_width: Option<f64>,
        /// Size the box by its length instead: from its front side straight across to the back, in mm
        #[arg(long)]
        box_length: Option<f64>,
        /// Box height in mm, outside
        #[arg(long, default_value_t = 50.0)]
        height: f64,
        /// Material thickness in mm
        #[arg(long, default_value_t = 3.0)]
        thickness: f64,
        /// Laser kerf in mm
        #[arg(long, default_value_t = 0.15)]
        kerf: f64,
        /// The room a snug joint is given in this material, in mm
        #[arg(long, default_value_t = 0.0, allow_negative_numbers = true)]
        clearance: f64,
        /// Write the floor alone, to raise walls on in the app
        #[arg(long)]
        floor_only: bool,
    },
    /// Write a project of test corners: for each angle, two short walls that
    /// meet at it with finger joints, and a flat gauge to hold inside them.
    Corners {
        /// Where to write the project, for example corners.boxcad
        path: PathBuf,
        /// The angles to make, in degrees, measured inside the corner
        #[arg(long, value_delimiter = ',', default_values_t = [60.0, 90.0, 108.0, 120.0, 135.0])]
        angles: Vec<f64>,
        /// How high the walls are, in mm
        #[arg(long, default_value_t = 40.0)]
        height: f64,
        /// How long the shortest pair of walls is, in mm. Each angle after the first is 5 mm longer
        #[arg(long, default_value_t = 50.0)]
        length: f64,
        /// Material thickness in mm
        #[arg(long, default_value_t = 3.0)]
        thickness: f64,
        /// Laser kerf in mm
        #[arg(long, default_value_t = 0.15)]
        kerf: f64,
        /// The room a snug joint is given in this material, in mm
        #[arg(long, default_value_t = 0.0, allow_negative_numbers = true)]
        clearance: f64,
    },
    /// Write the fit test strip for a material of some thickness: two rows of
    /// slots and a key, cut as drawn, to find the kerf and the snug fit.
    FitTest {
        /// Where to write, ending in .svg or .lbrn2
        output: PathBuf,
        /// Material thickness in mm, as measured
        #[arg(long, default_value_t = 3.0)]
        thickness: f64,
    },
    /// Turn a saved project into files a laser can cut, one per sheet.
    Export {
        /// The project file to read
        project: PathBuf,
        /// Where to write, ending in .svg or .lbrn2
        output: PathBuf,
        /// The laser bed's width and length in mm, as WIDTHxLENGTH. Parts are
        /// laid out on the smaller of this and each sheet
        #[arg(long)]
        bed: Option<String>,
    },
    /// Serve a design to the interface running in a web browser, for working on
    /// the interface without the app. Listens on this computer only.
    Serve {
        #[arg(long, default_value_t = 4175)]
        port: u16,
        /// Pretend the app was first run on this day (YYYY-MM-DD), to try the trial at any age
        #[arg(long)]
        first_run: Option<String>,
        /// Accept licenses signed by this public key instead of the app's own
        #[arg(long)]
        public_key: Option<String>,
    },
    /// Create the license signing key, issue licenses, and check them.
    #[command(subcommand)]
    License(LicenseCommand),
    /// Open a project, check it, and list what it holds.
    Info {
        /// The project file to read
        path: PathBuf,
    },
    /// Print every panel's outline with its joints cut, before kerf, to the
    /// last digit: what a sweep compares to prove a change moved nothing.
    Outlines {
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
        Command::Sample { path, width, length, thickness, kerf, sits } => {
            sample(&path, width, length, thickness, kerf, sits)
        }
        Command::Box { path, width, length, height, thickness, kerf, floor, raised, dividers, crossing, floor_thickness, divider_thickness } => {
            use boxcad_core::boxes::{BoxShape, FloorFit};
            let floor = match floor {
                Floor::Under => FloorFit::Under,
                Floor::Inside => FloorFit::Inside,
            };
            let shape = BoxShape { a: [0.0, 0.0], b: [width, length], height, floor, raised };
            sample_box(&path, shape, thickness, kerf, dividers, crossing, [floor_thickness, divider_thickness])
        }
        Command::Corners { path, angles, height, length, thickness, kerf, clearance } => corners(&path, &angles, height, length, [thickness, kerf, clearance]),
        Command::Polygon { path, sides, radius, side_length, box_width, box_length, height, thickness, kerf, clearance, floor_only } => {
            use boxcad_core::boxes::PolygonSize;
            let size = side_length.map(PolygonSize::SideLength).or(box_width.map(PolygonSize::BoxWidth)).or(box_length.map(PolygonSize::BoxLength)).unwrap_or(PolygonSize::Radius(radius));
            polygon(&path, sides, size, [height, thickness, kerf, clearance], floor_only)
        }
        Command::Info { path } => info(&path),
        Command::Outlines { path } => outlines(&path),
        Command::Serve { port, first_run, public_key } => serve(port, first_run, public_key),
        Command::License(command) => license(command),
        Command::Export { project, output, bed } => export(&project, &output, bed.as_deref()),
        Command::FitTest { output, thickness } => fit_test(&output, thickness),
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

fn sample(path: &Path, width: f64, length: f64, thickness: f64, kerf: f64, sits: Sits) -> Outcome {
    use boxcad_core::Plane;
    let plane = match sits {
        Sits::Flat => Plane::ground(),
        Sits::Front => Plane::facing_front(0.0),
        Sits::Side => Plane::facing_side(0.0),
    };
    let history = boxcad_core::sample::one_panel_on(plane, width, length, thickness, kerf)?;
    file::save(path, history.document())?;
    println!("Wrote {}", path.display());
    Ok(())
}

fn sample_box(
    path: &Path,
    shape: boxcad_core::boxes::BoxShape,
    thickness: f64,
    kerf: f64,
    dividers: u32,
    crossing: u32,
    [floor_thickness, divider_thickness]: [Option<f64>; 2],
) -> Outcome {
    let mut history = boxcad_core::sample::divided_box(shape, thickness, kerf, dividers, crossing)?;
    boxcad_core::sample::recut(&mut history, floor_thickness, divider_thickness)?;
    file::save(path, history.document())?;
    println!("Wrote {}", path.display());
    Ok(())
}

fn polygon(path: &Path, sides: u32, size: boxcad_core::boxes::PolygonSize, [height, thickness, kerf, clearance]: [f64; 4], floor_only: bool) -> Outcome {
    let mut history = boxcad_core::sample::polygon_box(sides, size, height, thickness, kerf, clearance)?;
    if floor_only {
        let walls: Vec<boxcad_core::PanelId> = history.document().panels[1..].iter().map(|p| p.id).collect();
        history.delete_panels(&walls)?;
    }
    file::save(path, history.document())?;
    println!("Wrote {}", path.display());
    Ok(())
}

fn corners(path: &Path, angles: &[f64], height: f64, length: f64, [thickness, kerf, clearance]: [f64; 3]) -> Outcome {
    use boxcad_core::sample::TestCorner;
    // A square corner is turned on the ground, so that it too is cut by the
    // code for turned panels and can be set against the others.
    let corners: Vec<TestCorner> = angles
        .iter()
        .enumerate()
        .map(|(k, &angle)| TestCorner { angle, length: length + 5.0 * k as f64, marks: k as u32 + 1, turned: if (angle - 90.0).abs() < 1e-9 { 30.0 } else { 0.0 } })
        .collect();
    let history = boxcad_core::sample::test_corners(&corners, height, thickness, kerf, clearance)?;
    file::save(path, history.document())?;
    println!("Wrote {}", path.display());
    for corner in &corners {
        println!("  {} degrees: walls {} mm long, {} hole{} in each piece", corner.angle, corner.length, corner.marks, if corner.marks == 1 { "" } else { "s" });
    }
    Ok(())
}

fn fit_test(output: &Path, thickness: f64) -> Outcome {
    let format = boxcad_core::export::Format::of(output).ok_or("the output must end in .svg or .lbrn2")?;
    let mut design = boxcad_core::session::new_design();
    let material = design.document().materials[0].id;
    design.set_material_numbers(material, thickness, 0.0)?;
    design.export_fit_test(material, output, format)?;
    let strip = boxcad_core::fit_test::strip(thickness);
    println!("Wrote {} ({:.1} × {:.1} mm)", output.display(), strip.size[0], strip.size[1]);
    Ok(())
}

fn info(path: &Path) -> Outcome {
    let doc = file::load(path)?;
    println!("{} ({})", doc.name, path.display());
    println!("  file layout version {}, valid", file::VERSION);
    println!("  materials: {}", doc.materials.len());
    for m in &doc.materials {
        println!(
            "    {}: {} mm thick, kerf {} mm, joint clearance {} mm snug, {} press, {} loose, sheet {} × {} mm",
            m.name, m.thickness, m.kerf, m.joint_clearance, m.press_clearance, m.loose_clearance, m.sheet.width, m.sheet.length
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
                    "      {} × {} mm, {}, {} corner points, {} holes, {} mm thick",
                    view.size[0],
                    view.size[1],
                    if view.normal[2].abs() > 0.5 { "lying flat" } else { "standing upright" },
                    view.outline.len(),
                    view.holes.len(),
                    view.thickness
                ),
            }
        }
    }
    println!("  walls standing on a floor: {}", doc.attachments.len());
    for a in &doc.attachments {
        let name = |id| doc.panel(id).map_or("?", |p| p.name.as_str());
        println!("    {} on {}", name(a.panel), name(a.to));
    }
    println!("  dividers held between two panels: {}", doc.spans.len());
    for span in &doc.spans {
        let name = |id| doc.panel(id).map_or("?", |p| p.name.as_str());
        let place = match span.at {
            boxcad_core::Along::Offset(distance) => format!("{distance} mm in"),
            boxcad_core::Along::Share(share) => format!("{:.0}% of the way across", share * 100.0),
        };
        println!("    {} between {} and {}, {place}", name(span.panel), name(span.between[0]), name(span.between[1]));
    }
    println!("  joints: {}", scene.joints.len());
    for j in &scene.joints {
        let made = match j.kind {
            boxcad_core::joints::Made::Finger => format!("{} fingers, each {:.2} mm", j.finger_count, j.finger_width),
            boxcad_core::joints::Made::TabSlot => {
                format!("{} tabs through slots, each {:.2} mm", j.finger_count / 2, j.finger_width)
            }
            boxcad_core::joints::Made::HalfLap => format!("half-lap, {} slotted from above", j.names[0]),
            boxcad_core::joints::Made::Butt => "butt".to_owned(),
        };
        let fit = match j.fit {
            boxcad_core::Fit::Press => ", press fit",
            boxcad_core::Fit::Snug => "",
            boxcad_core::Fit::Loose => ", loose fit",
        };
        let chosen = if j.chosen { format!("{fit}, as chosen") } else { String::new() };
        let how = if j.meeting == boxcad_core::joints::Meeting::Cross { "crossing" } else { "into" };
        // Only a corner between turned panels is at anything but a right angle.
        let how = if (j.angle - 90.0).abs() > 1e-6 { format!("meets at {:.1} degrees", j.angle) } else { how.to_owned() };
        println!("    {} {how} {}: {:.2} mm long, {made}{chosen}", j.names[0], j.names[1], j.length);
        if let Some(problem) = &j.problem {
            println!("      {problem}");
        }
    }
    println!("  parameters: {}", doc.parameters.len());
    for p in &doc.parameters {
        println!("    {} = {}", p.name, p.value);
    }
    Ok(())
}

fn outlines(path: &Path) -> Outcome {
    let doc = file::load(path)?;
    let built = boxcad_core::joints::build(&doc);
    // `{:?}` prints the shortest text that reads back as the same number, so
    // two outlines print alike only if they are the same to the last bit.
    let points = |points: &[[f64; 2]]| points.iter().map(|p| format!("{:?},{:?}", p[0], p[1])).collect::<Vec<_>>().join(" ");
    for panel in &doc.panels {
        match built.outline(panel.id) {
            Some(Ok(outline)) => {
                println!("{}: {}", panel.name, points(&outline.outer));
                for hole in &outline.holes {
                    println!("  hole: {}", points(hole));
                }
            }
            Some(Err(problem)) => println!("{}: cannot be drawn: {problem}", panel.name),
            None => println!("{}: no outline", panel.name),
        }
    }
    Ok(())
}

/// Answer the interface's requests over HTTP, exactly as the app's shell does.
fn serve(port: u16, first_run: Option<String>, public_key: Option<String>) -> Outcome {
    use tiny_http::{Header, Method, Response, Server};

    let server = Server::http(("127.0.0.1", port)).map_err(|e| format!("could not listen on port {port}: {e}"))?;
    println!("Serving a new design at http://127.0.0.1:{port}/request");
    // The license record stays in memory, so this never touches the real app's.
    use boxcad_core::license::{Date, LicenseStore, PUBLIC_KEYS, release_date};
    let first_run = match first_run {
        Some(text) => text.parse::<Date>().map_err(|()| "--first-run must be a date as YYYY-MM-DD")?,
        None => Date::today(),
    };
    let keys: Vec<&str> = public_key.as_deref().map_or_else(|| PUBLIC_KEYS.to_vec(), |key| vec![key]);
    let mut design = boxcad_core::App::with(LicenseStore::open(None, &keys, first_run), Date::today, release_date());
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

fn export(project: &Path, output: &Path, bed: Option<&str>) -> Outcome {
    use boxcad_core::export::{Format, write};
    let format = Format::of(output).ok_or("the output must end in .svg or .lbrn2")?;
    let mut machine = boxcad_core::machine::Machine::in_memory();
    if let Some(bed) = bed {
        let sides = bed.split_once(['x', 'X', '×']).and_then(|(w, l)| Some((w.trim().parse().ok()?, l.trim().parse().ok()?)));
        let (width, length) = sides.ok_or("the bed must be given as WIDTHxLENGTH in mm, such as 400x300")?;
        machine.set_bed(Some(boxcad_core::SheetSize { width, length }))?;
    }
    let document = file::load(project)?;
    let flat = boxcad_core::flat::flat_of(&document, &boxcad_core::joints::build(&document), machine.bed());
    for warning in &flat.warnings {
        eprintln!("warning: {warning}");
    }
    for written in write(&flat, output, format)? {
        println!("Wrote {}", written.display());
    }
    Ok(())
}

const PRIVATE_KEY_FILE: &str = "boxcad-license-private.key";

fn license(command: LicenseCommand) -> Outcome {
    use base64::Engine as _;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD as BASE64;
    use boxcad_core::license::{License, PUBLIC_KEYS};
    use ed25519_dalek::{Signer, SigningKey};

    match command {
        LicenseCommand::NewKey { folder } => {
            let file = folder.join(PRIVATE_KEY_FILE);
            if file.exists() {
                return Err(format!("{} already exists. It is never overwritten: losing it would strand every license it signed", file.display()).into());
            }
            let key = SigningKey::generate(&mut rand_core::OsRng);
            std::fs::create_dir_all(&folder)?;
            std::fs::write(&file, BASE64.encode(key.to_bytes()))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600))?;
            }
            println!("Private key written to {}", file.display());
            println!("Keep that file safe and private. Anyone who has it can issue licenses.");
            println!();
            println!("Public key (safe to share, and built into the app):");
            println!("{}", BASE64.encode(key.verifying_key().as_bytes()));
        }
        LicenseCommand::Issue { key, name, email, updates_until, order, products } => {
            let bytes: [u8; 32] = BASE64
                .decode(std::fs::read_to_string(&key)?.trim())
                .ok()
                .and_then(|b| b.try_into().ok())
                .ok_or("that file is not a Box CAD license private key")?;
            let updates_until = updates_until.parse().map_err(|()| "--updates-until must be a date as YYYY-MM-DD")?;
            let license = License { products, name, email, updates_until, order };
            let signature = SigningKey::from_bytes(&bytes).sign(&license.signed_bytes());
            println!("{}", license.to_key(&signature.to_bytes()));
        }
        LicenseCommand::Check { license, public_key } => {
            let keys: Vec<&str> = public_key.as_deref().map_or_else(|| PUBLIC_KEYS.to_vec(), |key| vec![key]);
            if keys.is_empty() {
                return Err("this build has no license public key built in yet".into());
            }
            let license = License::from_key(&license, &keys)?;
            println!("Valid. Issued to {} <{}>", license.name, license.email);
            println!("Covers {} and every version released through {}", license.products.join(", "), license.updates_until);
        }
    }
    Ok(())
}
