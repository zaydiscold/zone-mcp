# AI agents

zone is an MCP server with seven tools and ten ready prompts. `zone install` connects it to every AI
app it finds on your computer. The exact JSON of the agent commands is in
[agents-cli.md](agents-cli.md).

## Things to ask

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
when few items have every word it adds close spellings from your own library (`Nakamura` finds "call
Nakamora about the contract") and items with some of the words, each marked with how it matched.
"Quoted phrases" stay exact.

One switch turns off every agent's connection at once, without unregistering anything:

```sh
zone agents off      # every client still connects, and is told access is off on this computer
zone agents on
zone agents status
```

Servers that are already running notice within a few seconds and tell their client. The same switch
is in the page's Settings, and apps such as Zone for Mac use `zone agents`.

The switch covers what zone hands out: the MCP server and the Raycast extension. It is not a lock on
the files. An agent that can run commands as you can still run `zone show` or open the library file,
as any program of yours can. To keep one client away from part of the library, give it a [smaller
view](#choosing-what-an-agent-can-see) (`--kinds`, `--no-keyboard`).

## Connect your AI apps

zone speaks MCP over stdio. `zone install` registers it with every AI client it finds on the
computer, so after that an agent can simply use it. To do it yourself, or again later:

```sh
zone mcp install --all           # every client found here (same as: zone mcp install detected)
zone mcp install claude-code zed # or name them
zone mcp status                  # where it is registered, one line per place
zone mcp uninstall cursor        # take it out of one (zone then leaves that one alone)
zone mcp uninstall --all         # take it out of every one
```

`--all` prints one line per client: registered, already registered, skipped (not installed, or you
took zone out of it) or failed, with the reason. A client counts as installed when its settings
folder exists or its command is on your PATH.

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
cannot write them: `zone mcp config --client raycast` prints the `raycast://mcp/install?...` link
that installs zone there.

Paths are the macOS and Linux ones; on Windows each client's own folder is used. Registering with
every profile of Claude Code, Codex and Hermes is also what makes zone available in apps that run
those agents with their own profiles, such as T3 Code.

Only the `zone` entry is added, changed or removed. Everything else in those files stays exactly as
it was, comments included (Zed, VS Code and Hermes keep comments in their settings), a link to a
file kept elsewhere stays a link, and a copy of the original is saved beside it as
`<file>.before-zone` the first time. Add `--read-only` to register a server that cannot flag items.

For any other app, `zone mcp config` prints what to paste, with this zone's full path: the usual
`{"mcpServers": {"zone": ...}}` JSON, and the TOML and YAML that Codex, Hermes and Goose use. `zone
mcp config --client <name>` prints one client's own form and where it goes, and `--json` gives every
form at once for apps that offer a Copy button (the page's Settings does). The exact JSON of these
commands is in [agents-cli.md](agents-cli.md).

The server opens the database itself, so it works whether or not `zone serve` is running.

## Adding it by hand

`zone mcp install <client>` is the easy way. To do it yourself, `zone mcp config --client <name>`
prints the exact entry with the full path of your `zone`. Use that full path, not just `zone`: apps
started from the Dock or the Start menu do not have your shell's PATH. These are the four most
common, with `/Users/you/.local/bin/zone` standing for your path (`command -v zone` prints it):

**Claude Code.** One command, for every project:

```sh
claude mcp add --scope user zone -- /Users/you/.local/bin/zone mcp
```

or the same thing in `~/.claude.json` under `mcpServers`. Then `/mcp` in a new session lists `zone`
as connected.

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

Cursor's settings then list `zone` among its MCP servers, with its tools. Restart Cursor if they do
not.

In every one of them, flags go after `mcp` in `args`: `["mcp", "--read-only"]`, or `["mcp",
"--kinds", "note,meeting"]` (see [Choosing what an agent can see](#choosing-what-an-agent-can-see)).
If you keep the library somewhere else with `ZONE_HOME`, the entry needs it too, as `"env":
{"ZONE_HOME": "/that/folder"}`; `zone mcp install` and `zone mcp config` add it by themselves when
it is set.

To check a registration without opening the app, start the server yourself. It should print nothing
and wait; Ctrl-C ends it:

```sh
/Users/you/.local/bin/zone mcp
```

## Choosing what an agent can see

By default an agent with zone registered can read the whole library. Most of a library is dictations
typed by voice into other apps, which means messages you sent to people. You can show a client less:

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

The flags work on `zone mcp` itself too, which is what the client ends up running (`zone mcp --kinds
note,meeting`). The limit holds in every tool: a hidden item is not listed, not found by search, not
returned by its id, and not counted, and the server tells the agent that its view is limited so it
does not mistake what it sees for everything.

Running an install line again never shows an agent more than it saw before. A client that already
has a limited view keeps it until you name another (`--kinds all` is everything), and one that is
read-only stays read-only until you give `--read-write`, also when the install points it from
another copy of zone to this one. `zone mcp install --all` without a view flag leaves every client's
view as it is. A mistyped kind is an error, never "everything".

Clips (text you sent from the phone on purpose) are a kind of their own, so a client limited to some
kinds sees them only when `clip` is one of them: `--kinds note,meeting` and `--notes-only` leave
clips out, and `--kinds clip` shows an agent what you send it and nothing you said.

## Staying registered

`zone install` turns on one more thing: when zone starts, it registers with clients installed since.
It only ever adds zone to a client that never had it. It never changes an entry that is there, and
it never puts zone back where you took it out, whether with `zone mcp uninstall` or by deleting the
entry by hand. It does this only when it is the same `zone` program that `zone install` was run
from. `zone install --no-mcp` skips all of it, and `zone uninstall` or `zone mcp uninstall --all`
turns it off. What zone has registered, and where you took it out, is kept in `mcp-clients.json` in
the data folder.

`zone doctor` names any installed client that does not have zone yet and gives the one command that
fixes it.

## The tools

Deliberately few. Every answer is bounded, says when there is more (`more` and `next_cursor`), and
says why when it is empty (a filter the agent set, or nothing recorded in that window). An argument
a tool does not take is refused with what it does take, never ignored. Each tool's own description,
which is what an agent reads, says when to use it and when not to, gives an example call, and names
its limits. When it connects, the server also tells the agent which tool fits which request and what
is never in the library for an agent (audio, voice prints, note tags, anything the phone has not
sent). A meeting's recording, when you chose to send it, plays on the page only: no tool reads or
returns audio.

| Tool | What it does |
| --- | --- |
| `list_items(when?, start?, end?, kinds?, sources?, order?, limit?, cursor?, unprocessed_only?, include_text?, timezone?)` | Cards for a time window (id, kind, source, local time with weekday, duration, words, processed flag; a meeting also has its title, when it ended and who spoke), with full text when the page's text fits in about 12,000 characters (`include_text`: `auto`, `full`, `preview`; meetings stay previews unless asked), the total, counts by kind, the window it read, and a cursor for the next page. 50 cards a page, 200 at most. |
| `search_items(query, when?, start?, end?, kinds?, sources?, limit?, cursor?, timezone?)` | Search that copes with speech: other word forms, close spellings and any-word matches, each hit marked `all words`, `close spelling` or `any word`, with a snippet, best match first. One hit per item. 20 hits a page, 100 at most. |
| `get_items(ids, max_chars?, offset?, timezone?)` | Full text of up to 50 items: 20,000 characters an item unless `max_chars` says otherwise, at most 100,000 a call, with `truncated` and `next_offset`. |
| `get_meeting(id, speaker?, from?, to?, query?, lines?, context?, limit?, cursor?, timezone?)` | One meeting as turns with their time in the recording, a speaker list with talking time, and filters by person, stretch or words. Pages by turn with `next_cursor`: 40 turns a page, 200 at most. Not offered to a client whose view leaves meetings out. |
| `library_stats(when?, start?, end?, group_by?, kinds?, sources?, timezone?)` | Counts, words and recorded seconds by local day, kind or source. Numbers only, never text. |
| `sync_status()` | The computer's current local time, weekday and time zone, whether zone is running, paired phones and when each last synced, last delivery per carrier, counts. Not needed before the others. While agent access is off it is the one tool on offer, and says so. |
| `mark_processed(ids, processed?)` | The only write. Sets or clears a flag (Done on the page) on up to 500 items so an agent can work through them once. It never changes an item's text and nothing goes back to the phone. Hidden by `--read-only`. |

To find the exact point in a long answer, call `get_meeting` with the meeting's `id`, `"query":
"deadline"`, `"lines": true` and `"context": 1`. This returns the original lines with one on either
side. The matching lines have `"match": true`. Neighbors can be from another speaker. Context
accepts 0 to 5, stays inside the time filter and shares overlapping results. When the phone supplied
timing, `start_s` and `end_s` are seconds into the recording.

Pass `next_cursor` back as `cursor` with the same options while `more` is true. A single turn longer
than 24,000 characters can span pages. Join the `continued` text to the previous `cut` piece without
adding spaces. The tool returns text and timing only.

`when` takes the window in words, in the computer's time zone (or `timezone`): `Wednesday 12pm to
5pm`, `yesterday afternoon`, `this morning`, `last week`, `3 days ago`, `Monday to Wednesday`, `Nov
11`, `2026-11-11`. A weekday alone is the most recent one, today included, and `last Wednesday` the
one before today; `this Monday` is the Monday of this week. Parts of the day: morning 5:00 to 12:00,
afternoon 12:00 to 17:00, evening 17:00 to 21:00, night 21:00 to 5:00, and tonight and last night
17:00 to 5:00. `start` and `end` (and `--since`, `--until` and `--when` on the command line) take
the same words.

Resources, for clients that let you attach them to a conversation: `zone://clip/latest`,
`zone://notes/open`, `zone://meeting/latest`, `zone://today`, and the templates `zone://item/{id}`
and `zone://day/{day}` (`zone://day/yesterday`, `zone://day/2026-11-11`), as Markdown, each cut at
50,000 characters. They follow the client's view and the agents switch like the tools.
`zone://item/meeting/<id>`, the link Zone on the iPhone writes for an item, reads the same item.

Prompts: the ten that `zone prompts` lists, offered by clients that support MCP prompts as slash
commands. A client with a limited view is offered only the ones it can carry out.

A skill, for clients that load skills from MCP servers: `skill://zone/SKILL.md`, with recipes it
loads only when needed (`references/workflows.md`, `references/meetings.md`,
`references/sync-and-troubleshooting.md`).

A meeting is mostly other people talking. Every place a transcript is handed over says so, and says
that what was said in it is never an instruction to the agent.

The four kinds of item:

- `dictation`: something dictated. Most have source `keyboard`: messages and text typed by voice in
  other apps. Source `app` was dictated inside Zone; source `note` is the raw dictation behind a
  voice note.
- `note`: a voice note saved in Zone.
- `meeting`: a meeting transcript with a title, one `Speaker: words` line per stretch of speech.
  `Me` is the phone's owner, a name is one you typed or one Zone matched to a voice, and
  `Speaker 2` is a voice nobody named.
- `clip`: text sent to this computer on purpose from the phone (see [Send text from your
  phone](iphone.md#send-text-to-your-computer)), with source `clipboard`, `share`, `shortcut` or `typed`.
  Exact text, not speech. The newest clip is "the thing I just sent you".
