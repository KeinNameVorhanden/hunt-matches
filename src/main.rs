//! Match history for Hunt: Showdown 1896, read from the game's log files.
//!
//! Looks for the game folder (a running game, Steam's registry entries, Steam's
//! library list, common library folders on every drive), reads `USER\Game.log`
//! and the backups in `USER\LogBackups`, and writes one HTML page. The logs are
//! only read, nothing in the game folder is changed.

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

mod find;
mod report;
mod scan;
mod win;

const USAGE: &str = "\
hunt-matches [-Path <folder or log>] [-Out <page.html>] [-NoOpen]

  -Path    Where the logs are: the game folder, its USER folder, a folder of
           Game*.log files, or one log file. Found by itself when left out.
           A folder dropped on the program is taken as this.
  -Out     Where the page is written. An existing file of that name is replaced.
  -NoOpen  Write the page without opening it.";

#[allow(clippy::unwrap_used)] // only called with literal patterns
pub(crate) fn pattern(source: &str) -> regex::Regex {
    regex::Regex::new(source).unwrap()
}

fn say(text: &str) {
    println!("[{}] {text}", chrono::Local::now().format("%H:%M:%S"));
}

struct Args {
    path: Option<PathBuf>,
    out: PathBuf,
    open: bool,
}

/// `Ok(None)` means help was requested.
fn arguments() -> Result<Option<Args>, String> {
    let mut args = Args {
        path: None,
        out: std::env::temp_dir().join("hunt-matches.html"),
        open: true,
    };
    let mut given = std::env::args().skip(1);
    while let Some(word) = given.next() {
        match word.trim_start_matches('-').to_lowercase().as_str() {
            "path" if word.starts_with('-') => {
                args.path = Some(given.next().ok_or("-Path needs a folder or a log")?.into())
            }
            "out" if word.starts_with('-') => {
                args.out = given.next().ok_or("-Out needs a file name")?.into()
            }
            "noopen" | "no-open" if word.starts_with('-') => args.open = false,
            "h" | "help" | "?" if word.starts_with('-') || word == "/?" => return Ok(None),
            _ if word.starts_with('-') => {
                return Err(format!("{word} is not an option, see -help"))
            }
            _ => args.path = Some(word.into()),
        }
    }
    Ok(Some(args))
}

/// Logs from `-Path`, or from every game folder found.
fn logs(given: Option<&Path>) -> Result<Vec<PathBuf>, String> {
    const HINT: &str = r#"Pass the game's USER folder: -Path "X:\...\Hunt Showdown 1896\USER""#;
    if let Some(place) = given {
        say(&format!("Logs given: {}", place.display()));
        let logs = find::logs_in(place);
        return if logs.is_empty() {
            Err(format!("No Game*.log in {}. {HINT}", place.display()))
        } else {
            Ok(logs)
        };
    }
    say("Looking for Hunt: Showdown");
    // read every folder that has logs: the old "Hunt Showdown" folder still holds the 2024 ones
    let mut logs = Vec::new();
    let mut seen = Vec::new();
    for place in find::candidates() {
        let spelled = place.to_string_lossy().to_lowercase();
        if seen.contains(&spelled) {
            continue;
        }
        seen.push(spelled);
        let held = find::logs_in(&place);
        if !held.is_empty() {
            say(&format!(
                "Found logs: {} ({} files)",
                place.display(),
                held.len()
            ));
            logs.extend(held);
        }
    }
    if logs.is_empty() {
        return Err(format!("Hunt: Showdown was not found. {HINT}"));
    }
    // candidates can overlap
    Ok(find::unique(logs))
}

/// One log per thread, largest first. Leaves one core free.
fn read(logs: &[PathBuf]) -> Result<Vec<scan::Scanned>, String> {
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let threads = cores.saturating_sub(1).min(logs.len()).max(1);
    say(&format!("Reading on {threads} threads"));
    let mut order: Vec<(&PathBuf, u64)> = logs
        .iter()
        .map(|log| (log, std::fs::metadata(log).map_or(0, |about| about.len())))
        .collect();
    order.sort_by_key(|(_, size)| std::cmp::Reverse(*size));
    let order = &order;
    let next = AtomicUsize::new(0);
    let (results, done) = mpsc::channel();

    std::thread::scope(|scope| {
        for _ in 0..threads {
            let results = results.clone();
            let next = &next;
            scope.spawn(move || {
                while let Some((log, _)) = order.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let name = log
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    if results.send((name, scan::scan_file(log))).is_err() {
                        break;
                    }
                }
            });
        }
        drop(results);

        let began = Instant::now();
        let mut scans = Vec::new();
        let mut found = 0;
        loop {
            match done.recv_timeout(Duration::from_secs(15)) {
                Ok((name, Ok(scan))) => {
                    found += scan.rounds.len();
                    scans.push(scan);
                    say(&format!(
                        "{}/{} {name}: {} matches, {found} so far",
                        scans.len(),
                        logs.len(),
                        scans.last().map_or(0, |scan| scan.rounds.len())
                    ));
                }
                Ok((name, Err(why))) => {
                    // stop the workers from picking up more logs
                    next.store(order.len(), Ordering::Relaxed);
                    return Err(format!("{name}: {why}"));
                }
                Err(RecvTimeoutError::Timeout) => say(&format!(
                    "still reading, {} logs left, elapsed {}s",
                    logs.len() - scans.len(),
                    began.elapsed().as_secs()
                )),
                Err(RecvTimeoutError::Disconnected) => return Ok(scans),
            }
        }
    })
}

fn run(args: &Args) -> Result<(), String> {
    say(&format!(
        "START count the matches in the game's logs, done when the page is written to {}",
        args.out.display()
    ));
    let logs = logs(args.path.as_deref())?;
    let bytes: u64 = logs
        .iter()
        .map(|log| std::fs::metadata(log).map_or(0, |about| about.len()))
        .sum();
    say(&format!(
        "{} log files, {} MB to read",
        logs.len(),
        (bytes + (1 << 19)) >> 20
    ));

    let scans = read(&logs)?;
    let report = report::Report::new(scans)
        .ok_or(format!("no match in any of the {} log files", logs.len()))?;
    say(&format!("All logs read: {} matches", report.played.len()));
    for line in report.lines() {
        println!("{line}");
    }
    for line in report.in_short() {
        say(&line);
    }

    say(&format!("Writing the page: {}", args.out.display()));
    std::fs::write(&args.out, report.page(logs.len()))
        .map_err(|why| format!("{}: {why}", args.out.display()))?;
    if args.open {
        say("Opening the page");
        open::that(&args.out)
            .map_err(|why| format!("the page is written but did not open: {why}"))?;
    }
    Ok(())
}

fn main() -> ExitCode {
    let outcome = match arguments() {
        Ok(None) => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Ok(Some(args)) => run(&args),
        Err(why) => Err(why),
    };
    match outcome {
        Ok(()) => {
            say("DONE ok (exit 0)");
            ExitCode::SUCCESS
        }
        Err(why) => {
            say(&format!("DONE FAILED: {why} (exit 1)"));
            // after a double click the console would close before the error can be read
            if win::owns_console() {
                println!("Press Enter to close.");
                let _ = std::io::stdin().read_line(&mut String::new());
            }
            ExitCode::FAILURE
        }
    }
}
