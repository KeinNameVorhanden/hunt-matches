//! Totals over all logs, for the console tables and the HTML page.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use chrono::{Datelike, Duration, NaiveDateTime, Weekday};

use crate::scan::{How, Round, Scanned};

/// Label for a value the log does not contain.
const UNKNOWN: &str = "not in the log";
/// Page template, `@name@` placeholders are filled in by [`Report::page`].
const PAGE: &str = include_str!("page.html");

/// Tooltip text for each ending.
const ENDINGS: [(&str, &str); 8] = [
    (
        "Got out",
        "The server let you go itself, as it does at an extraction.",
    ),
    ("Died", "You left the match from a death screen."),
    ("Left alive", "You left the match without a death screen."),
    (
        "Left the match",
        "You left, and that log does not say whether you had died.",
    ),
    ("Match was over", "The server ended the match for everyone."),
    ("Kicked", "The server removed you from the match."),
    (
        "Connection lost",
        "The game fell back to the menu mid-match and you did not return.",
    ),
    (
        "Log ends mid-match",
        "The game crashed, was closed, or is still running.",
    ),
];

#[derive(Debug)]
pub struct Played {
    /// In UTC.
    pub began: NaiveDateTime,
    /// By the PC's own clock.
    pub local: NaiveDateTime,
    pub map: String,
    pub mode: &'static str,
    pub team: &'static str,
    pub seconds: i64,
    pub ending: &'static str,
    pub rejoined: u32,
}

impl Played {
    /// `writes_deaths`: 2024 logs have no death screen line, so in those a
    /// missing death screen does not mean you survived.
    fn new(round: Round, writes_deaths: bool) -> Played {
        let map = match round.level.as_str() {
            "cemetery" => "Stillwater Bayou",
            "civilwar" => "Lawson Delta",
            "creek" => "DeSalle",
            "colorado" => "Mammon's Gulch",
            "" => "unknown",
            level => level,
        };
        let ending = match round.how {
            How::Lost => "Connection lost",
            How::Open => "Log ends mid-match",
            How::Left if round.exit == "(null)" => "Got out",
            How::Left if round.exit.starts_with("User requested") && round.died => "Died",
            How::Left if round.exit.starts_with("User requested") && writes_deaths => "Left alive",
            How::Left if round.exit.starts_with("User requested") => "Left the match",
            How::Left if round.exit.contains("Kick") => "Kicked",
            How::Left if round.exit.is_empty() => "Match was over",
            How::Left => "Connection lost",
        };
        Played {
            began: round.began,
            local: round.began + Duration::minutes(round.offset),
            map: map.to_owned(),
            mode: if round.mode.is_empty() {
                UNKNOWN
            } else {
                round.mode
            },
            team: match round.team {
                1 => "Solo",
                2 => "Duo",
                3 => "Trio",
                _ => UNKNOWN,
            },
            seconds: round.seconds,
            ending,
            rejoined: round.rejoined,
        }
    }
}

/// Runs of the game less than 30 minutes apart count as one session, so a
/// crash and restart does not split it.
#[derive(Debug)]
struct Session {
    from: NaiveDateTime,
    until: NaiveDateTime,
    /// When it began by the PC's own clock.
    local: NaiveDateTime,
}

impl Session {
    fn seconds(&self) -> i64 {
        (self.until - self.from).num_seconds()
    }
}

#[derive(Debug)]
struct Group<'a> {
    name: String,
    matches: Vec<&'a Played>,
}

impl Group<'_> {
    fn seconds(&self) -> i64 {
        self.matches.iter().map(|played| played.seconds).sum()
    }
}

/// Groups in key order.
fn grouped<'a, K: Ord>(
    played: &'a [Played],
    key: impl Fn(&Played) -> K,
    name: impl Fn(&Played) -> String,
) -> Vec<Group<'a>> {
    let mut groups: BTreeMap<K, Group<'a>> = BTreeMap::new();
    for one in played {
        groups
            .entry(key(one))
            .or_insert_with(|| Group {
                name: name(one),
                matches: Vec::new(),
            })
            .matches
            .push(one);
    }
    groups.into_values().collect()
}

/// Groups by name: largest first, ties by name, unknown last.
fn tally<'a>(played: &'a [Played], name: impl Fn(&Played) -> &str) -> Vec<Group<'a>> {
    let mut groups = grouped(
        played,
        |one| name(one).to_owned(),
        |one| name(one).to_owned(),
    );
    groups.sort_by_key(|group| {
        (
            group.name == UNKNOWN,
            std::cmp::Reverse(group.matches.len()),
            group.name.to_lowercase(),
        )
    });
    groups
}

/// "27 min" under an hour, "212 h 05 min" above.
#[allow(clippy::cast_possible_truncation)] // minutes of playtime, nowhere near i64::MAX
fn span(seconds: i64) -> String {
    let minutes = (seconds as f64 / 60.0).round_ties_even() as i64;
    if minutes < 60 {
        format!("{minutes} min")
    } else {
        format!("{} h {:02} min", minutes / 60, minutes % 60)
    }
}

#[allow(clippy::cast_possible_truncation)] // same
fn hours(seconds: i64) -> i64 {
    (seconds as f64 / 3600.0).round_ties_even() as i64
}

#[allow(clippy::cast_possible_truncation)] // 0 to 100
fn share(part: usize, whole: usize) -> String {
    let share = (100.0 * part as f64 / whole as f64).round() as i64;
    if share == 0 && part > 0 {
        "<1%".to_owned()
    } else {
        format!("{share}%")
    }
}

/// HTML escaping.
fn encode(text: &str) -> String {
    let mut safe = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            '<' => safe.push_str("&lt;"),
            '>' => safe.push_str("&gt;"),
            '&' => safe.push_str("&amp;"),
            '"' => safe.push_str("&quot;"),
            '\'' => safe.push_str("&#39;"),
            other => safe.push(other),
        }
    }
    safe
}

/// Table rows for one bar chart. Bar width is relative to the largest group.
fn bars(groups: &[Group], total: usize) -> String {
    let largest = groups
        .iter()
        .map(|group| group.matches.len())
        .max()
        .unwrap_or(1);
    let rows: Vec<String> = groups
        .iter()
        .map(|group| {
            let count = group.matches.len();
            let width = (1000.0 * count as f64 / largest as f64).round_ties_even() / 10.0;
            // the unknown row is drawn dim
            let row = if group.name == UNKNOWN { "<tr class=none>" } else { "<tr>" };
            let title = ENDINGS
                .iter()
                .find(|(ending, _)| *ending == group.name)
                .map(|(_, hint)| format!(" title=\"{}\"", encode(hint)))
                .unwrap_or_default();
            format!(
                "{row}<th{title}>{}</th><td class=bar><i style=\"width:{width}%\"></i></td><td class=n>{count}</td><td class=note>{}</td></tr>",
                encode(&group.name),
                encode(&format!("{}, {}", share(count, total), span(group.seconds()))),
            )
        })
        .collect();
    rows.join("\n")
}

#[derive(Debug)]
pub struct Report {
    /// Deduplicated, oldest first.
    pub played: Vec<Played>,
    sessions: Vec<Session>,
    /// Seconds the game was open.
    open: i64,
}

impl Report {
    /// None when the logs hold no match at all.
    pub fn new(scans: Vec<Scanned>) -> Option<Report> {
        let mut played = Vec::new();
        let mut runs = Vec::new();
        for scan in scans {
            let writes_deaths = scan.rounds.iter().any(|round| round.died);
            runs.push(scan.run);
            played.extend(
                scan.rounds
                    .into_iter()
                    .map(|round| Played::new(round, writes_deaths)),
            );
        }
        // the same log can exist in two folders: dedupe by start time
        played.sort_by_key(|one| one.began);
        played.dedup_by_key(|one| one.began);
        if played.is_empty() {
            return None;
        }
        // same for runs
        runs.sort_by_key(|run| run.began);
        runs.dedup_by_key(|run| run.began);
        let mut sessions: Vec<Session> = Vec::new();
        for run in &runs {
            let ends = run.began + Duration::seconds(run.seconds);
            match sessions.last_mut() {
                Some(last) if run.began - last.until < Duration::minutes(30) => {
                    last.until = last.until.max(ends)
                }
                _ => sessions.push(Session {
                    from: run.began,
                    until: ends,
                    local: run.began + Duration::minutes(run.offset),
                }),
            }
        }
        Some(Report {
            played,
            sessions,
            open: runs.iter().map(|run| run.seconds).sum(),
        })
    }

    fn total(&self) -> i64 {
        self.played.iter().map(|one| one.seconds).sum()
    }

    /// Longest session, the earliest one on a tie.
    fn marathon(&self) -> Option<&Session> {
        self.sessions
            .iter()
            .rev()
            .max_by_key(|session| session.seconds())
    }

    /// Console tables.
    pub fn lines(&self) -> Vec<String> {
        let played = &self.played;
        let mut lines = Vec::new();
        let tables = [
            ("Map", tally(played, |one| &one.map)),
            ("Mode", tally(played, |one| one.mode)),
            ("Ending", tally(played, |one| one.ending)),
        ];
        for (title, groups) in tables {
            let wide = groups
                .iter()
                .map(|group| group.name.len())
                .chain([title.len()])
                .max()
                .unwrap_or(0);
            lines.push(format!("{title:<wide$} Count Time"));
            lines.push(format!("{:<wide$} ----- ----", "-".repeat(title.len())));
            lines.extend(groups.iter().map(|group| {
                format!(
                    "{:<wide$} {:>5} {}",
                    group.name,
                    group.matches.len(),
                    span(group.seconds())
                )
            }));
            lines.push(String::new());
        }
        lines
    }

    /// The two summary lines printed after the tables.
    pub fn in_short(&self) -> [String; 2] {
        let cut = self
            .played
            .iter()
            .filter(|one| matches!(one.ending, "Connection lost" | "Log ends mid-match"))
            .count();
        let rejoined = self.played.iter().filter(|one| one.rejoined > 0).count();
        let longest = self.marathon().map_or(0, Session::seconds);
        [
            format!("{} in matches, {cut} cut short by a lost connection or a crash, {rejoined} rejoined", span(self.total())),
            format!(
                "{} outside matches, longest of {} gaming sessions {}",
                span(self.open - self.total()),
                self.sessions.len(),
                span(longest)
            ),
        ]
    }

    /// `logs` is the number of log files read.
    pub fn page(&self, logs: usize) -> String {
        let played = &self.played;
        let count = played.len();
        let total = self.total();
        let day = "%-d %b %Y";
        let (Some(first), Some(last)) = (played.first(), played.last()) else {
            return String::new();
        };
        let days = grouped(played, |one| one.local.date(), |_| String::new()).len();
        let mut lengths: Vec<i64> = played
            .iter()
            .map(|one| one.seconds)
            .filter(|seconds| *seconds > 0)
            .collect();
        lengths.sort_unstable();
        let typical = lengths.get(lengths.len() / 2).copied().unwrap_or(0);
        let longest = played.iter().map(|one| one.seconds).max().unwrap_or(0);
        let got_out = played.iter().filter(|one| one.ending == "Got out").count();
        let maps = tally(played, |one| &one.map);
        let weekdays = grouped(
            played,
            |one| one.local.weekday().num_days_from_monday(),
            |one| weekday(one.local.weekday()).to_owned(),
        );
        let months = grouped(
            played,
            |one| (one.local.year(), one.local.month()),
            |one| one.local.format("%b %Y").to_string(),
        );

        let mut rows = String::new();
        for (index, one) in played.iter().enumerate().rev() {
            // unknown stays empty in this table, the label would only widen it
            let known = |word: &'static str| if word == UNKNOWN { "" } else { word };
            let rejoined = if one.rejoined > 0 { ", rejoined" } else { "" };
            let _ = writeln!(
                rows,
                "<tr><td class=n>{}</td><td>{}</td><td title=\"{} UTC\">{}</td><td>{}</td><td>{}</td><td>{}</td><td class=n>{}</td><td>{}{rejoined}</td></tr>",
                index + 1,
                one.local.format("%a %-d %b %Y"),
                one.began.format("%Y-%m-%d %H:%M:%S"),
                one.local.format("%H:%M"),
                encode(&one.map),
                encode(known(one.mode)),
                encode(known(one.team)),
                span(one.seconds),
                encode(one.ending),
            );
        }

        let marathon = self.marathon();
        let held = marathon.map_or(0, |session| {
            played
                .iter()
                .filter(|one| one.began >= session.from && one.began <= session.until)
                .count()
        });
        let figures: [(&str, String); 24] = [
            ("first", first.local.format(day).to_string()),
            ("last", last.local.format(day).to_string()),
            ("logs", logs.to_string()),
            ("sessions", self.sessions.len().to_string()),
            (
                "session_day",
                marathon
                    .map(|session| session.local.format("%a %-d %b %Y").to_string())
                    .unwrap_or_default(),
            ),
            (
                "session_time",
                marathon
                    .map(|session| session.local.format("%H:%M").to_string())
                    .unwrap_or_default(),
            ),
            ("session_matches", held.to_string()),
            ("session_length", span(marathon.map_or(0, Session::seconds))),
            ("matches", count.to_string()),
            ("in_matches", hours(total).to_string()),
            ("in_menu", hours(self.open - total).to_string()),
            ("typical", span(typical)),
            ("longest", span(longest)),
            ("got_out", encode(&share(got_out, count))),
            ("days", days.to_string()),
            ("per_day", format!("{:.1}", count as f64 / days as f64)),
            (
                "top_map",
                maps.first()
                    .map(|group| encode(&group.name))
                    .unwrap_or_default(),
            ),
            ("maps", bars(&maps, count)),
            ("modes", bars(&tally(played, |one| one.mode), count)),
            ("teams", bars(&tally(played, |one| one.team), count)),
            ("endings", bars(&tally(played, |one| one.ending), count)),
            ("weekdays", bars(&weekdays, count)),
            ("months", bars(&months, count)),
            ("rows", rows.trim_end().to_owned()),
        ];
        figures
            .iter()
            .fold(PAGE.to_owned(), |page, (name, figure)| {
                page.replace(&format!("@{name}@"), figure)
            })
    }
}

fn weekday(day: Weekday) -> &'static str {
    match day {
        Weekday::Mon => "Monday",
        Weekday::Tue => "Tuesday",
        Weekday::Wed => "Wednesday",
        Weekday::Thu => "Thursday",
        Weekday::Fri => "Friday",
        Weekday::Sat => "Saturday",
        Weekday::Sun => "Sunday",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::tests::{scan, A_NIGHT};

    /// 2024 format, no death screen lines.
    const NO_DEATH_SCREENS: &str = "\
Log Started at Fri Dec  4 20:00:00 2026 (UTC+1)
<19:05:00> [CryNetwork] ==== PrepareLevel levels/creek ====
<19:05:30> [Hunt Online] [CG] CGameLobby::EnterState() entering state eLS_Game(7) from eLS_Loading(12) Lobby: 700
<19:20:30> CPlayerManager::Client_OnDisconnect(cause=17, desc='Remote disconnected: User requested to leave mission<ReasonType>1')
<19:20:31> [Hunt Online] [CG] CGameLobby::EnterState() entering state eLS_Leaving(10) from eLS_Game(7) Lobby: 700
";
    /// Current format: one death, then one match left alive.
    const WITH_DEATH_SCREENS: &str = "\
Log Started at Thu Dec  3 20:00:00 2026 (UTC+1)
<19:05:00> [CryNetwork] ==== PrepareLevel 'levels/creek' (client) ====
<19:05:30> [Hunt Online] [CG] CGameLobby::EnterState() entering state eLS_Game(7) from eLS_Loading(12) Lobby: 800
<19:10:00> Starting UI state machine 'death/StateMachine'...
<19:10:30> CPlayerManager::Client_OnDisconnect(cause=17, desc='Remote disconnected: User requested to leave mission<ReasonType>1')
<19:10:31> [Hunt Online] [CG] CGameLobby::EnterState() entering state eLS_Leaving(10) from eLS_Game(7) Lobby: 800
<19:30:00> [CryNetwork] ==== PrepareLevel 'levels/creek' (client) ====
<19:30:30> [Hunt Online] [CG] CGameLobby::EnterState() entering state eLS_Game(7) from eLS_Loading(12) Lobby: 801
<19:40:30> CPlayerManager::Client_OnDisconnect(cause=17, desc='Remote disconnected: User requested to leave mission<ReasonType>1')
<19:40:31> [Hunt Online] [CG] CGameLobby::EnterState() entering state eLS_Leaving(10) from eLS_Game(7) Lobby: 801
";

    fn report(scans: Vec<Scanned>) -> Report {
        Report::new(scans).unwrap_or_else(|| panic!("no matches"))
    }

    #[test]
    fn left_alive_needs_a_log_with_death_screens() {
        let both = report(vec![
            scan(NO_DEATH_SCREENS, "Game.log"),
            scan(WITH_DEATH_SCREENS, "Game.log"),
        ]);
        let endings: Vec<&str> = both.played.iter().map(|one| one.ending).collect();
        assert_eq!(endings, ["Died", "Left alive", "Left the match"]);
    }

    #[test]
    fn duplicate_log_is_counted_once() {
        let once = report(vec![scan(A_NIGHT, "Game.log")]);
        let twice = report(vec![
            scan(A_NIGHT, "Game.log"),
            scan(A_NIGHT, "Game copy.log"),
        ]);
        assert_eq!(twice.played.len(), 4);
        assert_eq!(twice.in_short(), once.in_short());
        // 2 h 27 min 30 s open, 1 h 45 min 33 s of it in the four matches
        assert_eq!(
            once.in_short()[1],
            "42 min outside matches, longest of 1 gaming sessions 2 h 28 min"
        );
    }

    #[test]
    fn page_uses_local_time() {
        let page = report(vec![scan(A_NIGHT, "Game.log")]).page(1);
        // 22:31 UTC is 23:31 at UTC+1, and the match begun at 23:50 UTC belongs to the next day
        assert!(page.contains("<td>Sat 5 Dec 2026</td><td title=\"2026-12-05 22:31:30 UTC\">23:31</td><td>DeSalle</td><td>Bounty Clash</td><td>Duo</td><td class=n>1 h 09 min</td><td>Got out, rejoined</td>"), "{page}");
        assert!(page.contains("<td>Sun 6 Dec 2026</td><td title=\"2026-12-05 23:50:30 UTC\">00:50</td><td>Stillwater Bayou</td><td>Soul Survivor</td><td>Duo</td><td class=n>20 min</td><td>Died</td>"), "{page}");
        assert_eq!(
            page.matches('@').count(),
            1,
            "placeholder left unfilled (the one @ that stays is @media)"
        );
    }
}
