# Install, update and uninstall

The three ways to install are in the [README](../README.md#install). This page has the detail.

The scripts download the latest [release](https://github.com/zaydiscold/zone-mcp/releases), check it
against that release's `SHA256SUMS`, and need no admin rights. They put `zone` in `~/.local/bin`, or
in `%LOCALAPPDATA%\Zone\bin` on Windows, which is added to your PATH. Read them first if you like:
[install.sh](../install.sh), [install.ps1](../install.ps1). Set `ZONE_INSTALL_DIR` or `ZONE_VERSION`
to choose the folder or the version.

The Mac app, disk image and command-line program are signed with Developer ID and notarized by
Apple.

## What `zone install` does

It starts zone at login (a launchd agent on macOS, a systemd user unit on Linux, a per-user Run
entry on Windows) and adds one `zone` entry to the settings of each AI app it finds. `--no-mcp`
skips the AI apps. On macOS and Linux the login item also starts zone again if anything but `zone
uninstall` or the system stops it. To run zone by hand instead, use `zone start`, or `zone serve` to
keep it in the terminal.

## Updating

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
run them, which release is the latest, and while the web page is open zone asks at most twice a day
and the page tells you once when a newer one is out (`ZONE_NO_UPDATE_CHECK=1` turns all of that
off). With no page open and no command run, zone asks nobody. When GitHub's API will not answer (it
allows sixty questions an hour from one address), zone asks the website instead.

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

## Windows

Run the [PowerShell installer](../README.md#install), then `zone install`. The **Z beside the
clock** opens your library. Windows may put it under **Show hidden icons**. Right-click it for
recent transcriptions to copy, the last meeting, Flash, pairing, and agent access. The Developer
menu has connected apps, copyable MCP settings, diagnostics, logs, versions, restart, and updates.
To reopen a tray you quit, run `zone-tray.exe`. The receiver keeps working when the menu closes.

**Upgrading from 0.1.3 or earlier?** Run the PowerShell installer from the README once. Those
versions have an older installer built into `zone update` that installs only `zone.exe`. The current
installer also installs the tray and replaces the old VBScript login entry when it belongs to this
copy. Future updates use `zone update`.

Zone uses a per-user login entry and a windowless launcher. `zone stop` pauses the receiver, `zone
start` resumes it, and `zone uninstall` removes the login entry and closes the receiver and tray.
Your library stays on disk. For a source build, run `cargo build --release` with the MSVC toolchain
and copy `zone.exe`, `zonew.exe`, and `zone-tray.exe` from `target\release` into the same folder on
your PATH.

If the web page's usual port (47813) is taken by another program, zone picks a free one and `zone
status` shows which. `zone open` always uses the right one.

## Uninstall

```sh
zone mcp uninstall --all          # takes zone out of every AI client
zone uninstall                    # stops zone and removes the login item
```

Your library stays in the data folder. Delete that folder to remove it, then delete the `zone`
program (`~/.local/bin/zone`, or the `Zone\bin` folder under `%LOCALAPPDATA%` on Windows).
