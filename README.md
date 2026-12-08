# hunt-matches

Hunt: Showdown 1896 has no match history. The game does write a log file every
time it runs though, and those logs say when you entered a map, which map it
was and how you left it. This tool reads all the logs it can find and turns
them into one page: how many matches you played, on which maps, in which
modes, how long they took and how they ended.

It is a single exe for Windows. It only reads the logs, it does not touch the
game, its memory or its files, so there is nothing here the anti-cheat could
care about. You can run it while the game is open.

![The page with made-up data](docs/page.png)

The numbers in the picture are generated, not mine.

## Download and run

Get `hunt-matches.exe` from the
[latest release](https://github.com/KeinNameVorhanden/hunt-matches/releases/latest)
and double click it. It looks for the game, reads the logs, writes
`hunt-matches.html` into your temp folder and opens it in your browser. On my
PC that takes well under a second.

The exe is not code signed, so Windows SmartScreen may complain the first time.
"More info", then "Run anyway".

Needs 64-bit Windows 10 or 11. Nothing else has to be installed.

If it cannot find the game it says so and waits for Enter, so the window does
not vanish with the message. In that case point it at the folder yourself, see
[Options](#options). Dropping the game folder or a single log file onto the exe
works too.

## Is the exe safe

Fair question for an unsigned exe from a stranger. What I can offer:

- The release file has the SHA-256
  `884a0ac6e86801602bec5ab89f1d0ecf15179d99d29b71b94fd7c2bc5c293d34`.
  Check yours with `Get-FileHash hunt-matches.exe` in PowerShell.
- [VirusTotal report for that file](https://www.virustotal.com/gui/file/884a0ac6e86801602bec5ab89f1d0ecf15179d99d29b71b94fd7c2bc5c293d34):
  0 of 68 engines flagged it when it was scanned on 8 December 2026.
- It never opens a network connection. None of its dependencies is a
  networking library, and the exe does not even import Windows' socket library
  (`ws2_32.dll`), which you can check with any PE viewer. The only thing it
  starts is your browser, with the local page.
- It reads `Game*.log` files, the registry keys Steam writes, and Steam's
  `libraryfolders.vdf`. It writes exactly one file, the page.
- The source is about 1500 lines of Rust in `src/`, tests included. Read it, then build it
  yourself (see [Building](#building)). A build of your own will not have the
  same hash as the release, the build is not reproducible.

## What is on the page

- Matches, hours in matches, hours in menu, queue and loading
- Longest gaming session, typical (median) and longest match
- Share of matches you got out of, days played, matches per day played
- Bar charts for maps, modes, team size, how the matches ended, weekdays and months
- A table of every single match with day, start time, map, mode, team, length and ending

The same totals for maps, modes and endings are printed to the console:

```
Map              Count Time
---              ----- ----
Stillwater Bayou    32 11 h 57 min
DeSalle             31 13 h 09 min
Mammon's Gulch      23 7 h 55 min
Lawson Delta        22 8 h 30 min

Mode          Count Time
----          ----- ----
Bounty Hunt      86 37 h 29 min
Bounty Clash     14 2 h 28 min
Soul Survivor     8 1 h 34 min

Ending          Count Time
------          ----- ----
Died               51 13 h 54 min
Got out            47 21 h 31 min
Connection lost     4 2 h 17 min
Left alive          4 2 h 15 min
Left the match      2 1 h 34 min

[20:07:22] 41 h 31 min in matches, 4 cut short by a lost connection or a crash, 0 rejoined
[20:07:22] 14 h 31 min outside matches, longest of 25 gaming sessions 3 h 48 min
```

## Options

```
hunt-matches [-Path <folder or log>] [-Out <page.html>] [-NoOpen]
```

`-Path` is where the logs are. It takes the game folder, its `USER` folder, any
folder with `Game*.log` files in it, or one log file. Without it the tool
searches on its own.

`-Out` is where the page goes. The default is `%TEMP%\hunt-matches.html`. An
existing file with that name is overwritten.

`-NoOpen` writes the page without opening the browser.

```powershell
.\hunt-matches.exe -Path "D:\SteamLibrary\steamapps\common\Hunt Showdown 1896"
.\hunt-matches.exe -Path "D:\old logs" -Out "$HOME\Desktop\hunt.html" -NoOpen
```

The last line of output is `DONE ok (exit 0)` or `DONE FAILED: <reason> (exit 1)`,
and the exit code matches, in case you want to call it from a script.

## How it finds the game

In this order, and every folder that turns out to contain logs is used:

1. the folder the exe is in, and the current folder
2. a running `HuntGame.exe`
3. the uninstall entry Steam writes to the registry for app 594650
4. Steam's install path from the registry or under Program Files, and every library listed in `libraryfolders.vdf`
5. `SteamLibrary`, `Steam`, `Games\SteamLibrary` and so on, on every fixed or removable drive

In each Steam library it looks for the folder named in the game's manifest and
for both names the game has had, `Hunt Showdown 1896` and `Hunt Showdown`. If
you still have the old folder from before the 1896 update, its logs are read as
well. That is where my 2024 matches came from.

The logs themselves are `USER\Game.log` (the current or last run) and
everything in `USER\LogBackups`.

## How the numbers are worked out

A match starts at the line where the lobby enters `eLS_Game` and ends where it
leaves that state. Shooting range and tutorial go through the same states and
are skipped by their level name.

If the menu loads while the lobby is still in the match, the connection
dropped. The match stays open, and if the same lobby id shows up again you
rejoined and it carries on as one match. If it never shows up again, the match
ends at the disconnect and counts as "Connection lost".

The ending comes from the disconnect reason the server sends, plus whether a
death screen was opened during the match:

| Ending | What the log said |
| --- | --- |
| Got out | The server ended your session itself. That is what an extraction looks like. |
| Died | You left from a death screen. |
| Left alive | You left and there was no death screen. |
| Left the match | You left, in a log that never writes death screens (2024). |
| Match was over | The lobby closed without a disconnect reason. |
| Kicked | The server removed you. |
| Connection lost | Dropped to the menu mid-match and no rejoin, or an unexpected disconnect reason. |
| Log ends mid-match | Crash, the game was killed, or it is still running. |

I checked the first two against my own logs before trusting them. Of 208
sessions the server ended itself, 166 had no death screen. Of 263 matches I
left myself, 262 came after a death screen.

The mode is not written anywhere per match. What the log has is the lobby
screen you opened last and the status Steam was told to show, so the tool
takes the last of those before the match began.

Times in the log are UTC with no date, only `hh:mm:ss`. The header of each log
has the local start time and the UTC offset, and from there every line is
placed on the day that keeps it within 12 hours of the line before. Days and
times on the page are your PC's local time. Hover a start time for UTC.

One log is one run of the game. Runs less than 30 minutes apart count as one
gaming session, so a crash and restart does not end your evening on paper.
"In menu, queue and loading" is the time the game was open minus the time in
matches.

If the same log exists in two places, its matches are counted once. Two
matches are the same if they started in the same second.

## What it cannot tell you

- Anything older than the logs you still have. The game only keeps a limited
  number of backups in `LogBackups`, so this is not a lifetime total. The page
  says which dates it covers.
- Kills, bounty, MMR, who you played with or against. None of it is in the log.
- The mode of every match. Some logs have no lobby screen line before a match.
  Those show up as "not in the log". Same for team size in older logs.
- Whether you survived, for logs from 2024. They do not have the death screen
  line, so leaving shows as "Left the match".
- Whether "Got out" was a clean extraction. It means the server ended your
  session itself. About one in five of those in my logs had a death screen
  earlier in the match.

Other things worth knowing: I have only run it against my own Steam install on
one PC. The fallbacks for other setups are there but untested. Line formats
changed between 2024, 2025 and 2026 and the tool knows those three. If Crytek
changes them again, matches will go missing until this is updated. The
tooltips on the endings need a mouse, so on a phone they do not show.

## Speed

My logs are 177 files, 1268 MB together, the largest one 277 MB. The exe gets
through them in about 0.3 seconds on a 16 core CPU with the files in the disk
cache. It reads each log on its own thread, in 8 MB chunks, and leaves one core
free. Most of a log is of no interest, so a multi-pattern search picks out the
few lines that matter and only those get parsed.

## Building

You need Rust 1.82 or newer with the MSVC toolchain.

```powershell
cargo build --release
```

The exe is `target\release\hunt-matches.exe`. `.cargo\config.toml` links the C
runtime statically, which is why the result runs on a PC without the VC++
redistributable.

```powershell
cargo test
```

The tests run the parser over a made-up evening in the real line formats: a
rejoin, a match across midnight, a lost connection, a shooting range visit and
a log that ends mid-match.

## Not affiliated

This is a fan project. It is not made, endorsed or supported by Crytek. Hunt:
Showdown is a trademark of Crytek GmbH.

## License

MIT, see [LICENSE](LICENSE).
