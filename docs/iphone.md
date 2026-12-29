# Your iPhone and this computer

Pairing, what the phone sends, and the controls on each side. You need Zone 1.0.5 or later on the
iPhone, from the [App Store](https://apps.apple.com/app/id6830955448).

## Pair

```sh
zone pair
```

This prints a QR code and a `zone://pair?...` link. zone has to be running (`zone start`, or `zone
install` once). On the phone, open **Settings > Computers > Pair a computer** and scan the code, or
choose Paste link and paste the `zone://pair?...` text. The phone names the computer and asks before
it sends anything: answer within five minutes of scanning. The code works once and expires ten
minutes after it is shown. In a terminal, `zone pair` then waits and says so when the phone has
paired (Ctrl-C stops the waiting, not the code). The same code is available in the web page under
"Pair a phone".

A phone can pair with several computers, and a computer with several phones. Pairing needs no
network: a phone that scanned the code while offline completes the pairing with its first
[Flash](flash.md).

```sh
zone devices            # paired phones and when each last synced
zone name "Work laptop" # what this computer is called on the phone, no new pairing needed
zone unpair "My iPhone" # forget one (its items stay)
zone resync             # ask the phone to send everything again at its next sync
```

## What the phone sends

**What reaches this computer** is text: dictations as they were written into the field, voice notes,
finished meeting transcripts with the speakers' names and the time of each line, and clips.

**Audio stays on the phone unless you ask for it.** With Zone 1.0.11 or later on the iPhone, sync
once over Link. A computer that can keep recordings gets a third switch on the phone, Send meeting
recordings, which is off until you turn it on. With it on, the phone also sends this computer a
compressed copy of the audio of each finished meeting (about 11 MB an hour), earlier meetings
included, over the same encrypted connection. The meeting's page then has a player, and the time
beside each turn plays the recording from just before that turn.

**What never leaves the phone:** voice prints, the tags you put on notes, the audio of dictations
and voice notes, a dictation still being recorded, and a meeting whose transcript is not finished.

Things the phone stops keeping because they got old are not deleted here.

In Zone on the iPhone, Settings > Computers lists each paired computer, and each has its own
controls:

| On the phone | What it means here |
| --- | --- |
| **Send to this computer** | On: changes arrive a few seconds after you make them. Off: nothing reaches this computer over the network until you turn it back on, and then only what changed. Send by Flash still works while it is off. |
| **Keep what I delete here** | Off, as it starts: deleting something on the phone removes its words here too (the computer keeps a record that it existed). On: this computer is never told about your deletes and keeps its copy, so it can hold things the phone no longer has. |
| **Sync now** | Sends what is waiting. Unless Keep what I delete here is on, it also sends the list of notes and meetings the phone still has, and this computer drops any it holds beyond that list. |
| **Send everything again** | The whole library again, which is harmless. `zone resync` asks for the same from the computer's side. |
| **Send one meeting recording instead** | After a network sync with Zone 1.0.11 or later, turn on Send meeting recordings and choose this in Flash. Check the title. Confirm each part only when the page says Part saved or Recording saved for the same flash. |
| **Send by Flash** | [Flash](flash.md), for when there is no network. Its screen has "Black and white codes (for older cameras)". |
| **Send text to your computer** | See [Send text to your computer](#send-text-to-your-computer). |

`zone status` and `zone devices` say when each phone last synced, and `zone events` what each sync
brought.

## Send text to your computer

Zone on the iPhone can send a piece of text to your computer on purpose: what is on the phone's
clipboard, something shared from another app, or something you type. It is called a clip. On the
computer, `zone clip` prints the newest one and `zone clip --copy` also puts it on the clipboard.
Run `zone clipboard on` once and a clip lands on this computer's clipboard by itself, a moment after
you send it, ready to paste.

```sh
zone clip                # the newest clip: its text and nothing else, so it pipes (zone clip | less)
zone clip --copy         # and put it on this computer's clipboard
zone clip list           # recent clips: when, how it was sent, how long, the first line
zone clipboard on        # from now on, put a clip on the clipboard as it arrives
zone clipboard status    # is that on, and which clipboard tool zone uses
```

With `zone clipboard on`, only a clip that arrives over Link within two minutes of being sent is
copied. An older one (the phone was offline, or it came by Flash) is kept and your clipboard is left
alone, so nothing you sent yesterday replaces what you just copied. It is off until you turn it on.
zone writes the clipboard with what the system has: `pbcopy` on macOS, `clip.exe` on Windows, and
`wl-copy`, `xclip` or `xsel` on Linux (`zone clipboard status` says when none is there). A clip
holds up to 256 kB of text, and is kept in the library like everything else: it shows in `zone open`
with its own label, and agents can ask for it (the newest clip is "the thing I just sent you"). The
exact output for programs is in [clips-cli.md](clips-cli.md).

## Three ways items arrive

All three end in the same merge into the same database, so they can be mixed freely.

1. **Link.** A paired phone connects over [iroh](https://www.iroh.computer) whenever it has something
   new: directly on the same network, by hole punching across networks, or through an iroh relay
   when neither works. Automatic once paired.
2. **Backup folder.** Zone can already keep a backup in iCloud Drive, OneDrive or Dropbox. Point zone
   at it and it re-imports whenever the backup changes.

   ```sh
   zone backup-folder ~/Library/Mobile\ Documents/com~apple~CloudDocs/Zone\ Backups
   zone import path/to/Zone\ library.zonebackup     # or read one once
   ```
3. **Flash.** The phone shows a fast series of QR codes and the computer's camera reads them. No
   network at all. See [Flash](flash.md).

### When the three disagree

Whatever the phone itself sends, over Link or Flash, wins: it replaces the copy on the computer,
even if the computer's copy looks newer. If you delete something on the phone, the computer keeps a
record that it existed but drops its words, and if you bring it back on the phone it comes back here
too. A backup folder is treated with more care, because a backup can be old: an item from a backup
replaces the computer's copy only when it is at least as new, and a backup never brings back
something you deleted. Things the phone simply stopped keeping because they got old are never
removed here. The computer is the long-term copy.
