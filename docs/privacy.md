# Privacy

- **Your computer keeps a local copy.** It lives in one SQLite file in the [data folder](cli.md#where-things-live), readable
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
  [On the phone](iphone.md#what-the-phone-sends).
- **Agents read what you let them, and what they read leaves your computer.** An MCP client that
  has zone registered can read the whole library unless you narrow it: `zone mcp install <client>
  --notes-only`, `--kinds note,meeting` or `--no-keyboard` (see [Choosing what an agent can
  see](agents.md#choosing-what-an-agent-can-see)). Whatever an agent does read is sent to the company that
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
