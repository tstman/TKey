//! Command-line modes: `--probe`, `--map-keys`, `--dry-run`.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use crate::config::backup::save_initial;
use crate::config::{load_keymap, AppSettings, Paths};
use crate::hid::device::{list_interfaces, InterfaceInfo};
use crate::hid::protocol;
use crate::hid::safety::{analyze_health, find_conflicts};
use crate::hid::open_sync;

#[derive(Clone, Debug, Default)]
pub struct Args {
    pub probe: bool,
    pub map_keys: bool,
    pub dry_run: bool,
    pub backup: bool,
    pub minimized: bool,
    pub help: bool,
    pub version: bool,
}

pub fn parse_args() -> Result<Args, String> {
    let mut args = Args::default();
    for raw in std::env::args().skip(1) {
        match raw.as_str() {
            "--probe" => args.probe = true,
            "--map-keys" | "--calibrate" => args.map_keys = true,
            "--dry-run" => args.dry_run = true,
            "--backup" => args.backup = true,
            "--minimized" | "--tray" => args.minimized = true,
            "--help" | "-h" | "/?" => args.help = true,
            "--version" | "-V" => args.version = true,
            other => {
                return Err(format!(
                    "unknown option {other:?}. Supported: --probe, --map-keys, --backup, --dry-run, --minimized, --help"
                ))
            }
        }
    }
    Ok(args)
}

pub const HELP: &str = "\
KB900L Control — offline configuration for the Havit Gamenote KB900L

Usage:
  kb900l-ctl                     Open the graphical app (six tabs)
  kb900l-ctl --probe             Read-only device and health report
  kb900l-ctl --map-keys          Calibrate flagged matrix indices interactively
  kb900l-ctl --backup            Read a full snapshot and save a backup
  kb900l-ctl --dry-run           With any mode: build/log writes, never send them

Environment:
  KB900L_HOME       Override the data folder
  RUST_LOG          e.g. hid.raw=debug to stream every TX/RX frame

Safety:
  The app only opens vendor HID usages 0xFFFF/0x0001 and 0xFFFF/0x0002.
  Firmware/DFU commands and SET_RESET are not implemented.
  The first real write always saves a full snapshot in backups/.
";

pub fn run() -> i32 {
    let args = match parse_args() {
        Ok(args) => args,
        Err(e) => {
            eprintln!("error: {e}");
            eprintln!();
            eprint!("{HELP}");
            return 2;
        }
    };
    if args.help {
        println!("{HELP}");
        return 0;
    }
    if args.version {
        println!("kb900l-ctl {}", env!("CARGO_PKG_VERSION"));
        return 0;
    }
    if !args.probe && !args.map_keys && !args.backup {
        // No explicit CLI mode: launch the GUI.
        return crate::ui::run(args.dry_run, args.minimized);
    }

    let paths = Paths::discover();
    if let Err(e) = paths.ensure() {
        eprintln!("error: {e}");
        return 2;
    }
    let mut settings = AppSettings::load(&paths);
    let keymap = match load_keymap(&paths) {
        Ok(k) => k,
        Err(e) => {
            eprintln!("error: could not load the keymap: {e}");
            return 2;
        }
    };
    let vid = match keymap.usb.vid_u16() {
        Ok(v) => v,
        Err(e) => {
            eprintln!("error: {e}");
            return 2;
        }
    };
    let pid = match keymap.usb.pid_u16() {
        Ok(v) => v,
        Err(e) => {
            eprintln!("error: {e}");
            return 2;
        }
    };

    if args.dry_run {
        println!("DRY RUN: read commands are sent; every keyboard write is logged and discarded.");
    }
    println!("{} · {:04X}:{:04X}", keymap.model, vid, pid);

    if args.probe {
        return probe(&paths, &mut settings, &keymap, vid, pid, args.dry_run);
    }
    if args.backup {
        return backup(&paths, &keymap, vid, pid, args.dry_run);
    }
    map_keys(&paths, &keymap, vid, pid, args.dry_run)
}

fn print_interfaces(interfaces: &[InterfaceInfo]) {
    if interfaces.is_empty() {
        println!("  (no HID collections with this VID:PID were found)");
        return;
    }
    for info in interfaces {
        let marker = if info.is_allowed() { "USE " } else { "skip" };
        println!(
            "  [{marker}] page {:#06X} usage {:#06X} interface {:>2}  {}",
            info.usage_page,
            info.usage,
            info.interface,
            if info.product.is_empty() { "" } else { &info.product }
        );
    }
}

fn probe(
    paths: &Paths,
    settings: &mut AppSettings,
    keymap: &crate::config::Keymap,
    vid: u16,
    pid: u16,
    dry_run: bool,
) -> i32 {
    println!("\nHID collections:");
    match list_interfaces(vid, pid) {
        Ok(interfaces) => print_interfaces(&interfaces),
        Err(e) => eprintln!("  could not enumerate HID: {e}"),
    }

    let conflicts = find_conflicts(&settings.conflict_patterns);
    if conflicts.is_empty() {
        println!("\nConflict check: no likely driver process found.");
    } else {
        println!("\nWarning: these processes may also be talking to the keyboard:");
        for p in conflicts {
            println!("  pid {:>6}  {}", p.pid, p.name);
        }
        println!("  Close them before applying settings; this app never kills them.");
    }

    let mut dev = match open_sync(keymap, paths, vid, pid, dry_run) {
        Ok(dev) => dev,
        Err(e) => {
            eprintln!("\nOffline: {e}");
            eprintln!("Nothing was written.");
            return 1;
        }
    };
    let version = match protocol::read_version(&mut dev) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("\nCould not read the version: {e}");
            return 1;
        }
    };
    let profile = protocol::read_profile(&mut dev).unwrap_or(0);
    let rate = protocol::read_rate(&mut dev).ok().flatten();
    println!(
        "\nConnected via {} · device id {:#06X} · firmware {}",
        dev.status.interface, version.device_id, version.firmware_string()
    );
    println!("Hardware profile: {} · polling: {}", profile + 1, rate.map(|r| format!("{r} Hz")).unwrap_or_else(|| "unknown".into()));

    let indices = keymap.indices();
    let perf = match protocol::read_performance(&mut dev, &indices) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("Could not read the travel tables: {e}");
            return 1;
        }
    };
    println!("Travel tables: {}", perf.summary(&indices));

    let report = analyze_health(keymap, &perf, &HashMap::new());
    println!(
        "\nHealth audit: {} keys checked, {} need attention{}.",
        report.checked,
        report.issues.len(),
        if report.measured { "" } else { " (drift not measured)" }
    );
    for issue in report.issues.iter().take(10) {
        println!("  {} [#{}]: {}", issue.label, issue.idx, issue.messages.join(" "));
    }
    if report.issues.len() > 10 {
        println!("  … and {} more; see the app's Performance tab.", report.issues.len() - 10);
    }
    println!("\nNo settings were changed.");
    0
}

fn backup(
    paths: &Paths,
    keymap: &crate::config::Keymap,
    vid: u16,
    pid: u16,
    dry_run: bool,
) -> i32 {
    let mut dev = match open_sync(keymap, paths, vid, pid, dry_run) {
        Ok(dev) => dev,
        Err(e) => {
            eprintln!("Offline: {e}");
            return 1;
        }
    };
    let indices = keymap.indices();
    match protocol::read_snapshot(&mut dev, &indices, &keymap.model) {
        Ok(snapshot) => {
            match save_initial(paths, &snapshot) {
                Ok(path) => {
                    println!("Saved a full snapshot to {}", path.display());
                    println!("{}", snapshot.summary());
                    0
                }
                Err(e) => {
                    eprintln!("Could not save the backup: {e}");
                    1
                }
            }
        }
        Err(e) => {
            eprintln!("Could not read a complete snapshot: {e}");
            eprintln!("No file was written. Check for another driver and try again.");
            1
        }
    }
}

fn read_live_checked(dev: &mut crate::hid::device::DeviceTransport) -> Option<[u16; 126]> {
    match protocol::read_live(dev) {
        Ok(values) => Some(values),
        Err(protocol::ProtocolError::BadData(_)) => None,
        Err(e) => {
            eprintln!("\nLost the keyboard: {e}");
            None
        }
    }
}

fn map_keys(
    paths: &Paths,
    keymap: &crate::config::Keymap,
    vid: u16,
    pid: u16,
    dry_run: bool,
) -> i32 {
    let mut dev = match open_sync(keymap, paths, vid, pid, dry_run) {
        Ok(dev) => dev,
        Err(e) => {
            eprintln!("Offline: {e}");
            eprintln!("Connect the keyboard to calibrate matrix indices.");
            return 1;
        }
    };
    println!(
        "\nGuided index calibration. The KB900L geomatry includes six indices that were \
         derived from the x68 reference rather than verified on this unit."
    );
    println!("You will be asked to press each flagged key once. Press Ctrl+C to abort.\n");

    let mut updated = keymap.clone();
    let mut queue: Vec<String> = updated
        .keys
        .iter()
        .filter(|k| k.calibrate)
        .map(|k| k.label.clone())
        .collect();
    if queue.is_empty() {
        println!("Nothing is flagged for calibration. The current keymap is fully verified.");
        return 0;
    }
    println!("Flagged keys: {}\n", queue.join(", "));

    let mut changed = 0usize;
    let mut cursor = 0usize;
    while cursor < queue.len() {
        let label = queue[cursor].clone();
        let protected: HashSet<u8> = updated
            .keys
            .iter()
            .filter(|k| !queue.contains(&k.label))
            .filter_map(|k| k.idx)
            .collect();

        println!("Press and release 【{label}】… (20 second timeout)");
        match wait_for_press(&mut dev, &protected, Duration::from_secs(20)) {
            Some((idx, peak)) => {
                let owner = updated
                    .keys
                    .iter()
                    .find(|k| k.idx == Some(idx))
                    .map(|k| k.label.clone());
                if let Some(owner) = &owner {
                    if owner != &label {
                        println!(
                            "  That physical key is currently mapped to {owner}; taking index {idx} \
                             and queueing {owner} for re-calibration."
                        );
                        if let Some(old) = updated.key_mut(idx) {
                            old.idx = None;
                            old.calibrate = true;
                        }
                        if !queue.contains(owner) {
                            queue.push(owner.clone());
                        }
                    }
                }
                if let Some(key) = updated
                    .keys
                    .iter_mut()
                    .find(|k| k.label.eq_ignore_ascii_case(&label))
                {
                    key.idx = Some(idx);
                    key.calibrate = false;
                }
                if queue[cursor].eq_ignore_ascii_case("Fn") {
                    updated.fn_index = idx;
                }
                changed += 1;
                println!(
                    "  {label} → matrix index {idx} (peak {:.2} mm). Waiting for release…\n",
                    peak as f32 / 100.0
                );
                wait_for_release(&mut dev, Duration::from_secs(5));
                queue.remove(cursor);
                // Requeue may have appended, keep cursor at the next item.
            }
            None => {
                println!("  No clear press detected. Keeping the provisional index for {label}.\n");
                cursor += 1;
            }
        }
    }

    if changed == 0 {
        println!("No indices were captured; the keymap was not changed.");
        return 0;
    }
    match updated.save_calibrated(paths) {
        Ok(()) => {
            println!(
                "Saved the calibrated keymap to {}. The app will prefer it over the packaged map.",
                paths.keymap_override.display()
            );
            0
        }
        Err(e) => {
            eprintln!("Could not save the calibrated keymap: {e}");
            1
        }
    }
}

fn wait_for_press(
    dev: &mut crate::hid::device::DeviceTransport,
    protected: &HashSet<u8>,
    timeout: Duration,
) -> Option<(u8, u16)> {
    let start = Instant::now();
    let mut resting: Vec<bool> = vec![false; 126];
    let mut seen_rest = false;
    while start.elapsed() < timeout {
        if let Some(values) = read_live_checked(dev) {
            if !seen_rest {
                for v in &values {
                    if *v < 50 {
                        seen_rest = true;
                        break;
                    }
                }
            }
            for idx in 0..126usize {
                if values[idx] < 50 {
                    resting[idx] = true;
                }
            }
            if !seen_rest {
                std::thread::sleep(Duration::from_millis(30));
                continue;
            }
            let mut best: Option<(u8, u16)> = None;
            for idx in 0u8..126 {
                if protected.contains(&idx) || !resting[idx as usize] {
                    continue;
                }
                let v = values[idx as usize];
                if v >= 120 {
                    match best {
                        Some((_, peak)) if peak >= v => {}
                        _ => best = Some((idx, v)),
                    }
                }
            }
            if let Some(hit) = best {
                return Some(hit);
            }
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    None
}

fn wait_for_release(dev: &mut crate::hid::device::DeviceTransport, timeout: Duration) {
    let start = Instant::now();
    while start.elapsed() < timeout {
        match read_live_checked(dev) {
            Some(values) => {
                if values.iter().all(|v| *v < 60) {
                    return;
                }
            }
            None => return,
        }
        std::thread::sleep(Duration::from_millis(30));
    }
}


