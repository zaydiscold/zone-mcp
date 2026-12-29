# zone

**Your iPhone dictations, voice notes and meeting transcripts, on your computer and inside your AI agents.**

`zone` is the computer side of [Zone for iPhone](https://apps.apple.com/app/id6830955448). Talk into your
phone, and a few seconds later the words are on your Mac, Windows or Linux computer, ready to search,
paste, export, or hand to Claude, Codex, Cursor and the other AI apps you use.

<p align="center">
  <img src="docs/media/agent.gif" width="88%" alt="Claude Code asked what was said on Wednesday between noon and 5pm, answering from the zone MCP">
</p>

## Install

### 1. Get zone on your computer

**Mac app.** Download [Zone.dmg](https://github.com/zaydiscold/zone-mcp/releases/latest/download/Zone.dmg),
drag Zone to Applications and open it. It walks you through pairing and connecting your AI apps, so you
can skip steps 2 and 3. [More about Zone for Mac](mac/README.md).

**Windows** (PowerShell). Includes the tray app.

```powershell
irm https://raw.githubusercontent.com/zaydiscold/zone-mcp/main/install.ps1 | iex
```

**Linux, or the Mac command line**

```sh
curl -fsSL https://raw.githubusercontent.com/zaydiscold/zone-mcp/main/install.sh | sh
```

### 2. Start it

```sh
zone install
```

This starts zone now and every time you log in, and connects the AI apps it finds. No admin rights needed.
Add `--no-mcp` to leave your AI apps alone.

### 3. Pair your iPhone

```sh
zone pair
```

On your iPhone, open Zone, go to **Settings > Computers > Pair a computer**, and scan the code.
That's it. Your library arrives in a moment, and new items follow by themselves over any network.

## Ask your agent

Once an AI app is connected, ask in plain words:

- "What did I say Wednesday between 12pm and 5pm?"
- "Turn my voice notes into a plan."
- "What did Ada say about the deadline in my last meeting?"
- "Use what I just sent from my phone."

`zone prompts` has ten ready to copy. `zone agents off` stops every agent from reading at once, and
`zone mcp install cursor --notes-only` shows one app just your notes. [More about agents](docs/agents.md).

## Everyday commands

```sh
zone open                            # your library in the browser: notes, meetings, history, stats
zone list --since yesterday          # what you said lately
zone search lease renewal            # find it, even when a word was misheard
zone export --format md -o notes.md  # Markdown, text, CSV or JSON
zone clip --copy                     # the last text you sent from your phone, on the clipboard
zone status                          # is it running, and when did the phone last sync
zone doctor                          # check the setup and say how to fix it
zone update                          # get the latest version
```

<p align="center">
  <img src="docs/media/cli.gif" width="88%" alt="zone stats, zone list and zone search in a terminal">
</p>

`zone clipboard on` puts text you send from your phone straight on your computer's clipboard. On a Mac or
Windows, the [Raycast extension](raycast-extension/) searches your library from the launcher.
[Every command, and the JSON for scripts](docs/cli.md).

## No network? Flash it

No Wi-Fi, no internet, no cable. Your phone plays the library as a stream of color codes, your computer's
camera reads them, and the library assembles itself tile by tile. Run `zone open --flash`.
[How Flash works](docs/flash.md).

<p align="center">
  <img src="docs/media/phone-color-flash.gif" width="26%" alt="The Zone iPhone app showing color Flash codes with a retro wave sweep between them">
  &nbsp;
  <img src="docs/media/flash-page.gif" width="70%" alt="The zone Flash page: the camera reads the codes and a mosaic of the library fills in">
</p>

## Privacy

- **It's your copy.** The library is one file on your computer that only your user can read.
- **Encrypted end to end.** Phone and computer talk directly, or through a relay that only sees encrypted
  packets. No account, no Zone server.
- **Audio is your call.** Text is what syncs. Meeting recordings come over only for computers where you
  turn on Send meeting recordings.
- **You choose what agents see.** Limit any app to certain kinds of items, or switch them all off. What an
  agent reads goes to the AI service it runs on.
- **Quiet logs.** Logs hold names and counts, never your words.

[Everything about privacy](docs/privacy.md)

## Learn more

- [Your iPhone and this computer](docs/iphone.md): what syncs, the switches on the phone, clips, backup folders
- [AI agents](docs/agents.md): supported apps, adding one by hand, views, tools
- [Flash](docs/flash.md): sync with no network
- [Command line and JSON](docs/cli.md): commands, the web page, events, settings
- [Install, update and uninstall](docs/install.md)
- [Troubleshooting](docs/troubleshooting.md)
- [Development](docs/development.md) and the [phone to computer protocol](PROTOCOL.md)
- [What's new](CHANGELOG.md)

### From source

With Rust 1.91 or newer:

```sh
cargo install --locked --git https://github.com/zaydiscold/zone-mcp zone
```

[Building from a checkout, tests and releases](docs/development.md)

Every example here uses a made-up library. MIT licensed, see [LICENSE](LICENSE).
