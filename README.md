# zone

**Your iPhone dictations, voice notes and meeting transcripts, on your computer and inside your AI agents.**

`zone` is the computer side of [Zone](https://apps.apple.com/app/id6830955448), a free on-device
voice dictation keyboard and app for iPhone ([its source](https://github.com/zaydiscold/zone-voice)). Pair once by scanning a QR code. After that every
dictation, note and meeting transcript lands in a SQLite library on your computer a few seconds
after you make it, over any network, end to end encrypted, with no account and no Zone server.

One small program (about 7 MB, Rust) is all of it: the background service, a command line, an MCP
server for agents, and a local history page. It runs on **macOS, Windows and Linux**.

<p align="center">
  <img src="docs/media/agent.gif" width="88%" alt="Claude Code asked what was said on Wednesday between noon and 5pm, answering from the zone MCP">
</p>

- **For your agents:** an MCP server with seven tools, ten ready prompts, a few resources and a built-in skill. `zone install`
  registers it with every AI client it finds: Claude Code (every profile), Codex and the ChatGPT desktop
  app, Cursor, Antigravity, Hermes, Gemini CLI, Zed, VS Code, Windsurf, Warp and a dozen more. Then ask
  "what did I say about the lease on Wednesday afternoon", or "work through my voice notes from newest to
  oldest". `zone agents off` turns every one of those connections off at once.
- **For you:** `zone open` for a local history page, and a command line to list, search and export.
- **Three ways in:** Link (automatic, any network), Flash (no network at all: the phone flashes color codes
  at your webcam), and the Zone backup folder in iCloud Drive, OneDrive or Dropbox.

<p align="center">
  <img src="docs/media/cli.gif" width="88%" alt="zone stats, zone list and zone search in a terminal">
</p>

> **Getting the iPhone side.** In Zone 1.0.5 or later, open Settings > Computers (Beta) > Pair a computer
> and scan the QR code on your computer. You can also [import a backup folder](#the-three-ways-items-arrive).
> What the phone sends, and the switches it has for each computer, are under
> [On the phone](#on-the-phone-what-is-sent-and-the-switches-for-each-computer).
> Every example in this README uses a made-up library.

## Flash: your library, straight off the screen

No Wi-Fi, no internet, no cable. The phone shows a fast stream of codes, three QR codes stacked in the red,
green and blue light of every picture, with a short retro sweep between them. The computer's camera reads
them in a local page and your library assembles itself tile by tile. Every code is encrypted with a key only
your phone and computer share, so filming the screen gets nobody anything. [How it works](#flash-sync-with-no-network).

<p align="center">
  <img src="docs/media/phone-color-flash.gif" width="26%" alt="The Zone iPhone app showing color Flash codes with a retro wave sweep between them">
  &nbsp;
  <img src="docs/media/flash-page.gif" width="70%" alt="The zone Flash page: the camera reads the codes and a mosaic of the library fills in">
</p>

The wire format between phone and computer is in [PROTOCOL.md](PROTOCOL.md).

## What works today, and what does not

| | State |
| --- | --- |
| Link with a real iPhone | Works. A real iPhone 15 Pro paired with a Mac sent a library of 1,764 items in about a second, starting on the relay and moving to a direct connection, and new dictations followed within seconds. Tested on Wi-Fi; cellular and strict company networks are not tested yet. |
| Link across computers | A stand-in phone on a Mac paired with Windows 10 over real iroh: direct, relay only, and found by endpoint id alone. |
| Backup folder import | Works with real Zone backups and synthetic ones. |
| MCP server, command line, web page | Works on macOS, Windows and Linux. Every push runs the whole test suite on all three (Windows on x64 and ARM64), including a full MCP conversation over stdio and registering with each AI client. On macOS, registration was also checked against the real config files of 20 AI clients. |
| Flash, black and white and color | Tested with pictures and recordings from the iPhone app's own code, and a simulated webcam. **Not yet tested with a real phone held up to a real camera**, so how it copes with glare, blur and distance is still unknown. |
| Clips (text sent from the phone) | The computer's side works and is tested with a stand-in phone. A clip with accents, Japanese and an emoji reached the real clipboard exactly: on a Mac from a zone started by launchd (`pbcopy`), on Windows 10 (`clip.exe`), and on Linux under a virtual X11 display (`xclip`, `xsel`). The iPhone app's side (Settings > Computers > Send text to your computer, a share sheet action and a Shortcut) was tested in the iOS simulator against a real zone: clips arrived in 0.2 to 1.4 seconds. **Not yet sent from a real iPhone.** Wayland's `wl-copy` is written and has not been run. |
| Downloads and one-line installs | Each published [release](https://github.com/zaydiscold/zone-mcp/releases) has a universal Mac command-line program and builds for Windows and Linux (ARM64 for Windows from 0.1.4 on, which is also the first with a Mac disk image). The installers take the latest published release and verify the archive against its SHA-256 checksums before installing. What each version has is under [Versions](#versions). |
| Windows | x64 and ARM64 downloads with a native notification-area menu. See [Windows](#windows). |
| Linux | The whole test suite passes in a Debian container (arm64), Link over iroh and `install.sh` included. **Not run on a real Linux desktop** yet, so `zone install` (the systemd unit) is untested there. |

## Install

zone runs on macOS, Windows and Linux. For the command line on Mac or Linux, or the tray app and command line on Windows, run the installer for your system. It runs under your user account.

**macOS and Linux**

```sh
curl -fsSL https://raw.githubusercontent.com/zaydiscold/zone-mcp/main/install.sh | sh
```

**Windows** (PowerShell)

```powershell
irm https://raw.githubusercontent.com/zaydiscold/zone-mcp/main/install.ps1 | iex
```

<!-- mac-app -->
**Mac menu bar app.** Download [Zone.dmg](https://github.com/zaydiscold/zone-mcp/releases/latest/download/Zone.dmg), drag Zone to Applications, and open it. The app includes `zone` and walks you through pairing your phone. Already paired? Open Zone to use your existing library.
<!-- /mac-app -->

The script downloads the latest [release](https://github.com/zaydiscold/zone-mcp/releases) for your
computer, checks it against the release's `SHA256SUMS`, and puts `zone` in `~/.local/bin`
(on Windows `%LOCALAPPDATA%\Zone\bin`, which it adds to your PATH). It changes nothing else. To read
it first, open [install.sh](install.sh) or [install.ps1](install.ps1). To choose the folder or the
version, set `ZONE_INSTALL_DIR` or `ZONE_VERSION` before running it.

Then:

```sh
zone install     # start zone every time you log in, and register it with the AI clients it finds
zone pair        # show the code to scan with Zone on your iPhone
zone open        # see your transcriptions in the browser
```

The first two change your computer on purpose. `zone install` adds a login item and writes one
`zone` entry into the settings of each AI client it finds (see [Use it from an AI
agent](#use-it-from-an-ai-agent) for exactly where). To try zone without either, run `zone serve` in
a terminal and register a client by hand.

`zone install` needs no admin rights: it writes a launchd user agent on macOS, a systemd user unit
on Linux and a per-user Run entry on Windows (`--no-mcp` skips the AI clients). On macOS and
Linux the login item also starts zone again, ten seconds later, if anything but `zone uninstall`
(or the system itself) stops it. `zone doctor` checks the setup and says how to fix anything that
is off. To run zone by hand instead: `zone serve`.

### Updating

```sh
zone update            # is a newer zone out? If so, download it, check it and swap it in
zone update --check    # only say
```

| zone came from | To update it |
|---|---|
| The install script | `zone update`, or run the script again. Both install the latest published release, checked against that release's `SHA256SUMS`. |
| `cargo install` | `cargo install --locked --force --git https://github.com/zaydiscold/zone-mcp zone`. It builds `main` as it is that day. |
| Zone for Mac | Download the new `Zone.dmg` and replace the app: its Settings say when one is out. The zone the app keeps for agents and the terminal can also be updated by itself with `zone update`, and the app leaves a newer one alone. |
| Homebrew | Each release includes a `zone.rb` formula for maintainers of their own taps. |

zone never installs an update by itself. `zone update` and `zone doctor` ask GitHub once, when you
run them, which release is the latest, and while the web page is open zone asks at most twice a
day and the page tells you once when a newer one is out (`ZONE_NO_UPDATE_CHECK=1` turns all of
that off). With no page open and no command run, zone asks nobody. When GitHub's API will not
answer (it allows sixty questions an hour from one address), zone asks the website instead.

After an update, the new version is the one that runs:

- A zone that starts at login is restarted by the install script (launchd, systemd, and on
  Windows its launcher).
- On macOS and Linux a zone that is running also looks at its own program file every few
  seconds. When another version has taken its place, it stops and starts that one, so a `zone
  serve` in a terminal, or the zone that Zone for Mac started, does not go on running the old
  version. zone 0.1.3 and earlier did not do this: updated while running, they keep running
  until they are stopped and started once.
- A page that is open loads the new page by itself.
- An AI client starts `zone mcp` again for each session, from the same path, so its next session
  uses the new version. A session that is open keeps the old one until it ends, which is safe:
  older and newer versions read and write the same library.
- `zone status` and `zone doctor` name the version that is running whenever it is not the one on
  disk.

The 0.1.5 Mac app, disk image, and standalone command-line program are signed with
Developer ID and notarized by Apple. Gatekeeper checks the standalone program online on first launch.

### Versions

`zone --version` says which one you have. The install script and `zone update` install the latest
published release, which can be behind this README: the README describes `main`.

| Version | What it added |
| --- | --- |
| 0.1.3 | Link, Flash in black and white and in color, the backup folder, clips, the history page, and six MCP tools (no `get_meeting`). |
| 0.1.4 (preview) | MCP prompts and resources, `zone prompts`, the agents switch (`zone agents`), `zone mcp config`, the Windows tray and ARM64 build, Raycast, the Mac disk image. |
| [0.1.5](CHANGELOG.md) | Includes the preview. Click a transcript line to play a meeting, resume interrupted transfers, search by speaker and time with `get_meeting`, and read surrounding lines. Older offline copies no longer overwrite newer changes. |

An iPhone on Zone 1.0.7 works with every one of them: a zone ignores what a newer phone sends that
it does not know. What an older zone lacks is in the right-hand column. To run what is on `main`
before it is released, build [from source](#from-source).

### From source

You need Rust 1.91 or newer.

```sh
cargo install --locked --git https://github.com/zaydiscold/zone-mcp zone
```

or from a checkout:

```sh
git clone https://github.com/zaydiscold/zone-mcp && cd zone-mcp
cargo build --release
mkdir -p ~/.local/bin
cp target/release/zone ~/.local/bin/zone.new && mv -f ~/.local/bin/zone.new ~/.local/bin/zone   # or anywhere on your PATH
```

The copy goes in beside the old program and is then moved into its place, and that matters on
macOS when you build again later: copying straight over a `zone` that has run makes macOS kill
the new one as it starts (`zsh: killed`, exit 137), because the file changed under its code
signature. The install script and `zone update` do the same move.

Use the [Zone Raycast extension](raycast-extension/) on Windows or macOS to search transcriptions, paste the latest clip, and mark notes done. The extension is available from source.

### Windows

Run the PowerShell installer above, then `zone install`. The **Z beside the clock** opens
your library. Windows may put it under **Show hidden icons**. Right-click it for recent
transcriptions to copy, the last meeting, Flash, pairing, and agent access. The Developer menu
has connected apps, copyable MCP settings, diagnostics, logs, versions, restart, and updates.
To reopen a tray you quit, run `zone-tray.exe`. The receiver keeps working when the menu closes.

**Upgrading from 0.1.3 or earlier?** Run the PowerShell installer from this README once.
Those versions have an older installer built into `zone update` that installs only
`zone.exe`. The current installer also installs the tray and replaces the old VBScript
login entry when it belongs to this copy. Future updates use `zone update`.

Zone uses a per-user login entry and a windowless launcher. `zone stop` pauses the receiver,
`zone start` resumes it, and `zone uninstall` removes the login entry and closes the receiver
and tray. Your library stays on disk. For a source build, run `cargo build --release` with
the MSVC toolchain and copy `zone.exe`, `zonew.exe`, and `zone-tray.exe` from
`target\release` into the same folder on your PATH.

If the web page's usual port (47813) is taken by another program, zone picks a free one and
`zone status` shows which. `zone open` always uses the right one.

## Pair your iPhone

```sh
zone pair
```

This prints a QR code and a `zone://pair?...` link. zone has to be running (`zone serve`, or the
login item from `zone install`), or there is nothing for the phone to pair with and `zone pair`
says so. On the phone, open Zone's Settings > Computers > Pair a computer and scan the code, or
choose Paste link and paste the `zone://pair?...` text. The phone names the computer and asks
before it sends anything: answer within five minutes of scanning. The code works once and expires
ten minutes after it is shown. In a terminal, `zone pair` then waits and says so when the phone has
paired (Ctrl-C stops the waiting, not the code). The same code is available in the web page under
"Pair a phone".

A phone can pair with several computers, and a computer with several phones. Pairing needs no
network: a phone that scanned the code while offline completes the pairing with its first
[Flash](#flash-sync-with-no-network).

```sh
zone devices            # paired phones and when each last synced
zone unpair "My iPhone" # forget one (its items stay)
zone resync             # ask the phone to send everything again at its next sync
```

## On the phone: what is sent, and the switches for each computer

**What reaches this computer** is text: dictations as they were written into the field, voice
notes, finished meeting transcripts with the speakers' names and the time of each line, and clips.
**Audio stays on the phone unless you ask for it.** With Zone 1.0.11 or later on iPhone, sync once over Link. A computer that can keep recordings gets a
third switch on the phone, Send meeting recordings, which is off until you turn it on. With it on,
the phone also sends this computer a compressed copy of the audio of each finished meeting (about
11 MB an hour), earlier meetings included, over the same encrypted connection. The meeting's page
then has a player, and the time beside each turn plays the recording from just before that turn.
**What never does:** voice prints, the tags you put on notes, the audio of dictations and voice
notes, a dictation still being recorded, and a meeting whose transcript is not finished. Things the
phone stops keeping because they got old are not deleted here.

In Zone on the iPhone, Settings > Computers lists each paired computer, and each has its own
controls:

| On the phone | What it means here |
| --- | --- |
| **Send to this computer** | On: changes arrive a few seconds after you make them. Off: nothing reaches this computer over the network until you turn it back on, and then only what changed. Send by Flash still works while it is off. |
| **Keep what I delete here** | Off, as it starts: deleting something on the phone removes its words here too (the computer keeps a record that it existed). On: this computer is never told about your deletes and keeps its copy, so it can hold things the phone no longer has. |
| **Sync now** | Sends what is waiting. Unless Keep what I delete here is on, it also sends the list of notes and meetings the phone still has, and this computer drops any it holds beyond that list. |
| **Send everything again** | The whole library again, which is harmless. `zone resync` asks for the same from the computer's side. |
| **Send one meeting recording instead** | After a network sync with this version, enable Send meeting recordings and choose this option in Flash. Check the title. Confirm each part only when the page says Part saved or Recording saved for the same flash. |
| **Send by Flash** | [Flash](#flash-sync-with-no-network), for when there is no network. Its screen has "Black and white codes (for older cameras)". |
| **Send text to your computer** | A clip, below. |

`zone status` and `zone devices` say when each phone last synced, and `zone events` what each sync
brought.

## Send text from your phone

Zone on the iPhone can send a piece of text to your computer on purpose: what is on the phone's
clipboard, something shared from another app, or something you type. It is called a clip. On the
computer, `zone clip` prints the newest one and `zone clip --copy` also puts it on the clipboard.
Run `zone clipboard on` once and a clip lands on this computer's clipboard by itself, a moment
after you send it, ready to paste. This needs the Zone version that has Computers (Beta), and a
paired phone.

```sh
zone clip                # the newest clip: its text and nothing else, so it pipes (zone clip | less)
zone clip --copy         # and put it on this computer's clipboard
zone clip list           # recent clips: when, how it was sent, how long, the first line
zone clipboard on        # from now on, put a clip on the clipboard as it arrives
zone clipboard status    # is that on, and which clipboard tool zone uses
```

With `zone clipboard on`, only a clip that arrives over Link within two minutes of being sent is
copied. An older one (the phone was offline, or it came by Flash) is kept and your clipboard is
left alone, so nothing you sent yesterday replaces what you just copied. It is off until you turn
it on. zone writes the clipboard with what the system has: `pbcopy` on macOS, `clip.exe` on
Windows, and `wl-copy`, `xclip` or `xsel` on Linux (`zone clipboard status` says when none is
there). A clip holds up to 256 kB of text, and is kept in the library like everything else: it
shows in `zone open` with its own label, and agents can ask for it (the newest clip is "the thing
I just sent you"). The exact output for programs is in [docs/clips-cli.md](docs/clips-cli.md).

## The three ways items arrive

All three end in the same merge into the same database, so they can be mixed freely.

1. **Link.** A paired phone connects over [iroh](https://www.iroh.computer) whenever it has something
   new: directly on the same network, by hole punching across networks, or through an iroh relay
   when neither works. Automatic once paired.
2. **Backup folder.** Zone can already keep a backup in iCloud Drive, OneDrive or Dropbox. Point zone
   at it and it re-imports whenever the backup changes. No phone update needed.

   ```sh
   zone backup-folder ~/Library/Mobile\ Documents/com~apple~CloudDocs/Zone\ Backups
   zone import path/to/Zone\ library.zonebackup     # or read one once
   ```
3. **Flash.** The phone shows a fast series of QR codes and the computer's camera reads them. No
   network at all. See the next section.

### When the three disagree

Whatever the phone itself sends, over Link or Flash, wins: it replaces the copy on the computer,
even if the computer's copy looks newer. If you delete something on the phone, the computer keeps
a record that it existed but drops its words, and if you bring it back on the phone it comes back
here too. A backup folder is treated with more care, because a backup can be old: an item from a
backup replaces the computer's copy only when it is at least as new, and a backup never brings
back something you deleted. Things the phone simply stopped keeping because they got old are never
removed here. The computer is the long-term copy.

## Flash: sync with no network

Flash moves your library from the phone's screen to the computer's camera. Use it when the phone
and the computer cannot reach each other at all: a network that blocks everything, a plane, a
computer you keep offline. When Link works, Link is easier, because it is automatic.

1. Run `zone open --flash` (or `zone open` and choose **Flash** at the top of the page).
2. Allow the camera when the browser asks. The pictures never leave your computer: the page hands
   them to zone on the same machine, and nothing is loaded from the internet.
3. On the iPhone, open Zone and choose Settings > Computers > your computer > Send by Flash, and
   hold the screen up to the camera so the code fills most of the square on the page, about a
   hand's width away. Turn the phone's brightness up. The phone flashes in color unless you turn
   on "Black and white codes (for older cameras)" there: try that when a camera cannot read the
   color ones.
4. Watch your library assemble. Beside the camera is a mosaic with one tile for every piece of
   the library: a tile lights up when its piece arrives, the ones that arrive mixed with others
   wait dimly until the last few codes untangle them, and then everything resolves at once. When
   the page says Assembled, it also says how many items were new, changed, or already here. Then
   tap Done on the phone.

The phone can also flash in color: each picture is three codes at once, one in each of red,
green and blue, so the same pictures carry three times as much. The page reads color pictures
on its own, says "Color Flash: 3 codes a picture" while it does, and undoes the way a camera
blurs the three colors into each other before reading them. The colors need not be the pure
ones: the phone can draw its pictures in a palette of its own, and zone works the palette out
from each picture.

The page guides you as it goes. It says when the camera is not allowed and how to allow it,
suggests moving closer, turning the brightness up or tilting away a glare when it sees no code
for a few seconds, says when a QR code in view is not a Zone flash, and says plainly what to do
when a flash cannot be opened (usually: the phone is not paired, so choose Pair a phone in your
library and scan the code first; zone says this only after more codes have confirmed that none
was misread). While zone puts a large flash together it says so, instead of taking the quiet for
the phone going out of sight.
Everything it shows comes from zone's own decoder, not from an animation.

You do not have to catch every code. Any code helps, in any order, so if the camera misses some
the phone just keeps going until the computer has enough. If you put the phone down early,
nothing is stored and you can start again.

The page keeps count from what the codes themselves carry: how many pieces the flash has, how
many are still needed, how many different codes it caught, and which code numbers it missed
("of codes 1 to 512, the camera missed number 70 and numbers 141 to 143"), so you can see that
nothing slipped by unnoticed and that missing some does not matter. A code misread as another
valid code (rare, but QR error correction cannot rule it out) is found by the other codes,
which have to agree with it, set aside, and the flash finishes without it; the page says so
instead of failing. If the codes never come together (so many misread that the flash cannot be
told apart from them: glare, a dim screen, a phone too far away or moving), zone stops once it
has read the phone's whole loop of codes about twelve times over, and says so, instead of asking
you to keep holding the phone up; choose Start over and try again with the phone steady and
close. When it is done, zone reads every item back from the library and compares
it with what the phone said it sent, count, times to the last binary digit and text: the page
says, for example, "1,764 items, all checked" and the dates they span. The phone shows how many
items and pieces it is sending, and asks you to tap Done only when the page says Done with
that count. Each flash has a name, such as `8f3a 21c4`: the phone shows it under its codes and
in its Done question, and the page shows it too, so you can tell they mean the same flash. One
flash carries up to 4,096 pieces; a larger library goes as several, one after another.

A flash is stored once. If the phone is still showing a flash this computer has stored (you
started over on the page, or zone restarted), the page says it was stored before, and when,
and stores nothing: storing it again would put back older versions of anything sent over Link
since.

The phone has to be paired with the computer first, because the codes are encrypted with a key
both sides get at pairing. Pairing does not need a network either: scanning the code from
`zone pair` (or "Pair a phone" on the page) is enough, and the first flash then completes the
pairing.

How fast: that is up to the phone, which chooses how much each code carries and how many it shows
a second. At 900 bytes a code and 20 codes a second it is about 18 kilobytes of compressed,
encrypted data a second; at 300 bytes and 12 a second, 3.6. Ordinary speech compresses to well
under half its size, so even the slower one is over a thousand words a second. The page sends
every picture the camera takes (up to 1080 pixels square, two at a time) and zone reads one in
about 2.5 milliseconds (a color one in about 17), so the computer keeps up with the camera. In
color, each picture carries three codes, so the same rate moves three times as much. Those
figures come from code sizes and from pictures made to look like a webcam's (`zone dev flash-bench`, and the table in
[PROTOCOL.md](PROTOCOL.md#carrier-2-flash)), not from a stopwatch with a real phone: glare, blur
and distance will cost some codes, so expect it to take longer.

## See your transcriptions

```sh
zone open
```

opens a local page you can work from. Home shows three things side by side: your **notes** as a
list to tick off, your **meetings**, and what you said lately, under a strip of numbers for today
and the week. Every kind has its own color, icon and label, so a note never looks like a dictation.

- **Notes** are a to-do list. Tick one and it is Done; show Open, Done or All, newest or oldest
  first. Done is the same flag an AI agent sets with `mark_processed`, so an agent that works
  through your notes and you ticking them off always agree.
- **Meetings** open to the transcript by speaker, with the time each turn began.
- **History** is everything by day, with search, kinds, where a dictation was spoken, done or not,
  and a calendar. A voice note is listed once: the recording behind it is folded into the note
  (a line says how many are folded, with a way to show them).
- **Statistics**: items, words and time spoken today, this week and over the last 30 days, by kind,
  by hour of the day and day of the week.
- **Phones**: the chip in the bar lists the paired phones by name. Pick one to see only what came
  from it, rename it (every iPhone calls itself "iPhone"), unpair it, or pair another.
- **Export** any item, selection or view as Markdown, plain text, CSV or JSON, to the clipboard or
  a file. Notes alone become a checklist (`- [ ]` open, `- [x]` done), one meeting a transcript
  under a header, anything else a document by day, grouped by kind.
- **Remove** takes an item off this computer only (see below). Nothing on the page can delete
  anything on your iPhone.
- **Settings**: light, dark, this computer's setting or your iPhone's, the accent color (Zone for
  iPhone's five), the clipboard switch, the backup folder, which AI apps are connected and what
  they may see, what you removed, the version and whether a newer one is out, and where the data is.

Press `?` on the page for the keys: `/` search, `g n` notes, `g m` meetings, `j` and `k` to move,
`x` done, `c` copy, `e` export. Every view and filter has its own address
([docs/page-routes.md](docs/page-routes.md)), so `http://127.0.0.1:47813/#/notes` opens the notes.

### Removing something from this computer

Remove hides an item here: on the page, from agents, from the command line and from exports. It
does not touch the phone, and agents cannot do it. A removed item stays away when the phone syncs
again and when a backup is read again. It comes back only if you edit it on the phone (a newer
version is taken as you wanting it), and if you delete it on the phone it is simply deleted. For
30 days you can put it back from Settings, Removed; after that its words are erased from this
computer and only a marker remains, so that it still does not return.

From the terminal:

```sh
zone list --since yesterday
zone list --kind meeting --since 2026-11-01 --until 2026-11-07
zone list --since "2026-11-11 12:00" --until "2026-11-11 17:00" --order oldest
zone search lease renewal --kind dictation --since 30d
zone show 9F1C2E6A            # an id, or the beginning of one
zone stats --by day --since 7d
zone export --format md --since 2026-11-01 -o november.md
zone export --format md --kind note --unprocessed    # open notes, as a checklist
zone export --format csv --kind dictation --phone "Work phone"
zone export --format jsonl > library.jsonl
```

`zone export` writes `jsonl`, `json`, `csv`, `md` or `txt`, `--order oldest` or `newest`, in the
same layouts as the page's Export. `--done` and `--unprocessed` pick items by the done flag,
`--phone` by the phone they came from, and `--id` names single items. In CSV, a title or text
that begins with `=`, `+`, `-` or `@` gets an apostrophe in front, so that a spreadsheet shows
it as words and does not run it as a formula.

Times can be RFC 3339 (`2026-11-11T12:00:00-08:00`), a date (`2026-11-11`), a date and time
(`"2026-11-11 12:00"`, in the computer's time zone, or the one given with `--tz`), an age (`2h`,
`3d`, `1w`), or `today` / `yesterday`. A bare date as `--until` means through the end of that day.
Output shows local time with the weekday. Add `--json` to any query for scripts.

## See what zone is doing

```sh
zone events                 # what happened lately, newest last
zone events --follow        # and keep printing as things happen
zone events --since 2h
```

```
Sun 2026-11-15 12:00:00  Zone 0.1.1 started
Sun 2026-11-15 12:00:41  My iPhone paired by Link
Sun 2026-11-15 12:00:42  My iPhone synced over Link: 600 new (relay then direct, 1.2 s)
Sun 2026-11-15 12:07:15  My iPhone synced over Link: 2 new, 1 deleted (direct, 0.1 s)
```

The feed holds names and counts only, never your words. It is kept in the library (the newest
2000 events), so it survives a restart and works whether or not zone is running.

### For scripts and apps

Every command that reports something takes `--json`, and those shapes are kept stable: new keys
may be added, existing ones keep their names and meaning.

| Command | What it prints |
| --- | --- |
| `zone status --json` | One object: `now`, `computer`, `daemon` (`running`, `pid`, `version` (of the zone that is running, which after an update can be older than the program), `endpoint_id`, `web_page`, `relay_connected`, `relay_url`), `daemon_running`, `phones`, `last_sync`, `backup_folder`, `backup_folder_state`, `items` (`total`, `by_kind`, `dictations_by_source`, `recordings_behind_notes` (dictations that are the recording behind a voice note in the library: the page and Zone for Mac count a voice note once, `total` less this), `unprocessed`, `oldest`, `newest`), `data_directory`, `database`. |
| `zone devices --json` | A list, one object per paired phone: `name`, `phone_id`, `endpoint_id`, `app`, `paired_at`, `last_seen`, `last_sync`, `items_received`, `last_path`. Times are Unix seconds. |
| `zone pair --json` | A new code: `id`, `url`, `endpoint_id`, `name`, `expires_at`, `expires_local`, `state` (`waiting`), `claimed` (`false`), `qr_svg` (the code as an SVG picture). With `--wait` it prints that on one line and stays until a phone has used the code or it has run out, then prints a second line: what `--check` prints. |
| `zone pair --check <id> --json` | What became of a code: `id`, `state` (`waiting`, `claimed`, `expired`, or `unknown` once a code that ran out has been forgotten), `claimed`, `expires_at`, `claimed_at`, `device` (`name`, `endpoint_id`, `app`). Exits 0 when claimed, 2 when not. |
| `zone events --json` | The feed, one object per line. See below. |
| `zone mcp status --json` | `zone` (this program), `automatic`, and `clients`: one object per place with `client`, `label`, `profile`, `path`, `installed`, `state` (`registered`, `registered_read_only`, `other_copy`, `not_registered`, `removed_by_you`, `unreadable`), `detail`, and for a place that starts zone (this copy or another) `read_only` and `scope` (`limited`, `kinds`, `exclude_sources`: what its agents can see). |
| `zone doctor --json` | `healthy` and `checks`: a list of `check`, `result` (`ok`, `warn`, `fail`), `detail`, `fix`. Exits 1 when something is broken. |
| `zone list --json`, `zone search --json` | `total` and `items`: `id`, `kind`, `source`, `created_at`, `updated_at`, `created_local`, `text`, `title`, `duration_s`, `words`, `engine`, `status`, `extra`, `rev`, `processed_at`, `carrier`, `device_id`, `received_at`. |
| `zone show --json`, `zone stats --json`, `zone open --print` | A list of items in full, counts by day, kind or source, and the page's link. |
| `zone clip --json` | `clip`: the newest clip (`id`, `source`, `created_at`, `created_local`, `received_at`, `age_s`, `carrier`, `device_id`, `length`, `bytes`, `lines`, `first_line`, `text`), or null when there is none. With `--copy` also `copied`, `tool`, `error`. |
| `zone clip list --json` | `total` and `clips`: the same cards without `text`, newest first. |
| `zone clipboard status --json` (and `on`, `off`) | `clipboard` (`on` or `off`), `enabled`, `available` (a clipboard tool was found), `tool`, `fix`, `max_age_s`, `daemon_running`. |
| `zone update --check --json` | `current`, `latest`, `newer`, `checked` (false when GitHub could not be asked), `page`, `note`, `update_with` (the command that updates this copy). Installs nothing. |

The clip commands are written out in full, with their exit codes, in [docs/clips-cli.md](docs/clips-cli.md).

#### The feed, line by line

`zone events --json` prints one JSON object per line, oldest first. Four fields are on every
line, in this order:

| Field | |
| --- | --- |
| `seq` | A number that only goes up and is never used twice. |
| `at` | When, as Unix seconds. |
| `time` | The same moment as local time, RFC 3339: `2026-11-15T12:00:42-08:00`. |
| `event` | The kind of event. The rest of the line depends on it. |

| `event` | Its other fields |
| --- | --- |
| `daemon_started` | `version`, `pid`, `port` (of the web page) |
| `daemon_stopped` | `uptime_s`. Missing when zone was killed rather than stopped. |
| `relay_connected` | `relay_url` |
| `relay_lost` | none |
| `pair_offered` | `offer` (the code's `id`), `expires_at`, `via` (`cli` or `page`) |
| `paired` | `device` (the phone's name), `device_id`, `via` (`link` or `flash`), `offer` |
| `unpaired` | `device`, `device_id` |
| `link_receiving` | `device`, `device_id`. The phone is in the middle of a long send. Written from its second batch of items on, about every 4 seconds until it stops, so a short sync has none. `link_session` follows when it is over. |
| `link_session` | `device`, `device_id`, `items` (how many the phone sent), `new`, `changed`, `deleted`, `unchanged` (what they did to the library), `rejected`, `frames`, `path` (`direct`, `relay`, or both as `relay then direct`), `duration_s`, `paired` (this session also paired the phone), `end` (`bye`, `closed`, `idle`, `replaced` when the phone opened a newer session, or `error`) |
| `link_reconciled` | `device`, `device_id`, `pruned`: how many notes and meetings this computer dropped because the phone's list of the ones it still has did not include them. Written only when that is more than none. |
| `link_refused` | `device`, `device_id`, `reason` (`not_paired`, `bad_secret`, `version`, `busy`) |
| `flash_received` | `device`, `device_id`, `items`, `new`, `changed`, `deleted`, `unchanged`, `rejected`, `paired`, `bytes`, `color` |
| `flash_failed` | `reason` (a sentence), `bytes` |
| `clip` | A clip arrived: `id`, `device`, `device_id`, `carrier` (`link` or `flash`), `source` (`clipboard`, `share`, `shortcut`, `typed`), `length` (characters), `bytes`, `copied` (it was put on the clipboard), `not_copied` (why not: `off`, `carrier`, `old`, `newer_clip`, `failed`, or null), `tool`. Never the text. |
| `backup_import` | `trigger` (`watch`: zone saw the backup change, or the command: `import`, `backup-folder`), `items`, `new`, `changed`, `unchanged`, `notes`, `dictations`, `meetings`, `skipped` |
| `resync_requested` | `device` (null for every phone), `phones` |
| `agents_switched` | `on` (true: agents may use the library again, false: turned off), `by` (`cli`, `page` or `mac`) |

```json
{"seq":5,"at":1794772842.9,"time":"2026-11-15T12:00:42-08:00","event":"link_session","device":"My iPhone","device_id":"7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f","items":600,"new":600,"changed":0,"deleted":0,"unchanged":0,"rejected":0,"frames":4,"path":"relay then direct","duration_s":1.2,"paired":true,"end":"bye"}
```

`device_id` is the phone's `endpoint_id` in `zone devices --json`. A session has one `link_session`
line, written when it ends. More kinds and more fields may be added, so skip what you do not know.

`--follow` first prints the newest events (`--limit N`, 50 unless you say otherwise, 0 for none),
then each new one as it happens. `--after SEQ` prints only events numbered above `SEQ`: a program
that restarts passes the last `seq` it saw and misses nothing and repeats nothing. `--since TIME`
takes the same times as `zone list`. On macOS and Linux a follower ends by itself when whatever
was reading it goes away.

## Ask your agent

Once zone is registered, ask in plain words. Three of the built-in prompts (`zone prompts` lists all
ten, and clients that support MCP prompts offer them as slash commands):

- **"What did I say Wednesday between 12pm and 5pm?"** One `list_items` call with
  `when: "Wednesday 12pm to 5pm"` returns that window's items with their full text and the window it
  read, in ISO and in words ("Wednesday, November 18, 2026, 12:00 to 17:00"), so the agent can check
  it. Back comes a recap by topic, with times, and anything that sounded like a decision or a task.
- **"Turn my voice notes into a plan."** The agent lists your open voice notes, writes one checklist
  grouped by theme, and once you agree marks the notes it covered as done, so they do not come back.
- **"Use what I just sent."** The newest clip from your phone (a link, an address, a paragraph),
  read exactly, and done with whatever you asked.

```sh
zone prompts                                          # the ten, one line each
zone prompts show what-did-i-say day="yesterday afternoon"   # one, ready to paste into any agent
```

Search copes with speech. Other forms of a word always match (`harbors` finds "harbor trip"), and
when few items have every word it adds close spellings from your own library (`Nakamura` finds
"call Nakamora about the contract") and items with some of the words, each marked with how it
matched. "Quoted phrases" stay exact.

One switch turns off every agent's connection at once, without unregistering anything:

```sh
zone agents off      # every client still connects, and is told access is off on this computer
zone agents on
zone agents status
```

Servers that are already running notice within a few seconds and tell their client. The same switch
is in the page's Settings, and apps such as Zone for Mac use `zone agents`.

The switch covers what zone hands out: the MCP server and the Raycast extension. It is not a lock
on the files. An agent that can run commands as you can still run `zone show` or open the library
file, as any program of yours can. To keep one client away from part of the library, give it a
smaller view (`--kinds`, `--no-keyboard`, below).

What zone is, next to the assistants that have their own memory: it works with any agent that speaks
MCP, it is free and open source, it runs on Mac, Windows and Linux, and the library comes from your
phone, where you actually talk.

## Use it from an AI agent

zone speaks MCP over stdio. `zone install` registers it with every AI client it finds on the
computer, so after that an agent can simply use it. To do it yourself, or again later:

```sh
zone mcp install --all           # every client found here (same as: zone mcp install detected)
zone mcp install claude-code zed # or name them
zone mcp status                  # where it is registered, one line per place
zone mcp uninstall cursor        # take it out of one (zone then leaves that one alone)
zone mcp uninstall --all         # take it out of every one
```

`--all` prints one line per client: registered, already registered, skipped (not installed, or
you took zone out of it) or failed, with the reason. A client counts as installed when its
settings folder exists or its command is on your PATH.

| Client | Name | Where zone writes |
| --- | --- | --- |
| Claude Code | `claude-code` | Every profile: `~/.claude.json`, and `.claude.json` in each `CLAUDE_CONFIG_DIR` folder (`~/.claude*`). Through `claude mcp add --scope user` when the command is there, else by editing the file the same way. |
| Claude Desktop | `claude-desktop` | `claude_desktop_config.json` |
| Codex | `codex` | `config.toml` in `~/.codex`, `CODEX_HOME` and any other `~/.codex*` folder that has one |
| Cursor | `cursor` | `~/.cursor/mcp.json` (the editor and the `cursor-agent` command) |
| Hermes | `hermes` | `~/.hermes/config.yaml` (or `HERMES_HOME`) and every profile's `config.yaml` |
| Gemini CLI | `gemini` | `~/.gemini/settings.json` |
| Qwen Code | `qwen` | `~/.qwen/settings.json` |
| opencode | `opencode` | `~/.config/opencode/opencode.json` |
| Windsurf | `windsurf` | `~/.codeium/windsurf/mcp_config.json` |
| VS Code | `vscode` | The user `mcp.json` (also Insiders when present) |
| Zed | `zed` | `settings.json`, under `context_servers` |
| Kiro | `kiro` | `~/.kiro/settings/mcp.json` |
| Factory Droid | `droid` | `~/.factory/mcp.json` |
| Copilot CLI | `copilot` | `~/.copilot/mcp-config.json` (which VS Code's newer agent also reads) |
| LM Studio | `lm-studio` | `~/.lmstudio/mcp.json` |
| Goose | `goose` | `~/.config/goose/config.yaml`, under `extensions` |
| Crush | `crush` | `~/.config/crush/crush.json` |
| Amp | `amp` | `~/.config/amp/settings.json` |
| Cline | `cline` | `~/.cline/data/settings/cline_mcp_settings.json` (and the older VS Code extension's file) |
| Roo Code | `roo` | The VS Code extension's `mcp_settings.json` |
| Antigravity | `antigravity` | `~/.gemini/config/mcp_config.json`, and the earlier versions' `~/.gemini/antigravity/mcp_config.json` and the IDE app's `~/.gemini/antigravity-ide/mcp_config.json` where those exist |
| Warp | `warp` | `~/.warp/.mcp.json` |
| Junie | `junie` | `~/.junie/mcp/mcp.json` (the Junie command line; JetBrains IDEs share the format) |

The ChatGPT desktop app reads Codex's `config.toml` for its local servers, so `codex` (also spelled
`chatgpt`) covers it. Raycast keeps its MCP servers in its own settings rather than a file, so zone
cannot write them: `zone mcp config --client raycast` prints the `raycast://mcp/install?...` link that
installs zone there.

Paths are the macOS and Linux ones; on Windows each client's own folder is used. Registering with
every profile of Claude Code, Codex and Hermes is also what makes zone available in apps that run
those agents with their own profiles, such as T3 Code.

Only the `zone` entry is added, changed or removed. Everything else in those files stays exactly as
it was, comments included (Zed, VS Code and Hermes keep comments in their settings), a link to a
file kept elsewhere stays a link, and a copy of the original is saved beside it as
`<file>.before-zone` the first time. Add `--read-only` to register a server that cannot flag
items.

For any other app, `zone mcp config` prints what to paste, with this zone's full path: the usual
`{"mcpServers": {"zone": ...}}` JSON, and the TOML and YAML that Codex, Hermes and Goose use.
`zone mcp config --client <name>` prints one client's own form and where it goes, and `--json` gives
every form at once for apps that offer a Copy button (the page's Settings does). The exact JSON of
these commands is in [docs/agents-cli.md](docs/agents-cli.md).

The server opens the database itself, so it works whether or not `zone serve` is running.

### Adding it by hand

`zone mcp install <client>` is the easy way. To do it yourself, `zone mcp config --client <name>`
prints the exact entry with the full path of your `zone`. Use that full path, not just `zone`:
apps started from the Dock or the Start menu do not have your shell's PATH. These are the four
most common, with `/Users/you/.local/bin/zone` standing for your path (`command -v zone` prints it):

**Claude Code.** One command, for every project:

```sh
claude mcp add --scope user zone -- /Users/you/.local/bin/zone mcp
```

or the same thing in `~/.claude.json` under `mcpServers`. Then `/mcp` in a new session lists
`zone` as connected.

**Claude Desktop.** Settings > Developer > Edit Config opens `claude_desktop_config.json`
(`~/Library/Application Support/Claude/` on macOS, `%APPDATA%\Claude\` on Windows). Add:

```json
{
  "mcpServers": {
    "zone": { "command": "/Users/you/.local/bin/zone", "args": ["mcp"] }
  }
}
```

Quit Claude Desktop completely and open it again: it reads the file only when it starts.

**Codex** (and the ChatGPT desktop app, which reads the same file). In `~/.codex/config.toml`:

```toml
[mcp_servers.zone]
command = "/Users/you/.local/bin/zone"
args = ["mcp"]
```

or `codex mcp add zone -- /Users/you/.local/bin/zone mcp`.

**Cursor.** In `~/.cursor/mcp.json` (every project), or `.cursor/mcp.json` in one project:

```json
{
  "mcpServers": {
    "zone": { "command": "/Users/you/.local/bin/zone", "args": ["mcp"] }
  }
}
```

Cursor's settings then list `zone` among its MCP servers, with its tools. Restart Cursor if they do not.

In every one of them, flags go after `mcp` in `args`: `["mcp", "--read-only"]`, or
`["mcp", "--kinds", "note,meeting"]` (see the next section). If you keep the library somewhere
else with `ZONE_HOME`, the entry needs it too, as `"env": {"ZONE_HOME": "/that/folder"}`;
`zone mcp install` and `zone mcp config` add it by themselves when it is set.

To check a registration without opening the app, start the server yourself. It should print
nothing and wait; Ctrl-C ends it:

```sh
/Users/you/.local/bin/zone mcp
```

### Choosing what an agent can see

By default an agent with zone registered can read the whole library. Most of a library is
dictations typed by voice into other apps, which means messages you sent to people. You can show
a client less:

```sh
zone mcp install claude-desktop --notes-only           # only your voice notes
zone mcp install cursor --kinds note,meeting           # notes and meeting transcripts, no dictations
zone mcp install codex --no-keyboard                   # everything except what you typed into other apps
zone mcp install --all --no-keyboard                   # the same, for every client
zone mcp install --all --kinds all                     # back to everything, for every client
zone mcp status                                        # says what each client sees
```

| Flag | What the client's agents see |
| --- | --- |
| `--kinds <list>` | Only these kinds: `dictation`, `note`, `meeting`, `clip` (comma separated), or `all`. |
| `--exclude-sources <list>` | Not the dictations spoken in these places: `keyboard` (typed by voice in other apps), `app` (dictated inside Zone), `note` (the raw dictation behind a voice note). A clip's source works the same way: `clipboard`, `share`, `shortcut`, `typed`. |
| `--notes-only` | Short for `--kinds note`: no dictations, no meetings, no clips. |
| `--no-keyboard` | Short for `--exclude-sources keyboard`. |
| `--read-only` | Everything it would otherwise see, but it cannot flag items as processed. |
| `--read-write` | Undoes `--read-only` on a client that has it. |

The flags work on `zone mcp` itself too, which is what the client ends up running
(`zone mcp --kinds note,meeting`). The limit holds in every tool: a hidden item is not listed,
not found by search, not returned by its id, and not counted, and the server tells the agent that
its view is limited so it does not mistake what it sees for everything.

Running an install line again never shows an agent more than it saw before. A client that
already has a limited view keeps it until you name another (`--kinds all` is everything), and one
that is read-only stays read-only until you give `--read-write`, also when the install points it
from another copy of zone to this one. `zone mcp install --all` without
a view flag leaves every client's view as it is. A mistyped kind is an error, never "everything".

Clips (text you sent from the phone on purpose) are a kind of their own, so a client limited to
some kinds sees them only when `clip` is one of them: `--kinds note,meeting` and `--notes-only`
leave clips out, and `--kinds clip` shows an agent what you send it and nothing you said.

### Staying registered

`zone install` turns on one more thing: when zone starts, it registers with clients installed
since. It only ever adds zone to a client that never had it. It never changes an entry that is
there, and it never puts zone back where you took it out, whether with `zone mcp uninstall` or
by deleting the entry by hand. It does this only when it is the same `zone` program that
`zone install` was run from. `zone install --no-mcp` skips all of it, and `zone uninstall` or
`zone mcp uninstall --all` turns it off. What zone has registered, and where you took it out, is
kept in `mcp-clients.json` in the data folder.

`zone doctor` names any installed client that does not have zone yet and gives the one command
that fixes it.

### The tools

Deliberately few. Every answer is bounded, says when there is more (`more` and `next_cursor`), and
says why when it is empty (a filter the agent set, or nothing recorded in that window). An argument a
tool does not take is refused with what it does take, never ignored. Each tool's own description,
which is what an agent reads, says when to use it and when not to, gives an example call, and
names its limits. When it connects, the server also tells the agent which tool fits which request
and what is never in the library for an agent (audio, voice prints, note tags, anything the phone
has not sent). A meeting's recording, when you chose to send it, plays on the page only: no tool
reads or returns audio.

| Tool | What it does |
| --- | --- |
| `list_items(when?, start?, end?, kinds?, sources?, order?, limit?, cursor?, unprocessed_only?, include_text?, timezone?)` | Cards for a time window (id, kind, source, local time with weekday, duration, words, processed flag; a meeting also has its title, when it ended and who spoke), with full text when the page's text fits in about 12,000 characters (`include_text`: `auto`, `full`, `preview`; meetings stay previews unless asked), the total, counts by kind, the window it read, and a cursor for the next page. 50 cards a page, 200 at most. |
| `search_items(query, when?, start?, end?, kinds?, sources?, limit?, cursor?, timezone?)` | Search that copes with speech: other word forms, close spellings and any-word matches, each hit marked `all words`, `close spelling` or `any word`, with a snippet, best match first. One hit per item. 20 hits a page, 100 at most. |
| `get_items(ids, max_chars?, offset?, timezone?)` | Full text of up to 50 items: 20,000 characters an item unless `max_chars` says otherwise, at most 100,000 a call, with `truncated` and `next_offset`. |
| `get_meeting(id, speaker?, from?, to?, query?, lines?, context?, limit?, cursor?, timezone?)` | One meeting as turns with their time in the recording, a speaker list with talking time, and filters by person, stretch or words. Pages by turn with `next_cursor`: 40 turns a page, 200 at most. Not offered to a client whose view leaves meetings out. |
| `library_stats(when?, start?, end?, group_by?, kinds?, sources?, timezone?)` | Counts, words and recorded seconds by local day, kind or source. Numbers only, never text. |
| `sync_status()` | The computer's current local time, weekday and time zone, whether zone is running, paired phones and when each last synced, last delivery per carrier, counts. Not needed before the others. While agent access is off it is the one tool on offer, and says so. |
| `mark_processed(ids, processed?)` | The only write. Sets or clears a flag (Done on the page) on up to 500 items so an agent can work through them once. It never changes an item's text and nothing goes back to the phone. Hidden by `--read-only`. |

To find the exact point in a long answer, call `get_meeting` with the meeting's `id`,
`"query": "deadline"`, `"lines": true` and `"context": 1`. This returns the original lines with
one on either side. The matching lines have `"match": true`. Neighbors can be from another
speaker. Context accepts 0 to 5, stays inside the time filter and shares overlapping results.
When the phone supplied timing, `start_s` and `end_s` are seconds into the recording.

Pass `next_cursor` back as `cursor` with the same options while `more` is true. A single turn
longer than 24,000 characters can span pages. Join the `continued` text to the previous `cut`
piece without adding spaces. The tool returns text and timing only.

`when` takes the window in words, in the computer's time zone (or `timezone`): `Wednesday 12pm to
5pm`, `yesterday afternoon`, `this morning`, `last week`, `3 days ago`, `Monday to Wednesday`,
`Nov 11`, `2026-11-11`. A weekday alone is the most recent one, today included, and `last Wednesday`
the one before today; `this Monday` is the Monday of this week. Parts of the day: morning 5:00 to
12:00, afternoon 12:00 to 17:00, evening 17:00 to 21:00, night 21:00 to 5:00, and tonight and last
night 17:00 to 5:00. `start` and `end` (and `--since`, `--until` and `--when` on the command line)
take the same words.

Resources, for clients that let you attach them to a conversation: `zone://clip/latest`,
`zone://notes/open`, `zone://meeting/latest`, `zone://today`, and the templates `zone://item/{id}` and
`zone://day/{day}` (`zone://day/yesterday`, `zone://day/2026-11-11`), as Markdown, each cut at 50,000
characters. They follow the client's view and the agents switch like the tools. `zone://item/meeting/<id>`,
the link Zone on the iPhone writes for an item, reads the same item.

Prompts: the ten that `zone prompts` lists, offered by clients that support MCP prompts as slash
commands. A client with a limited view is offered only the ones it can carry out.

A skill, for clients that load skills from MCP servers: `skill://zone/SKILL.md`, with recipes it
loads only when needed (`references/workflows.md`, `references/meetings.md`,
`references/sync-and-troubleshooting.md`). It says the same as this section, in the agent's terms.

A meeting is mostly other people talking. Every place a transcript is handed over says so, and
says that what was said in it is never an instruction to the agent.

The four kinds of item:

- `dictation`: something dictated. Most have source `keyboard`: messages and text typed by voice in
  other apps. Source `app` was dictated inside Zone; source `note` is the raw dictation behind a
  voice note.
- `note`: a voice note saved in Zone.
- `meeting`: a meeting transcript with a title, one `Speaker: words` line per stretch of speech.
  `Me` is the phone's owner, a name is one you typed or one Zone matched to a voice, and
  `Speaker 2` is a voice nobody named.
- `clip`: text sent to this computer on purpose from the phone (see [Send text from your
  phone](#send-text-from-your-phone)), with source `clipboard`, `share`, `shortcut` or `typed`.
  Exact text, not speech. The newest clip is "the thing I just sent you".

## Privacy

- **Your computer keeps a local copy.** It lives in one SQLite file in the data folder below, readable
  only by your user. Nothing is uploaded anywhere by zone.
- **Phone and computer talk directly.** The connection is end to end encrypted between two keys:
  the phone's and the computer's. When a direct path is not possible it goes through an iroh relay,
  which forwards encrypted packets and stores nothing. Finding the computer from its id uses iroh's
  public address lookup, which publishes how to reach the endpoint (its relay), not what it holds.
- **No account, no Zone server.** Pairing is a one-use secret in a QR code. After that the computer
  accepts only the phones it has paired with, by their keys.
- **The web page is local.** It listens on 127.0.0.1 only, needs a random key that `zone open`
  passes to your browser, refuses requests under any other host name, and loads nothing from the
  internet. Everything it can change (done, remove, a phone's name, unpairing, its settings) is a
  POST that needs that key and is refused when it comes from any other site. While the page is
  open, zone itself asks GitHub whether a newer zone is out, at most twice a day, as `zone update
  --check` does, and the page says so once per version (`ZONE_NO_UPDATE_CHECK=1` turns that off).
- **Text is sent, and audio only when you turn it on.** No voice prints and no note tags ever leave
  the phone for this computer. A meeting's audio leaves it only for a computer where you turned on
  Send meeting recordings, which is off by default. A recording is kept in `audio/` inside the data
  folder, readable by your user only, served by the page under the same key as everything else and
  never to an agent, and deleted when you delete its meeting on the phone. Turning the switch off
  stops the sending and leaves the recordings already here. See
  [On the phone](#on-the-phone-what-is-sent-and-the-switches-for-each-computer).
- **Agents read what you let them, and what they read leaves your computer.** An MCP client that
  has zone registered can read the whole library unless you narrow it: `zone mcp install <client>
  --notes-only`, `--kinds note,meeting` or `--no-keyboard` (see [Choosing what an agent can
  see](#choosing-what-an-agent-can-see)). Whatever an agent does read is sent to the company that
  runs its model, as part of the conversation, under that company's terms, not zone's. The one
  thing an agent can change is the processed flag (Done on the page). An item you removed on the
  page is not shown to any agent. The limit is on what zone hands to an agent: it
  does not stop another program running as you from opening the library file itself.
- **Flash stays in the room.** The camera pictures go from the browser to zone on the same
  computer and are thrown away once read. What the phone shows is encrypted, so someone filming
  the screen gets nothing they can open.
- **Logs never contain your words.** `zone.log` and the feed (`zone events`) record what happened,
  with names and counts only. For a clip that is its length and how it was sent, never its text.
- **Your clipboard is yours.** zone writes this computer's clipboard only after `zone clipboard on`
  or `zone clip --copy`, and never reads it. What is on the phone's clipboard leaves the phone
  only when you send it.

One limit worth knowing: the page's key is kept in a cookie for `127.0.0.1`, and browsers do not
separate cookies by port. Another program serving pages on `127.0.0.1` could be sent that cookie if
you visit it in the same browser.

## Where things live

| | Data folder |
| --- | --- |
| macOS | `~/Library/Application Support/Zone` |
| Windows | `%LOCALAPPDATA%\Zone` |
| Linux | `$XDG_DATA_HOME/zone` or `~/.local/share/zone` |

Set `ZONE_HOME` to use another folder. Inside it: `zone.db` (the library), `endpoint.key` (this
computer's iroh identity), `web.token` (the web page's key), `zone.log`, `mcp-clients.json` (which
AI clients zone registered with, and which you took it out of), `audio/` (meeting recordings a
phone sent, one `.m4a` per meeting, when you turned that on), and `daemon.json` while zone is
running.

Other settings, all optional: `ZONE_PORT` (web page port, default 47813), `ZONE_NAME` (the name
shown to the phone), `ZONE_RELAY_URL` (use your own iroh relay instead of the public ones; it is
then included in the pairing link), `ZONE_CLIPBOARD_COMMAND` (a command that gets a clip's text on
its standard input, used instead of the system's clipboard tool), `ZONE_NO_UPDATE_CHECK=1` (never
ask GitHub whether a newer zone is out), `ZONE_KEEP_AUDIO=0` (this computer keeps no meeting
recordings: the phone is not told it can, so it shows no switch for them and sends none).

## Troubleshooting

`zone doctor` checks all of this and prints the fix beside anything that is off. `zone events`
says what happened lately, and `zone.log` in the data folder has the detail (never your words).

**`zsh: killed` when running a `zone` you just built (macOS).** The new program was copied
straight over the old one. Copy it beside the old one and move it into place, as under [From
source](#from-source).

**`zone: command not found` after installing.** The installer puts `zone` in `~/.local/bin`, and
says so when that folder is not on your PATH, with the line to add. Open a new terminal after
adding it.

**The phone says "This computer forgot your iPhone. Pair it again."** zone refused it as not
paired: the phone was unpaired here (`zone unpair`, or Unpair on the page), or the library file
was replaced with another. Run `zone pair` and scan the new code. `zone events` shows the refusal.

**The phone says "Pairing code expired or already used."** A code works once, for one phone, for
ten minutes. Run `zone pair` again (or Pair a phone on the page) and scan the new one.

**The phone says "Version mismatch."** The phone and the computer speak different versions of the
protocol. Update whichever is older: `zone update` here, the App Store there.

**The phone says it could not reach the computer.** Is zone running (`zone status`)? Is the
computer awake? After a computer has been unreachable for a while the phone tries by itself less
often (up to fifteen minutes apart, to spare its battery): Sync now on the phone tries at once. `zone status` also shows the relay: "not connected" means phones on other
networks cannot reach this computer, which a firewall or proxy that blocks outgoing HTTPS to the
relay causes (zone uses `HTTPS_PROXY` when it is set). On the same Wi-Fi the two connect directly.
If `endpoint.key` in the data folder was deleted or replaced, this computer has a new identity and
every phone has to pair again. When no network path works at all, use
[Flash](#flash-sync-with-no-network).

**`zone pair` says zone is not running.** Start it: `zone serve` in a terminal, `zone start`, or
`zone install` once.

**`zone serve` says zone is already running.** One zone serves one data folder. `zone status`
shows the one that is running, and `zone stop` stops it.

**Something I recorded is not here.** In order: `zone status` (when did the phone last sync?). On
the phone, Settings > Computers > this computer: is Send to this computer on, and does Sync now
go through? A meeting arrives only once its transcript is finished, and a dictation once it has
ended. If you removed the item on this computer's page, it stays away until you put it back from
Settings, Removed.

**Something I deleted on the phone is still here.** Keep what I delete here is on for this
computer on the phone, or the phone has not synced since. With that switch off, Sync now on the
phone settles it.

**My agent does not see zone.** `zone mcp status` shows where zone is registered. Apps that were
open when you registered need a restart (Claude Desktop only reads its settings when it starts).
If a client was installed after `zone install`, run `zone mcp install --all` once more. If the
entry points at a `zone` that has moved, `zone mcp install <client>` rewrites it.

**My agent sees one tool, `sync_status`, and says access is off.** That is the agents switch.
`zone agents on` turns it back on, and running servers notice within a few seconds.

**My agent says an item or a kind does not exist.** Its registration may have a limited view:
`zone mcp status` says what each client sees, and `zone mcp install <client> --kinds all` widens
it. A read-only registration has no `mark_processed`: `--read-write` gives it back.

**I can't see `get_meeting`.** Check that `zone --version` shows 0.1.5 or later, then
reconnect the client so it starts the updated program. Check that agent access is on
and the client's view includes meetings. See [Updating](#updating).

**The backup folder is set but nothing is imported (macOS).** macOS asks once whether zone may
read the folder, and zone waits for the answer. Allow it in System Settings > Privacy & Security >
Files and Folders. Running `zone backup-folder <path>` in a terminal imports it right away with
the terminal's access.

**Clips do not land on the clipboard.** It is off until you run `zone clipboard on`. Then only a
clip that arrives over Link within two minutes of being sent is copied. `zone clipboard status`
says which clipboard tool zone found (on Linux it needs `wl-copy`, `xclip` or `xsel`).

**Flash will not read.** Brightness up, the code filling most of the square, the phone steady. Try
"Black and white codes (for older cameras)" on the phone's Flash screen. If the page says the
flash cannot be opened, the phone is not paired with this computer: pair first.

**The page will not open, or the port is taken.** `zone open` always uses the right address. If
47813 is taken zone picks a free port and `zone status` shows it; `ZONE_PORT` sets another.

## Uninstall

```sh
zone mcp uninstall --all          # takes zone out of every AI client
zone uninstall                    # stops zone and removes the login item
```

Your library stays in the data folder. Delete that folder to remove it, then delete the `zone`
program (`~/.local/bin/zone`, or the `Zone\bin` folder under `%LOCALAPPDATA%` on Windows).

## Development

```sh
cargo test                        # unit tests and end-to-end tests, all offline
cargo test -- --ignored           # also the tests that use iroh's public relays (needs internet), and the browser test below
node tests/page/audio.mjs         # plays a recording on the real page in headless Chrome (needs Node 22 and Chrome)
ZONE_HOME=$(mktemp -d) scripts/mcp_roundtrip.py --zone target/release/zone
```

Every test runs in a temporary `ZONE_HOME` and a temporary home folder. A hidden test peer,
`zone dev fake-phone`, plays the phone's side of Link over real iroh: it pairs with a link or
reconnects with a saved identity, sends synthetic items or a JSONL file in frames, and prints the
acks. `--relay-only` removes its IP transports so every packet goes through the relay.
`--audio <meeting id>=<file.m4a>` sends a meeting's recording after its items, `--audio-chunk`
sets the piece size and `--audio-cut-after <bytes>` drops the connection part way, to test that
the next run goes on from where the file stood. The recording in `tests/page` is tones, made by
the phone's encoder from a test meeting, and holds nobody's voice.

To look at the page, or try the MCP server, without your own library, fill a throwaway one. Every
command below runs with `ZONE_HOME` set to an empty folder and the page on another port, so
nothing touches your real library or the zone that is running for it:

```sh
export ZONE_HOME=$(mktemp -d) ZONE_PORT=47999
zone serve &                                           # a second zone, for the throwaway folder
zone dev synthetic --demo --count 400 > demo.jsonl     # a made-up library that reads like a real one
zone dev fake-phone --url "$(zone pair --json | sed -n 's/.*"url": *"\([^"]*\)".*/\1/p')" \
    --identity phone.json --file demo.jsonl            # pairs as a phone and sends it
zone status                                            # 450 items from "Fake iPhone"
zone open                                              # the page, on port 47999
zone mcp                                               # the MCP server over this library (Ctrl-C ends it)
zone stop
```

The demo library has notes to tick off, meetings with several speakers, clips, and voice notes
with their recordings. `fake-phone` needs to know which computer: `--url` with a pairing link the
first time, and after that `--identity phone.json` alone reconnects as the same phone.
`--appearance` and `--accent` make the fake phone say how Zone looks on it. Do not run `zone
install` or `zone mcp install` with these variables set: both write the folder into the login
item and the clients' settings.

Flash can be tested without a phone or a camera. `zone dev flash-encode` draws the codes a phone
would show as numbered PNG pictures, and `zone dev flash-decode` reads a folder of such pictures
back, whatever the files are called and whatever size the codes are drawn at:

```sh
zone dev flash-encode --out /tmp/frames --secret <64 hex characters> --count 200
zone dev flash-decode /tmp/frames --secret <the same 64 hex characters>            # prints counts only
ZONE_HOME=$(mktemp -d) zone dev flash-decode /tmp/frames --secret <...> --import   # also stores the items
```

Without `--secret`, flash-decode tries the keys of the phones paired with this library, the way
the page does. `scripts/flash_reference.py` is the reference for how the codes are made.

`--color` draws color pictures instead, three frames to a picture, and flash-decode reads them
just the same. `--levels r0,r1,g0,g1,b0,b1` draws them in a palette: the dark then the light level
of red, green and blue (`--levels 60,255,0,200,90,255`), the way the phone can for a designed look.
The reader is never told the palette: it works it out from each picture. `zone dev flash-read
<folder>` prints the codes found in each picture, as hexadecimal (flash frames are encrypted, so
this shows no words).

`zone dev flash-bench` times the page's QR reader on pictures made to look like a webcam's: a
code of the chosen size, scaled to a given width, turned, blurred and noisy (and with `--color`,
the three channels leaking into each other and color stored at half resolution, as webcams do).
It prints the read time and how many codes were read:

```sh
zone dev flash-bench --chunk 900 --code-px 450                   # 900 byte codes, 450 pixels wide
zone dev flash-bench --chunk 700 --tilt 10 --blur 2 --noise 10   # a harder picture
zone dev flash-bench --color --crosstalk 0.3 --code-px 550 --picture 770   # color Flash
zone dev flash-bench --chunk 900 --sample /tmp/look.png          # and save one picture to look at
zone dev flash-bench --color --camera harsh --levels 60,255,0,200,90,255 --code-px 550 --picture 770
zone dev flash-sweep --table                                     # the palette table in PROTOCOL.md
```

`--camera normal`, `harsh` or `blurred` picks one of the made-up cameras the tables in
[PROTOCOL.md](PROTOCOL.md#the-palette) are measured with. `zone dev flash-sweep` reads color
pictures for each contrast span (`--spans 255,200,170,150,120`), code width (`--widths
450,550,700`) and camera (`--cameras normal,harsh`), and prints how many codes were read in each.

A clip can be sent without a phone too: `zone dev fake-phone --identity phone.json --addr
127.0.0.1:PORT --clip "some text"` sends one as if it had just been sent (`--clip-age 600` makes it
ten minutes old, `--clip-source share` says how it was sent). Tests set `ZONE_CLIPBOARD_COMMAND` to
a command that writes a file, so no test touches the real clipboard.

### Releases

Every push runs the tests and the linter on macOS, Linux and Windows
([ci.yml](.github/workflows/ci.yml)). Pushing a tag builds a release
([release.yml](.github/workflows/release.yml)):

```sh
# set version in Cargo.toml (and Cargo.lock: cargo build does it), commit, then:
git tag v0.2.0 && git push origin v0.2.0
```

The tag must match the version in `Cargo.toml`. The workflow builds a universal program for
macOS, static programs for Linux on x86_64 and arm64, and Windows x64 and ARM64 ZIPs containing the CLI, login launcher and tray. It runs
`install.sh` and `install.ps1` against the packaged programs, and attaches the archives, `SHA256SUMS` and a filled-in
Homebrew formula to a draft release. Follow the [Mac signing and notarization instructions](mac/README.md) to attach the stapled `Zone.dmg` and replace the CLI archive, checksums and formula together. Verify the downloads before publishing the draft.
The install scripts and `zone update` find a release only once it is published and is the latest.
The formula template is [packaging/homebrew/zone.rb](packaging/homebrew/zone.rb): its header says
how to make the tap.

iroh is pinned to the 1.4 line, the same one the phone's Swift binding (`iroh-ffi` 1.2.0) uses.
Endpoint ids are written the way iroh 1.x prints them: 64 lowercase hexadecimal characters.

## License

MIT. See [LICENSE](LICENSE).
