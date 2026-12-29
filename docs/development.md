# Development

## Build from source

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

The copy goes in beside the old program and is then moved into its place, and that matters on macOS
when you build again later: copying straight over a `zone` that has run makes macOS kill the new one
as it starts (`zsh: killed`, exit 137), because the file changed under its code signature. The
install script and `zone update` do the same move.

## Test

```sh
cargo test                        # unit tests and end-to-end tests, all offline
cargo test -- --ignored           # also the tests that use iroh's public relays (needs internet), and a browser test
node tests/page/audio.mjs         # plays a recording on the real page in headless Chrome (needs Node 22 and Chrome)
ZONE_HOME=$(mktemp -d) scripts/mcp_roundtrip.py --zone target/release/zone
```

Every test runs in a temporary `ZONE_HOME` and a temporary home folder. A hidden test peer, `zone
dev fake-phone`, plays the phone's side of Link over real iroh: it pairs with a link or reconnects
with a saved identity, sends synthetic items or a JSONL file in frames, and prints the acks.
`--relay-only` removes its IP transports so every packet goes through the relay. `--audio <meeting
id>=<file.m4a>` sends a meeting's recording after its items, `--audio-chunk` sets the piece size and
`--audio-cut-after <bytes>` drops the connection part way, to test that the next run goes on from
where the file stood. The recording in `tests/page` is tones, made by the phone's encoder from a
test meeting, and holds nobody's voice.

To look at the page, or try the MCP server, without your own library, fill a throwaway one. Every
command below runs with `ZONE_HOME` set to an empty folder and the page on another port, so nothing
touches your real library or the zone that is running for it:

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

The demo library has notes to tick off, meetings with several speakers, clips, and voice notes with
their recordings. `fake-phone` needs to know which computer: `--url` with a pairing link the first
time, and after that `--identity phone.json` alone reconnects as the same phone. `--appearance` and
`--accent` make the fake phone say how Zone looks on it. Do not run `zone install` or `zone mcp
install` with these variables set: both write the folder into the login item and the clients'
settings.

Flash can be tested without a phone or a camera. `zone dev flash-encode` draws the codes a phone
would show as numbered PNG pictures, and `zone dev flash-decode` reads a folder of such pictures
back, whatever the files are called and whatever size the codes are drawn at:

```sh
zone dev flash-encode --out /tmp/frames --secret <64 hex characters> --count 200
zone dev flash-decode /tmp/frames --secret <the same 64 hex characters>            # prints counts only
ZONE_HOME=$(mktemp -d) zone dev flash-decode /tmp/frames --secret <...> --import   # also stores the items
```

Without `--secret`, flash-decode tries the keys of the phones paired with this library, the way the
page does. `scripts/flash_reference.py` is the reference for how the codes are made.

`--color` draws color pictures instead, three frames to a picture, and flash-decode reads them just
the same. `--levels r0,r1,g0,g1,b0,b1` draws them in a palette: the dark then the light level of
red, green and blue (`--levels 60,255,0,200,90,255`), the way the phone can for a designed look. The
reader is never told the palette: it works it out from each picture. `zone dev flash-read
<folder>` prints the codes found in each picture, as hexadecimal (flash frames are encrypted, so
this shows no words).

`zone dev flash-bench` times the page's QR reader on pictures made to look like a webcam's: a code
of the chosen size, scaled to a given width, turned, blurred and noisy (and with `--color`, the
three channels leaking into each other and color stored at half resolution, as webcams do). It
prints the read time and how many codes were read:

```sh
zone dev flash-bench --chunk 900 --code-px 450                   # 900 byte codes, 450 pixels wide
zone dev flash-bench --chunk 700 --tilt 10 --blur 2 --noise 10   # a harder picture
zone dev flash-bench --color --crosstalk 0.3 --code-px 550 --picture 770   # color Flash
zone dev flash-bench --chunk 900 --sample /tmp/look.png          # and save one picture to look at
zone dev flash-bench --color --camera harsh --levels 60,255,0,200,90,255 --code-px 550 --picture 770
zone dev flash-sweep --table                                     # the palette table in PROTOCOL.md
```

`--camera normal`, `harsh` or `blurred` picks one of the made-up cameras the tables in
[PROTOCOL.md](../PROTOCOL.md#the-palette) are measured with. `zone dev flash-sweep` reads color
pictures for each contrast span (`--spans 255,200,170,150,120`), code width (`--widths 450,550,700`)
and camera (`--cameras normal,harsh`), and prints how many codes were read in each.

A clip can be sent without a phone too: `zone dev fake-phone --identity phone.json --addr
127.0.0.1:PORT --clip "some text"` sends one as if it had just been sent (`--clip-age 600` makes it
ten minutes old, `--clip-source share` says how it was sent). Tests set `ZONE_CLIPBOARD_COMMAND` to
a command that writes a file, so no test touches the real clipboard.

## Releases

Every push runs the tests and the linter on macOS, Linux and Windows
([ci.yml](../.github/workflows/ci.yml)). Pushing a tag builds a release
([release.yml](../.github/workflows/release.yml)):

```sh
# set version in Cargo.toml (and Cargo.lock: cargo build does it), commit, then:
git tag v0.2.0 && git push origin v0.2.0
```

The tag must match the version in `Cargo.toml`. The workflow builds a universal program for macOS,
static programs for Linux on x86_64 and arm64, and Windows x64 and ARM64 ZIPs containing the CLI,
login launcher and tray. It runs `install.sh` and `install.ps1` against the packaged programs, and
attaches the archives, `SHA256SUMS` and a filled-in Homebrew formula to a draft release. Follow the
[Mac signing and notarization instructions](../mac/README.md) to attach the stapled `Zone.dmg` and
replace the CLI archive, checksums and formula together. Verify the downloads before publishing the
draft. The install scripts and `zone update` find a release only once it is published and is the
latest. The formula template is [packaging/homebrew/zone.rb](../packaging/homebrew/zone.rb): its
header says how to make the tap.

iroh is pinned to the 1.4 line, the same one the phone's Swift binding (`iroh-ffi` 1.2.0) uses.
Endpoint ids are written the way iroh 1.x prints them: 64 lowercase hexadecimal characters.
