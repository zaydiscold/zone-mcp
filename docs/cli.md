# Command line and JSON

`zone --help` lists every command, and `zone <command> --help` explains one. This page covers the
everyday ones, the local web page, and the JSON that scripts and apps read. Two groups have pages of
their own: [clips and the clipboard](clips-cli.md), and [agents, prompts and MCP
settings](agents-cli.md).

| Command | What it does |
| --- | --- |
| `zone open` | Your library in the browser. `--flash` opens the Flash page. |
| `zone list`, `zone search`, `zone show` | Find and read items. |
| `zone stats`, `zone export` | Count them, or write them to a file. |
| `zone clip`, `zone clipboard on` | Text you sent from the phone. |
| `zone status`, `zone events`, `zone doctor` | How zone is doing, what happened, and how to fix things. |
| `zone pair`, `zone devices`, `zone unpair`, `zone resync` | Phones. |
| `zone name "Work laptop"` | What this computer is called on your iPhone. |
| `zone agents`, `zone prompts`, `zone mcp` | AI agents. See [agents.md](agents.md). |
| `zone start`, `zone stop`, `zone install`, `zone uninstall`, `zone update` | The program itself. See [install.md](install.md). |
| `zone import`, `zone backup-folder` | Read a Zone backup once, or keep watching a folder. |

## Find, read and export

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

## The web page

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
- **Remove** takes an item off this computer only ([more](#removing-something-from-this-computer)). Nothing on the page can delete
  anything on your iPhone.
- **Settings**: light, dark, this computer's setting or your iPhone's, the accent color (Zone for
  iPhone's five), the clipboard switch, the backup folder, which AI apps are connected and what
  they may see, what you removed, the version and whether a newer one is out, and where the data is.

Press `?` on the page for the keys: `/` search, `g n` notes, `g m` meetings, `j` and `k` to move,
`x` done, `c` copy, `e` export. Every view and filter has its own address
([page-routes.md](page-routes.md)), so `http://127.0.0.1:47813/#/notes` opens the notes.

### Removing something from this computer

**Remove** hides an item here: on the page, from agents, from the command line and from exports. It
does not touch the phone, and agents cannot do it. A removed item stays away when the phone syncs
again and when a backup is read again. It comes back only if you edit it on the phone (a newer
version is taken as you wanting it), and if you delete it on the phone it is simply deleted. For
30 days you can put it back from Settings, Removed; after that its words are erased from this
computer and only a marker remains, so that it still does not return.

From the terminal:

```sh
zone list --since yesterday zone list --kind meeting --since 2026-11-01 --until 2026-11-07 zone list
--since "2026-11-11 12:00" --until "2026-11-11 17:00" --order oldest zone search lease renewal
--kind dictation --since 30d zone show 9F1C2E6A            # an id, or the beginning of one zone
stats --by day --since 7d zone export --format md --since 2026-11-01 -o november.md zone export
--format md --kind note --unprocessed    # open notes, as a checklist zone export --format csv
--kind dictation --phone "Work phone" zone export --format jsonl > library.jsonl

## For scripts and apps

Every command that reports something takes `--json`, and those shapes are kept stable: new keys may
be added, existing ones keep their names and meaning.

| Command | What it prints |
| --- | --- |
| `zone status --json` | One object: `now`, `computer`, `daemon` (`running`, `pid`, `version` (of the zone that is running, which after an update can be older than the program), `endpoint_id`, `web_page`, `relay_connected`, `relay_url`), `daemon_running`, `phones`, `last_sync`, `backup_folder`, `backup_folder_state`, `items` (`total`, `by_kind`, `dictations_by_source`, `recordings_behind_notes` (dictations that are the recording behind a voice note in the library: the page and Zone for Mac count a voice note once, `total` less this), `unprocessed`, `oldest`, `newest`), `data_directory`, `database`. |
| `zone devices --json` | A list, one object per paired phone: `name`, `phone_id`, `endpoint_id`, `app`, `paired_at`, `last_seen`, `last_sync`, `items_received`, `last_path`. Times are Unix seconds. |
| `zone pair --json` | A new code: `id`, `url`, `endpoint_id`, `name`, `expires_at`, `expires_local`, `state` (`waiting`), `claimed` (`false`), `qr_svg` (the code as an SVG picture). With `--wait` it prints that on one line and stays until a phone has used the code or it has run out, then prints a second line: what `--check` prints. |
| `zone pair --check <id> --json` | What became of a code: `id`, `state` (`waiting`, `claimed`, `expired`, or `unknown` once a code that ran out has been forgotten), `claimed`, `expires_at`, `claimed_at`, `device` (`name`, `endpoint_id`, `app`). Exits 0 when claimed, 2 when not. |
| `zone events --json` | [The feed](#the-feed-line-by-line), one object per line. |
| `zone mcp status --json` | `zone` (this program), `automatic`, and `clients`: one object per place with `client`, `label`, `profile`, `path`, `installed`, `state` (`registered`, `registered_read_only`, `other_copy`, `not_registered`, `removed_by_you`, `unreadable`), `detail`, and for a place that starts zone (this copy or another) `read_only` and `scope` (`limited`, `kinds`, `exclude_sources`: what its agents can see). |
| `zone doctor --json` | `healthy` and `checks`: a list of `check`, `result` (`ok`, `warn`, `fail`), `detail`, `fix`. Exits 1 when something is broken. |
| `zone list --json`, `zone search --json` | `total` and `items`: `id`, `kind`, `source`, `created_at`, `updated_at`, `created_local`, `text`, `title`, `duration_s`, `words`, `engine`, `status`, `extra`, `rev`, `processed_at`, `carrier`, `device_id`, `received_at`. |
| `zone show --json`, `zone stats --json`, `zone open --print` | A list of items in full, counts by day, kind or source, and the page's link. |
| `zone clip --json` | `clip`: the newest clip (`id`, `source`, `created_at`, `created_local`, `received_at`, `age_s`, `carrier`, `device_id`, `length`, `bytes`, `lines`, `first_line`, `text`), or null when there is none. With `--copy` also `copied`, `tool`, `error`. |
| `zone clip list --json` | `total` and `clips`: the same cards without `text`, newest first. |
| `zone clipboard status --json` (and `on`, `off`) | `clipboard` (`on` or `off`), `enabled`, `available` (a clipboard tool was found), `tool`, `fix`, `max_age_s`, `daemon_running`. |
| `zone update --check --json` | `current`, `latest`, `newer`, `checked` (false when GitHub could not be asked), `page`, `note`, `update_with` (the command that updates this copy). Installs nothing. |

The clip commands are written out in full, with their exit codes, in [clips-cli.md](clips-cli.md).

### The feed, line by line

`zone events --json` prints one JSON object per line, oldest first. Four fields are on every line,
in this order:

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
| `link_rebound` | `reason`. zone restarted its network connection by itself, for example after the relay was lost. |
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
takes the same times as `zone list`. On macOS and Linux a follower ends by itself when whatever was
reading it goes away.

## Where things live

| | Data folder |
| --- | --- |
| macOS | `~/Library/Application Support/Zone` |
| Windows | `%LOCALAPPDATA%\Zone` |
| Linux | `$XDG_DATA_HOME/zone` or `~/.local/share/zone` |

Set `ZONE_HOME` to use another folder. Inside it: `zone.db` (the library), `endpoint.key` (this
computer's iroh identity), `web.token` (the web page's key), `zone.log`, `mcp-clients.json` (which
AI clients zone registered with, and which you took it out of), `audio/` (meeting recordings a phone
sent, one `.m4a` per meeting, when you turned that on), and `daemon.json` while zone is running.

Other settings, all optional: `ZONE_PORT` (web page port, default 47813), `ZONE_NAME` (this
computer's own name, when no other was chosen with `zone name`), `ZONE_RELAY_URL` (use your own iroh relay instead of the public ones; it is
then included in the pairing link), `ZONE_CLIPBOARD_COMMAND` (a command that gets a clip's text on
its standard input, used instead of the system's clipboard tool), `ZONE_NO_UPDATE_CHECK=1` (never
ask GitHub whether a newer zone is out), `ZONE_KEEP_AUDIO=0` (this computer keeps no meeting
recordings: the phone is not told it can, so it shows no switch for them and sends none).
