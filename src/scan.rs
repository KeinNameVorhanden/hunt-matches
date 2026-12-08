//! Parses one log file into matches.
//!
//! Logs get large (the biggest one I have is 277 MB) and almost every line is
//! irrelevant, so the file is read in 8 MB chunks and Aho-Corasick picks out
//! the few lines that matter. Regexes only run on those.

use std::io::{self, Read};
use std::path::Path;
use std::sync::LazyLock;

use aho_corasick::{AhoCorasick, MatchKind};
use chrono::{DateTime, Duration, Local, NaiveDateTime, NaiveTime};
use memchr::{memchr, memmem, memrchr};
use regex::bytes::Regex;

/// Read chunk size.
const PIECE: usize = 8 * 1024 * 1024;
/// Levels that go through the same lobby states but are not matches.
const NOT_A_MATCH: [&str; 3] = ["menu", "shooting", "tutorial_scripted"];

/// Search strings. [`Reader::line`] matches on the index, so keep the order in sync.
const NEEDLES: [&str; 8] = [
    "PrepareLevel ",
    "entering state eLS_",
    "Loading level menu",
    "GotoDeepLinkingTarget(",
    "'steam_display' to '#",
    "'steam_player_group_size' to '",
    "Client_OnDisconnect(cause=",
    "Starting UI state machine 'death/StateMachine'",
];

#[allow(clippy::unwrap_used)] // literal patterns
static FINDER: LazyLock<AhoCorasick> = LazyLock::new(|| {
    AhoCorasick::builder()
        .match_kind(MatchKind::LeftmostFirst)
        .build(NEEDLES)
        .unwrap()
});

#[allow(clippy::unwrap_used)] // literal patterns
fn pattern(source: &str) -> Regex {
    Regex::new(source).unwrap()
}

/// `Log Started at Mon Sep 28 13:39:06 2026 (UTC+2)`: local time plus UTC offset.
static HEADER: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?i-u)Log Started at \w+\s+(\w+)\s+(\d+) ([\d:]+) (\d{4})(?: \(UTC([+-])(\d{1,2}):?(\d\d)?\))?",
    )
});
/// `Game Build(41) 28 Sep 26 (13 39 06).log`: same timestamp, from the backup file name.
static BACKUP_NAME: LazyLock<regex::Regex> =
    LazyLock::new(|| crate::pattern(r"(?i)(\d\d \w{3} \d\d) \((\d\d) (\d\d) (\d\d)\)\.log$"));
/// 2026 logs quote the level (`PrepareLevel 'levels/creek' (client)`), older ones do not.
static LEVEL: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?-u)^PrepareLevel '?([^' \r]+)"));
static STATE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"(?-u)^entering state (eLS_\w+)\(\d+\) from (eLS_\w+)\(\d+\) Lobby: (\d+)")
});
/// First argument is `Lobby` in 2026 logs, `Menu` in some 2025 logs, `Lobbies` in 2024.
static SCREEN: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?-u)^GotoDeepLinkingTarget\(\w+, (\w+)\)"));
static DISPLAY: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?-u)^'steam_display' to '#(\w+)'"));
static TEAM: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?-u)^'steam_player_group_size' to '([123])'"));
static EXIT: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"(?-u)^Client_OnDisconnect\(cause=\d+, desc='Remote disconnected: ([^<']*)")
});

/// How the lobby state machine left the match.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    /// The lobby moved out of eLS_Game.
    Left,
    /// Menu loaded mid-match (connection lost) and no rejoin followed.
    Lost,
    /// Still running when the log ended or the next match started.
    Open,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Round {
    /// UTC, like the line timestamps.
    pub began: NaiveDateTime,
    /// Local time offset from UTC in minutes.
    pub offset: i64,
    pub seconds: i64,
    /// Level id, e.g. `creek`.
    pub level: String,
    /// Empty when unknown.
    pub mode: &'static str,
    /// Group size including yourself, 0 when unknown.
    pub team: u8,
    pub how: How,
    /// Disconnect reason from the server. `(null)` is what an extraction looks like.
    pub exit: String,
    /// Death screen was shown.
    pub died: bool,
    /// Number of reconnects.
    pub rejoined: u32,
}

/// One log file is one run of the game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub began: NaiveDateTime,
    pub offset: i64,
    pub seconds: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scanned {
    pub rounds: Vec<Round>,
    pub run: Run,
}

/// Match in progress.
#[derive(Debug)]
struct Playing {
    began: NaiveDateTime,
    level: String,
    mode: &'static str,
    team: u8,
    exit: String,
    died: bool,
    rejoined: u32,
    /// Set while disconnected, cleared on rejoin.
    lost: Option<NaiveDateTime>,
}

/// No log line names the mode of a match. What the log does have is the lobby
/// screen that was opened and the Steam rich presence string, so the last of
/// those before the match counts.
fn mode_of(word: &[u8]) -> Option<&'static str> {
    const MODES: [(&str, &str); 6] = [
        ("BountyHuntLobby", "Bounty Hunt"),
        ("BountyClashLobby", "Bounty Clash"),
        ("QuickplayLobby", "Soul Survivor"),
        ("BountyHunt", "Bounty Hunt"),
        ("BountyClash", "Bounty Clash"),
        ("SoulSurvivor", "Soul Survivor"),
    ];
    MODES
        .iter()
        .find(|(id, _)| word.eq_ignore_ascii_case(id.as_bytes()))
        .map(|(_, name)| *name)
}

/// Byte to char, fine because everything parsed here is ASCII.
fn text_of(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| char::from(*byte)).collect()
}

/// Line timestamps have no date. Pick the day that puts this one within 12 h
/// of the previous line.
fn place(last: NaiveDateTime, clock: &[u8]) -> NaiveDateTime {
    let Ok(time) = NaiveTime::parse_from_str(&text_of(clock), "%H:%M:%S") else {
        return last;
    };
    let now = last.date().and_time(time);
    let gap = now - last;
    if gap < Duration::hours(-12) {
        now + Duration::days(1)
    } else if gap > Duration::hours(12) {
        now - Duration::days(1)
    } else {
        now
    }
}

/// Start of the log in UTC and the local offset in minutes. Taken from the
/// header line, else from the backup file name, else from the file's creation time.
fn opened(head: &[u8], name: &str, created: NaiveDateTime) -> (NaiveDateTime, i64) {
    if let Some(found) = HEADER.captures(head) {
        let part = |index: usize| {
            found
                .get(index)
                .map(|part| text_of(part.as_bytes()))
                .unwrap_or_default()
        };
        let written = format!("{} {} {} {}", part(1), part(2), part(4), part(3));
        if let Ok(local) = NaiveDateTime::parse_from_str(&written, "%b %d %Y %H:%M:%S") {
            let minutes =
                part(6).parse::<i64>().unwrap_or(0) * 60 + part(7).parse::<i64>().unwrap_or(0);
            let offset = if part(5) == "-" { -minutes } else { minutes };
            return (local - Duration::minutes(offset), offset);
        }
    }
    if let Some(found) = BACKUP_NAME.captures(name) {
        let written = format!("{} {} {} {}", &found[1], &found[2], &found[3], &found[4]);
        if let Ok(local) = NaiveDateTime::parse_from_str(&written, "%d %b %y %H %M %S") {
            return (local, 0);
        }
    }
    (created, 0)
}

/// Parser state.
#[derive(Debug)]
struct Reader {
    /// Timestamp of the last parsed line, UTC.
    clock: NaiveDateTime,
    offset: i64,
    level: String,
    lobby: Vec<u8>,
    mode: &'static str,
    team: u8,
    round: Option<Playing>,
    in_game: bool,
    /// `hh:mm:ss` of the last line seen, needed when the log ends mid-match.
    stamp: Option<Vec<u8>>,
    rounds: Vec<Round>,
}

impl Reader {
    fn close(&mut self, how: How, until: NaiveDateTime) {
        let Some(round) = self.round.take() else {
            return;
        };
        self.rounds.push(Round {
            began: round.began,
            offset: self.offset,
            seconds: (until - round.began).num_seconds().max(0),
            level: round.level,
            mode: round.mode,
            team: round.team,
            how,
            exit: round.exit,
            died: round.died,
            rejoined: round.rejoined,
        });
    }

    /// Ends an unfinished match at the disconnect if there was one, else at the current line.
    fn close_unfinished(&mut self) {
        match self.round.as_ref().and_then(|round| round.lost) {
            Some(lost) => self.close(How::Lost, lost),
            None => self.close(How::Open, self.clock),
        }
    }

    /// `text` must end on a line boundary.
    fn feed(&mut self, text: &[u8]) {
        for hit in FINDER.find_iter(text) {
            let at = hit.start();
            let end = memchr(b'\n', &text[at..]).map_or(text.len(), |length| at + length);
            let found = &text[at..end.min(at + 200)];
            let line = memrchr(b'\n', &text[..at]).map_or(0, |before| before + 1);
            if text[line] == b'<' && line + 9 <= text.len() {
                self.clock = place(self.clock, &text[line + 1..line + 9]);
            }
            self.line(hit.pattern().as_usize(), found);
        }
        // last timestamped line of the chunk; with tiny chunks that can be its first line
        let tail = memmem::rfind(text, b"\n<")
            .map(|newline| newline + 1)
            .or(text.starts_with(b"<").then_some(0));
        if let Some(clock) = tail.and_then(|tail| text.get(tail + 1..tail + 9)) {
            self.stamp = Some(clock.to_vec());
        }
    }

    /// `found` starts at the search string, `needle` is its index in NEEDLES.
    fn line(&mut self, needle: usize, found: &[u8]) {
        match needle {
            0 => {
                if let Some(level) = LEVEL.captures(found) {
                    let path = &level[1];
                    let name = memrchr(b'/', path).map_or(path, |slash| &path[slash + 1..]);
                    self.level = text_of(name);
                }
            }
            1 => self.lobby_state(found),
            // menu loading while still in eLS_Game means the connection dropped.
            // Keep the match open, the game offers a reconnect.
            2 => {
                if self.in_game {
                    if let Some(round) = self.round.as_mut() {
                        round.lost = Some(self.clock);
                    }
                    self.in_game = false;
                }
            }
            3 | 4 => {
                let screen = if needle == 3 {
                    SCREEN.captures(found)
                } else {
                    DISPLAY.captures(found)
                };
                if let Some(mode) = screen.and_then(|screen| mode_of(&screen[1])) {
                    self.mode = mode;
                }
            }
            5 => {
                if let Some(size) = TEAM.captures(found) {
                    self.team = size[1][0] - b'0';
                }
            }
            6 => {
                if let (Some(exit), true, Some(round)) =
                    (EXIT.captures(found), self.in_game, self.round.as_mut())
                {
                    round.exit = text_of(&exit[1]).trim().to_owned();
                }
            }
            _ => {
                if let (true, Some(round)) = (self.in_game, self.round.as_mut()) {
                    round.died = true;
                }
            }
        }
    }

    fn lobby_state(&mut self, found: &[u8]) {
        let Some(state) = STATE.captures(found) else {
            return;
        };
        if &state[1] != b"eLS_Game" {
            // left the match
            if &state[2] == b"eLS_Game" && self.in_game {
                self.close(How::Left, self.clock);
                self.in_game = false;
            }
            return;
        }
        if state[3] == self.lobby[..] {
            // same lobby id again: reconnect, not a new match
            if let (false, Some(round)) = (self.in_game, self.round.as_mut()) {
                round.rejoined += 1;
                round.lost = None;
                self.in_game = true;
            }
            return;
        }
        if NOT_A_MATCH
            .iter()
            .any(|level| self.level.eq_ignore_ascii_case(level))
        {
            return;
        }
        self.close_unfinished();
        self.lobby = state[3].to_vec();
        self.round = Some(Playing {
            began: self.clock,
            level: self.level.clone(),
            mode: self.mode,
            team: self.team,
            exit: String::new(),
            died: false,
            rejoined: 0,
            lost: None,
        });
        self.in_game = true;
    }
}

/// `read` may return short, so loop until the buffer is full or EOF.
fn read_piece(input: &mut impl Read, buffer: &mut [u8]) -> io::Result<usize> {
    let mut filled = 0;
    while filled < buffer.len() {
        match input.read(&mut buffer[filled..])? {
            0 => break,
            got => filled += got,
        }
    }
    Ok(filled)
}

/// Chunk size is a parameter so the tests can use tiny chunks.
fn scan_in_pieces(
    mut input: impl Read,
    name: &str,
    created: NaiveDateTime,
    piece: usize,
) -> io::Result<Scanned> {
    let mut buffer = vec![0u8; piece];
    let mut rest: Vec<u8> = Vec::new();
    let mut reader: Option<Reader> = None;
    let mut began = created;
    loop {
        let got = read_piece(&mut input, &mut buffer)?;
        let mut text = std::mem::take(&mut rest);
        text.extend_from_slice(&buffer[..got]);
        // cut at the last newline and carry the rest over, except at EOF
        if got > 0 {
            if let Some(newline) = memrchr(b'\n', &text) {
                rest = text.split_off(newline + 1);
            }
        }
        let reader = reader.get_or_insert_with(|| {
            let (clock, offset) = opened(&text[..text.len().min(2000)], name, created);
            began = clock;
            Reader {
                clock,
                offset,
                level: String::new(),
                lobby: Vec::new(),
                mode: "",
                team: 0,
                round: None,
                in_game: false,
                stamp: None,
                rounds: Vec::new(),
            }
        });
        reader.feed(&text);
        if got == 0 {
            break;
        }
    }
    let Some(mut reader) = reader else {
        return Ok(Scanned {
            rounds: Vec::new(),
            run: Run {
                began,
                offset: 0,
                seconds: 0,
            },
        });
    };
    if let Some(stamp) = reader.stamp.take() {
        reader.clock = place(reader.clock, &stamp);
    }
    reader.close_unfinished();
    let run = Run {
        began,
        offset: reader.offset,
        seconds: (reader.clock - began).num_seconds().max(0),
    };
    Ok(Scanned {
        rounds: reader.rounds,
        run,
    })
}

/// Works while the game is running: it keeps `Game.log` open for writing but
/// does not lock out readers.
pub fn scan_file(path: &Path) -> io::Result<Scanned> {
    let file = std::fs::File::open(path)?;
    let created = file
        .metadata()
        .and_then(|about| about.created())
        .map_or_else(
            |_| Local::now().naive_local(),
            |when| DateTime::<Local>::from(when).naive_local(),
        );
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    scan_in_pieces(file, &name, created, PIECE)
}

#[cfg(test)]
pub(crate) mod tests {
    use chrono::NaiveDate;

    use super::*;

    /// Real line formats, made-up evening: a match with a reconnect, one across
    /// midnight in the 2025 format, one lost connection, a shooting range visit
    /// and a match the log ends in.
    pub(crate) const A_NIGHT: &str = "\
Log Started at Sat Dec  5 23:30:00 2026 (UTC+1)
<22:30:05> GotoDeepLinkingTarget(Lobby, BountyClashLobby)
<22:30:06> [Discord] Setting rich presence key 'steam_player_group_size' to '2'
<22:31:00> [CryNetwork] ==== PrepareLevel 'levels/creek' (client) ====
<22:31:30> [Hunt Online] [CG] CGameLobby::EnterState() entering state eLS_Game(7) from eLS_Loading(12) Lobby: 111
<22:50:00> ============================ Loading level menu ============================
<22:52:00> [CryNetwork] ==== PrepareLevel 'levels/creek' (client) ====
<22:53:00> [Hunt Online] [CG] CGameLobby::EnterState() entering state eLS_Game(7) from eLS_Loading(12) Lobby: 111
<23:40:00> CPlayerManager::Client_OnDisconnect(cause=17, desc='Remote disconnected: (null)<ReasonType>6') : reasonType='MissionRequested'
<23:40:00> [EAC] Client disconnected by server. Cause : MissionRequested. Reason: Remote disconnected: (null).
<23:40:01> [Hunt Online] [CG] CGameLobby::EnterState() entering state eLS_Leaving(10) from eLS_Game(7) Lobby: 111
<23:40:10> ============================ Loading level menu ============================
<23:49:00> GotoDeepLinkingTarget(Menu, QuickplayLobby)
<23:50:00> [CryNetwork] ==== PrepareLevel levels/cemetery ====
<23:50:30> [Hunt Online] [CG] CGameLobby::EnterState() entering state eLS_Game(7) from eLS_Loading(12) Lobby: 222
<00:10:00> Starting UI state machine 'death/StateMachine'...
<00:10:30> CPlayerManager::Client_OnDisconnect(cause=17, desc='Remote disconnected: User requested to leave mission<ReasonType>1') : reasonType='UserRequested'
<00:10:31> [Hunt Online] [CG] CGameLobby::EnterState() entering state eLS_Leaving(10) from eLS_Game(7) Lobby: 222
<00:20:00> [CryNetwork] ==== PrepareLevel 'levels/colorado' (client) ====
<00:20:30> [Hunt Online] [CG] CGameLobby::EnterState() entering state eLS_Game(7) from eLS_Loading(12) Lobby: 333
<00:30:30> CPlayerManager::Client_OnDisconnect(cause=1, desc='Remote disconnected: Malformed packet<ReasonType>0') : reasonType='Unknown'
<00:30:31> ============================ Loading level menu ============================
<00:40:00> [CryNetwork] ==== PrepareLevel 'levels/shooting' (client) ====
<00:40:30> [Hunt Online] [CG] CGameLobby::EnterState() entering state eLS_Game(7) from eLS_Loading(12) Lobby: 444
<00:41:00> [Hunt Online] [CG] CGameLobby::EnterState() entering state eLS_Leaving(10) from eLS_Game(7) Lobby: 444
<00:50:00> [CryNetwork] ==== PrepareLevel 'levels/civilwar' (client) ====
<00:50:30> [Hunt Online] [CG] CGameLobby::EnterState() entering state eLS_Game(7) from eLS_Loading(12) Lobby: 555
<00:57:30> the last line before the game crashed
";

    pub(crate) fn at(day: u32, hour: u32, minute: u32, second: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, day)
            .and_then(|date| date.and_hms_opt(hour, minute, second))
            .unwrap_or_default()
    }

    pub(crate) fn scan(text: &str, name: &str) -> Scanned {
        scan_in_pieces(text.as_bytes(), name, at(1, 0, 0, 0), PIECE)
            .unwrap_or_else(|why| panic!("{why}"))
    }

    #[test]
    fn parses_a_whole_evening() {
        let night = scan(A_NIGHT, "Game.log");
        let rounds = &night.rounds;
        assert_eq!(
            rounds.len(),
            4,
            "shooting range must not count, the reconnect must not split: {rounds:?}"
        );

        // reconnect continues the same match
        assert_eq!(
            (rounds[0].began, rounds[0].seconds),
            (at(5, 22, 31, 30), 68 * 60 + 31)
        );
        assert_eq!(
            (rounds[0].how, rounds[0].exit.as_str(), rounds[0].rejoined),
            (How::Left, "(null)", 1)
        );
        assert_eq!(
            (rounds[0].level.as_str(), rounds[0].mode, rounds[0].team),
            ("creek", "Bounty Clash", 2)
        );

        // across midnight, 2025 line formats
        assert_eq!(
            (rounds[1].began, rounds[1].seconds),
            (at(5, 23, 50, 30), 20 * 60 + 1)
        );
        assert_eq!(
            (rounds[1].level.as_str(), rounds[1].mode, rounds[1].died),
            ("cemetery", "Soul Survivor", true)
        );

        // no reconnect: ends at the disconnect
        assert_eq!((rounds[2].how, rounds[2].seconds), (How::Lost, 10 * 60 + 1));
        // log ends mid-match: ends at the last line
        assert_eq!(
            (rounds[3].how, rounds[3].seconds, rounds[3].began),
            (How::Open, 7 * 60, at(6, 0, 50, 30))
        );

        assert_eq!(
            night.run,
            Run {
                began: at(5, 22, 30, 0),
                offset: 60,
                seconds: 2 * 3600 + 27 * 60 + 30
            }
        );
    }

    #[test]
    fn chunk_size_does_not_change_the_result() {
        let whole = scan(A_NIGHT, "Game.log");
        for piece in [200, 333, 1024] {
            let pieces = scan_in_pieces(A_NIGHT.as_bytes(), "Game.log", at(1, 0, 0, 0), piece)
                .unwrap_or_else(|why| panic!("{why}"));
            assert_eq!(pieces, whole, "chunk size {piece}");
        }
    }

    #[test]
    fn missing_header_falls_back_to_file_name() {
        let headless = "\
<10:05:00> [CryNetwork] ==== PrepareLevel 'levels/creek' (client) ====
<10:05:30> [Hunt Online] [CG] CGameLobby::EnterState() entering state eLS_Game(7) from eLS_Loading(12) Lobby: 666
<10:20:31> [Hunt Online] [CG] CGameLobby::EnterState() entering state eLS_Leaving(10) from eLS_Game(7) Lobby: 666
";
        let named = scan(headless, "Game Build(1) 07 Dec 26 (10 00 00).log");
        assert_eq!(named.rounds[0].began, at(7, 10, 5, 30));
        // no header and no date in the name: file creation time
        let nameless = scan(headless, "Game.log");
        assert_eq!(nameless.rounds[0].began, at(1, 10, 5, 30));
    }
}
