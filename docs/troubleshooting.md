# Troubleshooting

`zone doctor` checks all of this and prints the fix beside anything that is off. `zone events` says
what happened lately, and `zone.log` in the data folder has the detail (never your words).

## `zsh: killed` when running a `zone` you just built (macOS)

The new program was copied straight over the old one. Copy it beside the old one and move it into
place, as under [From source](development.md#build-from-source).

## `zone: command not found` after installing

The installer puts `zone` in `~/.local/bin`, and says so when that folder is not on your PATH, with
the line to add. Open a new terminal after adding it.

## The phone says "This computer forgot your iPhone. Pair it again"

zone refused it as not paired: the phone was unpaired here (`zone unpair`, or Unpair on the page),
or the library file was replaced with another. Run `zone pair` and scan the new code. `zone events`
shows the refusal.

## The phone says "Pairing code expired or already used"

A code works once, for one phone, for ten minutes. Run `zone pair` again (or Pair a phone on the
page) and scan the new one.

## The phone says "Version mismatch"

The phone and the computer speak different versions of the protocol. Update whichever is older:
`zone update` here, the App Store there.

## The phone says it could not reach the computer

Is zone running (`zone status`)? Is the computer awake? After a computer has been unreachable for a
while the phone tries by itself less often (up to fifteen minutes apart, to spare its battery): Sync
now on the phone tries at once. `zone status` also shows the relay: "not connected" means phones on
other networks cannot reach this computer, which a firewall or proxy that blocks outgoing HTTPS to
the relay causes (zone uses `HTTPS_PROXY` when it is set). On the same Wi-Fi the two connect
directly. When no network path works at all, use [Flash](flash.md).

## zone says `endpoint.key` is missing or does not match

`endpoint.key` is how paired phones recognize this computer, and it belongs with `zone.db`. Restore
both from the same backup of the data folder. Without a backup, run `zone stop`, move the data
folder aside, run `zone start`, and pair each phone again.

## `zone pair` says zone is not running

Run `zone start`, or `zone install` once to start it every time you log in.

## `zone serve` says zone is already running

One zone serves one data folder. `zone status` shows the one that is running, and `zone stop` stops
it.

## Something I recorded is not here

In order: `zone status` (when did the phone last sync?). On the phone, Settings > Computers > this
computer: is Send to this computer on, and does Sync now go through? A meeting arrives only once its
transcript is finished, and a dictation once it has ended. If you removed the item on this
computer's page, it stays away until you put it back from Settings, Removed.

## Something I deleted on the phone is still here

Keep what I delete here is on for this computer on the phone, or the phone has not synced since.
With that switch off, Sync now on the phone settles it.

## My agent does not see zone

`zone mcp status` shows where zone is registered. Apps that were open when you registered need a
restart (Claude Desktop only reads its settings when it starts). If a client was installed after
`zone install`, run `zone mcp install --all` once more. If the entry points at a `zone` that has
moved, `zone mcp install <client>` rewrites it.

## My agent sees one tool, `sync_status`, and says access is off

That is the agents switch. `zone agents on` turns it back on, and running servers notice within a
few seconds.

## My agent says an item or a kind does not exist

Its registration may have a limited view: `zone mcp status` says what each client sees, and `zone
mcp install <client> --kinds all` widens it. A read-only registration has no `mark_processed`:
`--read-write` gives it back.

## `get_meeting` is missing

Check that `zone --version` shows 0.1.5 or later, then reconnect the client so it starts the updated
program. Check that agent access is on and the client's view includes meetings. See
[Updating](install.md#updating).

## The backup folder is set but nothing is imported (macOS)

macOS asks once whether zone may read the folder, and zone waits for the answer. Allow it in System
Settings > Privacy & Security > Files and Folders. Running `zone backup-folder <path>` in a terminal
imports it right away with the terminal's access.

## Clips do not land on the clipboard

It is off until you run `zone clipboard on`. Then only a clip that arrives over Link within two
minutes of being sent is copied. `zone clipboard status` says which clipboard tool zone found (on
Linux it needs `wl-copy`, `xclip` or `xsel`).

## An older version is still running after an update

`zone status` names the version that is running. Run `zone stop`, then `zone start`.

## Flash will not read

Brightness up, the code filling most of the square, the phone steady. Try "Black and white codes
(for older cameras)" on the phone's Flash screen. If the page says the flash cannot be opened, the
phone is not paired with this computer: pair first.

## The page will not open, or the port is taken

`zone open` always uses the right address. If 47813 is taken zone picks a free port and `zone
status` shows it; `ZONE_PORT` sets another.
