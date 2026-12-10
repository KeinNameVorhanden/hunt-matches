# hunt-matches

Your match history for Hunt: Showdown 1896: every match, the maps, the modes,
the hours, and how each match ended. Read from the log files the game already
writes. One small program, nothing to install.

[![VirusTotal: 0 of 68 engines flag it](https://img.shields.io/badge/VirusTotal-0%20of%2068%20flag%20it-2ea44f)](https://www.virustotal.com/gui/file/884a0ac6e86801602bec5ab89f1d0ecf15179d99d29b71b94fd7c2bc5c293d34)
[![Latest release](https://img.shields.io/github/v/release/KeinNameVorhanden/hunt-matches?label=download)](https://github.com/KeinNameVorhanden/hunt-matches/releases/latest)
[![Windows 10 and 11](https://img.shields.io/badge/Windows-10%20%7C%2011-0078d4)](#download)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

## Safe to run

| Concern | Answer |
| --- | --- |
| Virus scan | [0 of 68 virus scanners on VirusTotal](https://www.virustotal.com/gui/file/884a0ac6e86801602bec5ab89f1d0ecf15179d99d29b71b94fd7c2bc5c293d34) flag `hunt-matches.exe` (scanned 8 December 2026). |
| The game and the anti-cheat | It only reads files: the game's text logs, plus Steam's registry entries and library list to find them. It never reads or changes the game's memory and never injects anything. The only time it looks at the running game is to ask Windows where `HuntGame.exe` is installed, the same thing Task Manager shows. |
| Internet | None. It sends nothing anywhere. There is no network code in it, and the exe does not even load Windows' network library (`ws2_32.dll`). |
| Your files | It writes exactly one file, the page, into your temp folder. Nothing in the game folder is changed. |
| No exe wanted | Use the [PowerShell script](#no-exe-the-powershell-script) instead. It is plain text you can read, and it writes the same page. |
| Check the file | SHA-256 of the release exe: `884a0ac6e86801602bec5ab89f1d0ecf15179d99d29b71b94fd7c2bc5c293d34`. Compare with `Get-FileHash hunt-matches.exe` in PowerShell. |

![The page, with made-up numbers](docs/page.png)

The numbers in the picture are made up, not from a real player.

## Download

1. Download `hunt-matches.exe` from the [latest release](https://github.com/KeinNameVorhanden/hunt-matches/releases/latest).
2. Double click it. Windows may show "Windows protected your PC" because the
   exe is not code signed. Click "More info", then "Run anyway".
3. The page opens in your browser. That is all.

It finds the game by itself. If it cannot, it says so and waits for Enter. Then
drag the game folder onto `hunt-matches.exe`, or see [Options](#options).

## No exe: the PowerShell script

`hunt-matches.ps1` does the same as the exe and writes the same page. It is
slower (about 5 seconds instead of under one), but every line is readable
before you run it.

1. Download [`hunt-matches.ps1`](https://github.com/KeinNameVorhanden/hunt-matches/releases/latest/download/hunt-matches.ps1)
   or copy the code below into Notepad and save it as `hunt-matches.ps1`.
2. Right click the file and choose "Run with PowerShell" (on Windows 11 it is
   under "Show more options").

If the window closes and no page opens, start it from a PowerShell window to
see the message:

```powershell
powershell -ExecutionPolicy Bypass -File .\hunt-matches.ps1
```

<details>
<summary>Show the whole script (526 lines)</summary>

````powershell
<#
.SYNOPSIS
Match history for Hunt: Showdown 1896, read from the game's log files.

.DESCRIPTION
Looks for the game folder (a running game, Steam's registry entries, Steam's library
list, common library folders on every drive), reads USER\Game.log and the backups in
USER\LogBackups, and writes one HTML page. The logs are only read, nothing in the game
folder is changed. Same result as hunt-matches.exe, see
https://github.com/KeinNameVorhanden/hunt-matches

.PARAMETER Path
Where the logs are: the game folder, its USER folder, a folder of Game*.log files, or
one log file. Found by itself when left out.

.PARAMETER Out
Where the page is written. An existing file of that name is replaced.

.PARAMETER NoOpen
Write the page without opening it.

.EXAMPLE
powershell -ExecutionPolicy Bypass -File hunt-matches.ps1
#>
[CmdletBinding()]
param(
    [string]$Path,
    [string]$Out = (Join-Path $env:TEMP 'hunt-matches.html'),
    [switch]$NoOpen
)

$ErrorActionPreference = 'Stop'

$MapNames = @{
    cemetery = 'Stillwater Bayou'
    civilwar = 'Lawson Delta'
    creek    = 'DeSalle'
    colorado = "Mammon's Gulch"
}
# levels that go through the same lobby states but are not matches
$NotAMatch = 'menu', 'shooting', 'tutorial_scripted'
$TeamNames = @{ 1 = 'Solo'; 2 = 'Duo'; 3 = 'Trio' }
$English = [cultureinfo]::InvariantCulture

# Accepts a log file, a folder of logs, the USER folder or the game folder.
function Get-HuntLogs([string]$place) {
    if (-not $place -or -not (Test-Path -LiteralPath $place)) { return @() }
    if (Test-Path -LiteralPath $place -PathType Leaf) { return @(Get-Item -LiteralPath $place) }
    $folders = $place, (Join-Path $place 'LogBackups'), (Join-Path $place 'USER'), (Join-Path $place 'USER\LogBackups') |
        Where-Object { Test-Path -LiteralPath $_ -PathType Container }
    @($folders | ForEach-Object { Get-ChildItem -LiteralPath $_ -Filter 'Game*.log' -File -ErrorAction SilentlyContinue } |
        Sort-Object FullName -Unique)
}

# Possible game folders, most likely first. The caller keeps the ones that have logs.
function Find-HuntFolders {
    # next to the script, or the working directory
    $PSScriptRoot
    (Get-Location).Path
    # running game: HuntGame.exe sits three levels below the game folder
    foreach ($game in @(Get-Process HuntGame -ErrorAction SilentlyContinue)) {
        $exe = try { $game.Path } catch { $null }  # the anti-cheat can block this
        if ($exe) { Split-Path (Split-Path (Split-Path $exe)) }
    }
    # uninstall entry Steam writes for the game (app id 594650)
    foreach ($hive in 'HKLM:\SOFTWARE', 'HKLM:\SOFTWARE\WOW6432Node', 'HKCU:\Software') {
        (Get-ItemProperty "$hive\Microsoft\Windows\CurrentVersion\Uninstall\Steam App 594650" -ErrorAction SilentlyContinue).InstallLocation
    }
    # Steam install, the libraries it lists, then common library folder names on each drive
    $steam = @(
        (Get-ItemProperty 'HKCU:\Software\Valve\Steam' -ErrorAction SilentlyContinue).SteamPath
        (Get-ItemProperty 'HKLM:\SOFTWARE\WOW6432Node\Valve\Steam' -ErrorAction SilentlyContinue).InstallPath
        (Get-ItemProperty 'HKLM:\SOFTWARE\Valve\Steam' -ErrorAction SilentlyContinue).InstallPath
        if (${env:ProgramFiles(x86)}) { Join-Path ${env:ProgramFiles(x86)} 'Steam' }
        if ($env:ProgramFiles) { Join-Path $env:ProgramFiles 'Steam' }
    ) | Where-Object { $_ }
    $libraries = @($steam)
    foreach ($root in $steam) {
        foreach ($list in 'steamapps\libraryfolders.vdf', 'config\libraryfolders.vdf') {
            $vdf = Join-Path $root $list
            if (-not (Test-Path -LiteralPath $vdf)) { continue }
            $libraries += Select-String -LiteralPath $vdf -Pattern '"path"\s+"([^"]+)"' |
                ForEach-Object { $_.Matches[0].Groups[1].Value -replace '\\\\', '\' }
        }
    }
    foreach ($drive in [System.IO.DriveInfo]::GetDrives() | Where-Object { $_.IsReady -and $_.DriveType -in 'Fixed', 'Removable' }) {
        foreach ($usual in 'SteamLibrary', 'Steam', 'Games\SteamLibrary', 'Games\Steam', 'Program Files (x86)\Steam') {
            $libraries += Join-Path $drive.Name $usual
        }
    }
    foreach ($library in $libraries) {
        $apps = Join-Path $library 'steamapps'
        if (-not (Test-Path -LiteralPath $apps)) { continue }
        # folder name from the manifest, plus the two names the game has had
        $manifest = Join-Path $apps 'appmanifest_594650.acf'
        if (Test-Path -LiteralPath $manifest) {
            $named = Select-String -LiteralPath $manifest -Pattern '"installdir"\s+"([^"]+)"' | Select-Object -First 1
            if ($named) { Join-Path $apps "common\$($named.Matches[0].Groups[1].Value)" }
        }
        Join-Path $apps 'common\Hunt Showdown 1896'
        Join-Path $apps 'common\Hunt Showdown'
    }
}

function Say([string]$text) { Write-Host "[$(Get-Date -Format 'HH:mm:ss')] $text" }

function Encode([string]$text) { [System.Net.WebUtility]::HtmlEncode($text) }

# "27 min" under an hour, "212 h 05 min" above
function Span([double]$seconds) {
    $minutes = [int][math]::Round($seconds / 60)
    if ($minutes -lt 60) { return "$minutes min" }
    '{0} h {1:00} min' -f [math]::Floor($minutes / 60), ($minutes % 60)
}

# whole percent; the rounding mode is explicit because PowerShell 5.1 and 7 round 12.5 differently
function Share([double]$part, [double]$whole) {
    $share = [math]::Round(100 * $part / $whole, [MidpointRounding]::AwayFromZero)
    if ($share -eq 0 -and $part -gt 0) { '<1%' } else { "$share%" }
}

# one bar chart row; bar width is relative to the largest group, $hint becomes a tooltip
function Bar([string]$label, [int]$count, [int]$largest, [string]$note, [string]$hint) {
    $width = [math]::Round(100 * $count / $largest, 1).ToString($English)
    $title = if ($hint) { " title=`"$(Encode $hint)`"" } else { '' }
    # the unknown row is drawn dim
    $row = if ($label -eq 'not in the log') { '<tr class=none>' } else { '<tr>' }
    "$row<th$title>$(Encode $label)</th><td class=bar><i style=`"width:$width%`"></i></td><td class=n>$count</td><td class=note>$(Encode $note)</td></tr>"
}

# rows for one bar chart, from Group-Object output
function Bars($groups, [int]$total, [hashtable]$hints = @{}) {
    $largest = ($groups | Measure-Object Count -Maximum).Maximum
    foreach ($group in $groups) {
        $time = ($group.Group | Measure-Object Seconds -Sum).Sum
        Bar $group.Name $group.Count $largest "$(Share $group.Count $total), $(Span $time)" ($hints[$group.Name])
    }
}

# groups by a property: largest first, ties by name, unknown last
function Tally($rows, [string]$by) {
    @($rows | Group-Object $by | Sort-Object @{ e = { $_.Name -eq 'not in the log' } }, @{ e = 'Count'; Descending = $true }, Name)
}

# tooltip text for each ending
$EndingHints = @{
    'Got out'            = 'The server let you go itself, as it does at an extraction.'
    'Died'               = 'You left the match from a death screen.'
    'Left alive'         = 'You left the match without a death screen.'
    'Left the match'     = 'You left, and that log does not say whether you had died.'
    'Match was over'     = 'The server ended the match for everyone.'
    'Kicked'             = 'The server removed you from the match.'
    'Connection lost'    = 'The game fell back to the menu mid-match and you did not return.'
    'Log ends mid-match' = 'The game crashed, was closed, or is still running.'
}

try {
Say "START count the matches in the game's logs, done when the page is written to $Out"
$logs = @()
if ($Path) {
    Say "Logs given: $Path"
    $logs = @(Get-HuntLogs $Path)
    if ($logs.Count -eq 0) { throw "No Game*.log in $Path. Pass the game's USER folder: -Path `"X:\...\Hunt Showdown 1896\USER`"" }
}
else {
    Say 'Looking for Hunt: Showdown'
    # read every folder that has logs: the old "Hunt Showdown" folder still holds the 2024 ones
    foreach ($place in Find-HuntFolders | Where-Object { $_ } | Select-Object -Unique) {
        $held = @(Get-HuntLogs $place)
        if ($held.Count -eq 0) { continue }
        Say "Found logs: $place ($($held.Count) files)"
        $logs += $held
    }
    if ($logs.Count -eq 0) {
        throw 'Hunt: Showdown was not found. Pass the game''s USER folder: -Path "X:\...\Hunt Showdown 1896\USER"'
    }
    # candidates can overlap
    $logs = @($logs | Sort-Object FullName -Unique)
}
Say "$($logs.Count) log files, $([math]::Round(($logs | Measure-Object Length -Sum).Sum / 1MB)) MB to read"

# Parses one log. Reads 8 MB chunks cut at line ends, finds the relevant lines with
# IndexOf and only runs regexes on those (a regex over the whole text is slow in
# PowerShell 7). Returns one row per match, then one row with How = 'log' for the run.
$scan = {
    param([string]$file, [string[]]$notAMatch)
    $ErrorActionPreference = 'Stop'
    $newline = [char]10
    $ordinal = [StringComparison]::Ordinal
    $english = [cultureinfo]::InvariantCulture
    # Latin-1 is one byte per char, so a chunk can end anywhere; everything parsed is ASCII
    $latin1 = [System.Text.Encoding]::GetEncoding(28591)
    $needles = 'PrepareLevel ', 'entering state eLS_', 'Loading level menu', 'GotoDeepLinkingTarget(',
        "'steam_display' to '#", "'steam_player_group_size' to '", 'Client_OnDisconnect(cause=',
        "Starting UI state machine 'death/StateMachine'"
    # no log line names the mode of a match; the last lobby screen or Steam rich
    # presence string before it is used instead
    $modes = @{
        BountyHuntLobby = 'Bounty Hunt'; BountyClashLobby = 'Bounty Clash'; QuickplayLobby = 'Soul Survivor'
        BountyHunt = 'Bounty Hunt'; BountyClash = 'Bounty Clash'; SoulSurvivor = 'Soul Survivor'
    }
    # line timestamps have no date: pick the day that keeps this one within 12 h of the last
    $place = {
        param([datetime]$last, [string]$time)
        $span = [timespan]::Zero
        if (-not [timespan]::TryParse($time, [ref]$span)) { return $last }
        $now = $last.Date + $span
        $gap = ($now - $last).TotalHours
        if ($gap -lt -12) { $now.AddDays(1) } elseif ($gap -gt 12) { $now.AddDays(-1) } else { $now }
    }
    $row = {
        param($round, [string]$how, [datetime]$until, [int]$offset)
        [pscustomobject]@{
            Began = $round.Began; Offset = $offset; Seconds = [math]::Max(0, [int]($until - $round.Began).TotalSeconds)
            Level = $round.Level; Mode = $round.Mode; Team = $round.Team
            How = $how; Exit = $round.Exit; Died = $round.Died; Rejoined = $round.Rejoined
        }
    }
    # $clock: timestamp of the last parsed line, UTC. $offset: local time minus UTC, minutes
    $clock = $null; $opened = $null; $offset = 0; $stamp = ''
    $level = ''; $lobby = ''; $mode = ''; $team = 0
    # match in progress
    $round = $null; $inGame = $false
    $rest = ''; $first = $true
    $bytes = New-Object byte[] (8MB)
    # ReadWrite sharing: the game keeps Game.log open while it runs
    $stream = New-Object System.IO.FileStream($file, 'Open', 'Read', 'ReadWrite')
    try {
        do {
            $got = $stream.Read($bytes, 0, $bytes.Length)
            $text = $rest + $latin1.GetString($bytes, 0, $got)
            $cut = $text.LastIndexOf($newline) + 1
            # cut at the last newline and carry the rest over, except at EOF
            if ($got -gt 0 -and $cut -gt 0) { $rest = $text.Substring($cut); $text = $text.Substring(0, $cut) }
            else { $rest = '' }
            if ($first) {
                $first = $false
                # Log Started at Mon Sep 28 13:39:06 2026 (UTC+2): local time plus UTC offset
                if ($text.Substring(0, [math]::Min(2000, $text.Length)) -match 'Log Started at \w+\s+(\w+)\s+(\d+) ([\d:]+) (\d{4})(?: \(UTC([+-])(\d{1,2}):?(\d\d)?\))?') {
                    $started = [datetime]::ParseExact("$($Matches[1]) $($Matches[2]) $($Matches[4]) $($Matches[3])", 'MMM d yyyy HH:mm:ss', $english)
                    if ($Matches[5]) { $offset = [int]$Matches[6] * 60 + [int]$Matches[7]; if ($Matches[5] -eq '-') { $offset = -$offset } }
                    $clock = $started.AddMinutes(-$offset)
                }
                # no header: use the date in the backup file name, else the file's creation time
                elseif ($file -match '(\d\d \w{3} \d\d) \((\d\d) (\d\d) (\d\d)\)\.log$') {
                    $clock = [datetime]::ParseExact("$($Matches[1]) $($Matches[2]) $($Matches[3]) $($Matches[4])", 'dd MMM yy HH mm ss', $english)
                }
                else { $clock = (Get-Item -LiteralPath $file).CreationTime }
                $opened = $clock
            }
            $hits = foreach ($needle in $needles) {
                $at = 0
                while (($at = $text.IndexOf($needle, $at, $ordinal)) -ge 0) { $at; $at++ }
            }
            foreach ($at in $hits | Sort-Object) {
                $end = $text.IndexOf($newline, $at)
                if ($end -lt 0) { $end = $text.Length }
                $found = $text.Substring($at, [math]::Min(200, $end - $at))
                $line = $text.LastIndexOf($newline, $at) + 1
                if ($text[$line] -eq '<' -and $line + 9 -le $text.Length) { $clock = & $place $clock ($text.Substring($line + 1, 8)) }

                # 2026 logs quote the level (PrepareLevel 'levels/creek' (client)), older ones do not
                if ($found -cmatch "^PrepareLevel '?([^' \r]+)") { $level = $Matches[1] -replace '^.*/', ''; continue }
                # first argument is Lobby in 2026 logs, Menu in some 2025 logs, Lobbies in 2024
                if ($found -cmatch '^GotoDeepLinkingTarget\(\w+, (\w+)\)' -or $found -cmatch "^'steam_display' to '#(\w+)'") {
                    if ($modes.ContainsKey($Matches[1])) { $mode = $modes[$Matches[1]] }
                    continue
                }
                # group size including yourself
                if ($found -cmatch "^'steam_player_group_size' to '([123])'") { $team = [int]$Matches[1]; continue }
                # menu loading while still in eLS_Game means the connection dropped.
                # Keep the match open, the game offers a reconnect.
                if ($found.StartsWith('Loading level menu', $ordinal)) {
                    if ($inGame) { $round.Lost = $clock; $inGame = $false }
                    continue
                }
                # disconnect reason; (null) is what an extraction looks like
                if ($found -cmatch "^Client_OnDisconnect\(cause=\d+, desc='Remote disconnected: ([^<']*)") {
                    if ($inGame) { $round.Exit = $Matches[1].Trim() }
                    continue
                }
                if ($found.StartsWith('Starting UI', $ordinal)) {
                    if ($inGame) { $round.Died = $true }
                    continue
                }
                if ($found -cnotmatch '^entering state (eLS_\w+)\(\d+\) from (eLS_\w+)\(\d+\) Lobby: (\d+)') { continue }
                if ($Matches[1] -ne 'eLS_Game') {
                    # left the match
                    if ($Matches[2] -eq 'eLS_Game' -and $inGame) {
                        & $row $round 'left' $clock $offset
                        $round = $null; $inGame = $false
                    }
                    continue
                }
                if ($Matches[3] -eq $lobby) {
                    # same lobby id again: reconnect, not a new match
                    if ($round -and -not $inGame) { $round.Rejoined++; $round.Lost = $null; $inGame = $true }
                    continue
                }
                if ($level -in $notAMatch) { continue }
                # previous match still open: end it at its disconnect, or here
                if ($round) {
                    if ($round.Lost) { & $row $round 'lost' $round.Lost $offset } else { & $row $round 'open' $clock $offset }
                }
                $lobby = $Matches[3]
                $round = @{ Began = $clock; Level = $level; Mode = $mode; Team = $team; Exit = ''; Died = $false; Rejoined = 0; Lost = $null }
                $inGame = $true
            }
            # hh:mm:ss of the last line, needed when the log ends mid-match
            # (with a log cut off mid-line that can be the chunk's first line)
            $tail = $text.LastIndexOf("`n<", $ordinal) + 1
            if ($tail -eq 0 -and -not $text.StartsWith('<', $ordinal)) { $tail = -1 }
            if ($tail -ge 0 -and $tail + 9 -le $text.Length) { $stamp = $text.Substring($tail + 1, 8) }
        } while ($got -gt 0)
    }
    finally { $stream.Dispose() }
    if ($stamp) { $clock = & $place $clock $stamp }
    if ($round) {
        if ($round.Lost) { & $row $round 'lost' $round.Lost $offset } else { & $row $round 'open' $clock $offset }
    }
    [pscustomobject]@{ How = 'log'; Began = $opened; Offset = $offset; Seconds = [math]::Max(0, [int]($clock - $opened).TotalSeconds) }
}

# one log per thread, largest first, one core left free
$threads = [math]::Max(1, [math]::Min([Environment]::ProcessorCount - 1, $logs.Count))
Say "Reading on $threads threads"
$pool = [runspacefactory]::CreateRunspacePool(1, $threads)
$pool.Open()
$waiting = New-Object System.Collections.ArrayList
foreach ($log in $logs | Sort-Object Length -Descending) {
    $shell = [powershell]::Create().AddScript($scan).AddArgument($log.FullName).AddArgument($NotAMatch)
    $shell.RunspacePool = $pool
    [void]$waiting.Add(@{ Shell = $shell; Handle = $shell.BeginInvoke(); Name = $log.Name })
}
$read = 0; $found = 0; $began = Get-Date; $spoke = Get-Date
$runs = New-Object System.Collections.ArrayList
$played = try {
    while ($waiting.Count -gt 0) {
        foreach ($job in @($waiting | Where-Object { $_.Handle.IsCompleted })) {
            $rows = @($job.Shell.EndInvoke($job.Handle))  # rethrows errors from the thread
            if ($job.Shell.Streams.Error.Count -gt 0) { throw "$($job.Name): $($job.Shell.Streams.Error[0])" }
            $job.Shell.Dispose()
            $waiting.Remove($job)
            $runs.AddRange(@($rows | Where-Object { $_.How -eq 'log' }))
            $rows = @($rows | Where-Object { $_.How -ne 'log' })
            $read++; $found += $rows.Count; $spoke = Get-Date
            Say "$read/$($logs.Count) $($job.Name): $($rows.Count) matches, $found so far"
            # 2024 logs have no death screen line, so there a missing one does not mean you survived
            $writesDeaths = @($rows | Where-Object { $_.Died }).Count -gt 0
            foreach ($row in $rows) {
                $map = $MapNames[$row.Level]
                if (-not $map) { $map = if ($row.Level) { $row.Level } else { 'unknown' } }
                $ending = if ($row.How -eq 'lost') { 'Connection lost' }
                    elseif ($row.How -eq 'open') { 'Log ends mid-match' }
                    elseif ($row.Exit -eq '(null)') { 'Got out' }
                    elseif ($row.Exit -like 'User requested*') { if ($row.Died) { 'Died' } elseif ($writesDeaths) { 'Left alive' } else { 'Left the match' } }
                    elseif ($row.Exit -like '*Kick*') { 'Kicked' }
                    elseif ($row.Exit) { 'Connection lost' }
                    else { 'Match was over' }
                $local = $row.Began.AddMinutes($row.Offset)
                [pscustomobject]@{
                    Began = $row.Began; Local = $local; Day = $local.Date; Weekday = $local.DayOfWeek
                    Map = $map; Seconds = $row.Seconds; Ending = $ending; Rejoined = $row.Rejoined
                    Mode = if ($row.Mode) { $row.Mode } else { 'not in the log' }
                    Team = if ($TeamNames[$row.Team]) { $TeamNames[$row.Team] } else { 'not in the log' }
                }
            }
        }
        if (((Get-Date) - $spoke).TotalSeconds -ge 15) {
            $spoke = Get-Date
            Say "still reading, $($waiting.Count) logs left, elapsed $([int]((Get-Date) - $began).TotalSeconds)s"
        }
        Start-Sleep -Milliseconds 50
    }
}
finally { $pool.Dispose() }
# the same log can exist in two folders: dedupe by start time
$played = @($played | Sort-Object Began -Unique)
if ($played.Count -eq 0) { throw "no match in any of the $($logs.Count) log files" }
Say "All logs read: $($played.Count) matches"

# One log is one run of the game. Runs less than 30 minutes apart are one session,
# so a crash and restart does not split it.
$runs = @($runs | Sort-Object Began -Unique)
$open = ($runs | Measure-Object Seconds -Sum).Sum
$sessions = New-Object System.Collections.ArrayList
foreach ($run in $runs) {
    $ends = $run.Began.AddSeconds($run.Seconds)
    $last = if ($sessions.Count -gt 0) { $sessions[$sessions.Count - 1] }
    if ($last -and ($run.Began - $last.Until).TotalMinutes -lt 30) {
        if ($ends -gt $last.Until) { $last.Until = $ends; $last.Seconds = ($ends - $last.From).TotalSeconds }
    }
    else { [void]$sessions.Add([pscustomobject]@{ From = $run.Began; Until = $ends; Seconds = $run.Seconds; Day = $run.Began.AddMinutes($run.Offset) }) }
}
$marathon = $sessions | Sort-Object Seconds -Descending | Select-Object -First 1
$marathonMatches = @($played | Where-Object { $_.Began -ge $marathon.From -and $_.Began -le $marathon.Until }).Count

$first = $played[0].Day.ToString('d MMM yyyy', $English)
$last = $played[-1].Day.ToString('d MMM yyyy', $English)
$days = @($played | Group-Object Day).Count
$total = ($played | Measure-Object Seconds -Sum).Sum
$lengths = @($played | Where-Object { $_.Seconds -gt 0 } | ForEach-Object { $_.Seconds } | Sort-Object)
$median = if ($lengths.Count -gt 0) { $lengths[[int][math]::Floor($lengths.Count / 2)] } else { 0 }
$longest = $played | Sort-Object Seconds -Descending | Select-Object -First 1
$maps = Tally $played 'Map'
$modes = Tally $played 'Mode'
$teams = Tally $played 'Team'
$endings = Tally $played 'Ending'
$weekdays = @($played | Group-Object Weekday | Sort-Object { ([int][DayOfWeek]$_.Name + 6) % 7 })
$months = @($played | Group-Object { $_.Day.ToString('yyyy-MM') } | ForEach-Object {
    [pscustomobject]@{ Name = $_.Group[0].Day.ToString('MMM yyyy', $English); Count = $_.Count; Group = $_.Group }
})
$cut = @($played | Where-Object { $_.Ending -in 'Connection lost', 'Log ends mid-match' }).Count
$rejoined = @($played | Where-Object { $_.Rejoined -gt 0 }).Count
$gotOut = @($played | Where-Object { $_.Ending -eq 'Got out' }).Count

foreach ($table in @{ Name = 'Map'; Rows = $maps }, @{ Name = 'Mode'; Rows = $modes }, @{ Name = 'Ending'; Rows = $endings }) {
    $table.Rows | Select-Object @{ n = $table.Name; e = { $_.Name } }, Count,
        @{ n = 'Time'; e = { Span ($_.Group | Measure-Object Seconds -Sum).Sum } } | Format-Table -AutoSize | Out-String |
        ForEach-Object { Write-Host "$($_.Trim())`n" }
}
Say "$(Span $total) in matches, $cut cut short by a lost connection or a crash, $rejoined rejoined"
Say "$(Span ($open - $total)) outside matches, longest of $($sessions.Count) gaming sessions $(Span $marathon.Seconds)"

$matchRows = for ($i = $played.Count - 1; $i -ge 0; $i--) {
    $m = $played[$i]
    $ending = $m.Ending
    if ($m.Rejoined -gt 0) { $ending += ', rejoined' }
    # unknown stays empty in this table, the label would only widen it
    $mode = $m.Mode -replace '^not in the log$', ''
    $team = $m.Team -replace '^not in the log$', ''
    "<tr><td class=n>$($i + 1)</td><td>$($m.Local.ToString('ddd d MMM yyyy', $English))</td>" +
    "<td title=`"$($m.Began.ToString('yyyy-MM-dd HH:mm:ss', $English)) UTC`">$($m.Local.ToString('HH:mm', $English))</td>" +
    "<td>$(Encode $m.Map)</td><td>$(Encode $mode)</td><td>$(Encode $team)</td><td class=n>$(Span $m.Seconds)</td><td>$(Encode $ending)</td></tr>"
}

$page = @"
<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>Hunt: Showdown matches</title>
<style>
:root { color-scheme: dark; }
body { margin: 0 auto; padding: 2rem 1.25rem 4rem; max-width: 56rem; background: #15130f; color: #e6dfd0; font: 16px/1.5 system-ui, "Segoe UI", sans-serif; }
h1 { margin: 0; font-size: 1.6rem; }
h2 { margin: 2.5rem 0 .75rem; font-size: 1.1rem; color: #c9a45c; }
p { margin: .25rem 0 0; color: #9c9483; }
/* 12 places in rows of 4, or of 2 on a phone: no row ends short */
.cards { display: grid; grid-template-columns: repeat(4, 1fr); gap: .75rem; margin-top: 1.5rem; }
.cards div { padding: .9rem 1rem; background: #1f1c16; border: 1px solid #332e24; border-radius: .5rem; }
.cards .wide { grid-column: span 2; }
.cards b { display: block; font-size: 1.5rem; line-height: 1.2; white-space: nowrap; font-variant-numeric: tabular-nums; }
.cards span { color: #9c9483; font-size: .875rem; }
table { width: 100%; border-collapse: collapse; }
th, td { padding: .35rem .5rem; text-align: left; border-bottom: 1px solid #262219; }
th { font-weight: 500; white-space: nowrap; }
thead th { color: #9c9483; font-size: .875rem; }
.n, .note { text-align: right; white-space: nowrap; font-variant-numeric: tabular-nums; }
.note { color: #9c9483; }
.bar { width: 100%; }
.bar i { display: block; min-width: 2px; height: .85rem; background: #c9a45c; border-radius: 2px; }
/* every chart starts its bars at the same place */
body > table { table-layout: fixed; }
body > table th { width: 10.5rem; }
body > table .bar { width: auto; }
body > table .n { width: 3.5rem; }
body > table .note { width: 9.5rem; }
.none th { color: #9c9483; }
.none i { background: #4a4437; }
th[title] { cursor: help; text-decoration: underline dotted #6b6558; text-underline-offset: .2em; }
summary { cursor: pointer; color: #c9a45c; margin: 2.5rem 0 .75rem; font-size: 1.1rem; font-weight: 600; }
details { overflow-x: auto; }
details td { white-space: nowrap; }
/* on a phone the bar gets a line of its own, or the label and the figures leave it no room */
@media (max-width: 40rem) {
  .cards { grid-template-columns: repeat(2, 1fr); }
  body > table, body > table tbody { display: block; }
  body > table tr { display: flex; flex-wrap: wrap; align-items: baseline; padding: .35rem 0; border-bottom: 1px solid #262219; }
  body > table th, body > table td { padding: 0 .5rem; border: 0; }
  body > table th { flex: 1; }
  body > table .n, body > table .note { width: auto; }
  body > table .bar { order: 1; flex-basis: 100%; padding-top: .3rem; }
}
</style></head><body>
<h1>Hunt: Showdown matches</h1>
<p>$first to $last, read from $($logs.Count) log files. The game keeps only its recent logs, so this is not a lifetime total.</p>
<p>A match is timed from entering the map to leaving it; days and times are the PC's own. The longest of $($sessions.Count) gaming sessions (runs of the game less than half an hour apart) began on $($marathon.Day.ToString('ddd d MMM yyyy', $English)) at $($marathon.Day.ToString('HH:mm', $English)) and held $marathonMatches matches.</p>
<div class="cards">
<div><b>$($played.Count)</b><span>matches</span></div>
<div><b>$([math]::Round($total / 3600)) h</b><span>in matches</span></div>
<div><b>$([math]::Round(($open - $total) / 3600)) h</b><span>in menu</span></div>
<div><b>$days</b><span>days played</span></div>
<div><b>$($sessions.Count)</b><span>sessions</span></div>
<div><b>$(Span $marathon.Seconds)</b><span>longest session</span></div>
<div><b>$(Span $median)</b><span>typical match</span></div>
<div><b>$(Span $longest.Seconds)</b><span>longest match</span></div>
<div class="wide"><b>$(Encode $maps[0].Name)</b><span>top map</span></div>
<div><b>$(Encode (Share $gotOut $played.Count))</b><span>got out</span></div>
<div><b>$(($played.Count / $days).ToString('0.0', $English))</b><span>matches per day</span></div>
</div>
<h2>Maps</h2>
<table>$((Bars $maps $played.Count) -join "`n")</table>
<h2>Modes</h2>
<table>$((Bars $modes $played.Count) -join "`n")</table>
<h2>Team</h2>
<table>$((Bars $teams $played.Count) -join "`n")</table>
<h2>How the matches ended</h2>
<table>$((Bars $endings $played.Count $EndingHints) -join "`n")</table>
<h2>Weekdays</h2>
<table>$((Bars $weekdays $played.Count) -join "`n")</table>
<h2>Months</h2>
<table>$((Bars $months $played.Count) -join "`n")</table>
<details><summary>Every match ($($played.Count))</summary>
<table><thead><tr><th class="n">#</th><th>Day</th><th>Start</th><th>Map</th><th>Mode</th><th>Team</th><th class="n">Length</th><th>End</th></tr></thead>
$($matchRows -join "`n")
</table></details>
</body></html>
"@
Say "Writing the page: $Out"
Set-Content -LiteralPath $Out -Value $page -Encoding UTF8
if (-not $NoOpen) { Say 'Opening the page'; Invoke-Item -LiteralPath $Out }
Say 'DONE ok (exit 0)'
}
catch {
    Say "DONE FAILED: $($_.Exception.Message) (exit 1)"
    exit 1
}
````

</details>

## What is on the page

- Matches, hours in matches, hours in menu, days played
- Gaming sessions and the longest one, typical (median) and longest match
- Share of matches you got out of, matches per day, your most played map
- Bar charts for maps, modes, team size, how the matches ended, weekdays and months
- A table of every match: day, start time, map, mode, team, length and ending

## Options

```
hunt-matches [-Path <folder or log>] [-Out <page.html>] [-NoOpen]
```

The script takes the same options.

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

I have only run it against my own Steam install on one PC. The fallbacks for
other setups are there but untested. Line formats changed between 2024, 2025
and 2026 and the tool knows those three. If Crytek changes them again, matches
will go missing until this is updated. The tooltips on the endings need a
mouse, so on a phone they do not show.

<details>
<summary>How it finds the game</summary>

In this order, and every folder that turns out to contain logs is used:

1. the folder the program is in, and the current folder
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

</details>

<details>
<summary>How the numbers are worked out</summary>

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
"In menu" is the time the game was open minus the time in matches, so queue
and loading screens count there too.

If the same log exists in two places, its matches are counted once. Two
matches are the same if they started in the same second.

</details>

<details>
<summary>Speed</summary>

My logs are 177 files, 1268 MB together, the largest one 277 MB. The exe gets
through them in about 0.3 seconds on a 16 core CPU with the files in the disk
cache, the script in about 5 seconds. Both read each log on its own thread, in
8 MB chunks, and leave one core free. Most of a log is of no interest, so a
plain text search picks out the few lines that matter and only those get
parsed.

</details>

<details>
<summary>Building the exe from source</summary>

You need Rust 1.82 or newer with the MSVC toolchain.

```powershell
cargo build --release
cargo test
```

The exe is `target\release\hunt-matches.exe`. `.cargo\config.toml` links the C
runtime statically, which is why the result runs on a PC without the VC++
redistributable. A build of your own will not have the same SHA-256 as the
release, the build is not reproducible.

The tests run the parser over a made-up evening in the real line formats: a
rejoin, a match across midnight, a lost connection, a shooting range visit and
a log that ends mid-match.

</details>

## Not affiliated

This is a fan project. It is not made, endorsed or supported by Crytek. Hunt:
Showdown is a trademark of Crytek GmbH.

## License

MIT, see [LICENSE](LICENSE).
