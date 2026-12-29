#!/bin/bash
# Retakes docs/media/cli.gif and docs/media/agent.gif: the real `zone` on a made-up library.
#
#   scripts/make-terminal-gifs.sh             both, in about a minute
#   ZONE=path/to/zone scripts/make-terminal-gifs.sh
#
# Nothing real is read: the library lives in a folder of its own, on a port of its own. The answer in
# agent.gif is Claude Code's real answer over zone's MCP server. The wait for it is cut.
# Needs vhs, gifsicle, python3 and claude.
set -euo pipefail

repo="$(cd "$(dirname "$0")/.." && pwd)"
media="$repo/docs/media"
box="${ZONE_GIF_DIR:-/tmp/zone-terminal-gifs}"
port="${ZONE_PORT:-47996}"
rm -rf "$box" && mkdir -p "$box/home" "$box/zone" "$box/bin"
cp "${ZONE:-$repo/target/debug/zone}" "$box/bin/zone-real"

# `zone`, seeing only this folder.
cat > "$box/bin/zone" <<SH
#!/bin/bash
exec env -i HOME="$box/home" ZONE_HOME="$box/zone" ZONE_PORT="$port" ZONE_NAME="Studio Mac" \\
    TERM="\${TERM:-}" COLUMNS="\${COLUMNS:-}" PATH=/usr/bin:/bin "$box/bin/zone-real" "\$@"
SH
chmod +x "$box/bin/zone"
zone="$box/bin/zone"

# Two weeks of a made-up person: every line is in terminal-items.py.
python3 "$repo/scripts/terminal-items.py" > "$box/items.jsonl"
"$zone" serve --quiet >"$box/serve.log" 2>&1 &
serve=$!
trap 'kill "$serve" 2>/dev/null || true' EXIT
url="$("$zone" pair --json --no-wait | python3 -c 'import json,sys; print(json.load(sys.stdin)["url"])')"
"$zone" dev fake-phone --url "$url" --identity "$box/phone.id" --name iPhone --file "$box/items.jsonl" | grep -q '"result": "welcome"'

# Ask for real, once. The terminal then prints that answer.
question="What did I say yesterday afternoon? Short bullets, oldest first."
printf '{"mcpServers":{"zone":{"command":"%s","args":["mcp"]}}}' "$zone" > "$box/mcp.json"
(cd "$box" && claude -p "$question" --mcp-config "$box/mcp.json" --strict-mcp-config --allowedTools "mcp__zone" \
    --append-system-prompt "Answer as plain text for a terminal: no Markdown, lines under 84 characters, one line per bullet, at most 8 lines." \
    < /dev/null) > "$box/answer.txt"
printf '#!/bin/bash\nsleep 1.4\nwhile IFS= read -r line; do printf "%%s\\n" "$line"; sleep 0.16; done < "%s"\n' "$box/answer.txt" > "$box/bin/claude"
chmod +x "$box/bin/claude"

# tape NAME HEIGHT: the look both GIFs share, in the app's own colors.
tape() {
    cat <<TAPE
Output "$box/$1.gif"
Set Shell bash
Set FontFamily "Menlo"
Set FontSize 21
Set LineHeight 1.35
Set Width 1200
Set Height $2
Set Padding 34
Set Framerate 20
Set TypingSpeed 38ms
Set Theme { "name": "zone", "black": "#2A2A2A", "red": "#FF8A8A", "green": "#9AD8B0", "yellow": "#FFC27A", "blue": "#9CC4FF", "magenta": "#BCA2FD", "cyan": "#9ADBE0", "white": "#F1E9D2", "brightBlack": "#9C9788", "brightRed": "#FF8A8A", "brightGreen": "#9AD8B0", "brightYellow": "#FFC27A", "brightBlue": "#9CC4FF", "brightMagenta": "#BCA2FD", "brightCyan": "#9ADBE0", "brightWhite": "#FFFFFF", "background": "#2A2A2A", "foreground": "#F1E9D2", "selection": "#4A4460", "cursor": "#BCA2FD" }
Hide
Type "export PATH='$box/bin:/usr/bin:/bin' PS1='\\[\\e[35m\\]❯\\[\\e[0m\\] '; clear"
Enter
Sleep 400ms
Show
Sleep 500ms
TAPE
}

{ tape cli 760; cat <<'TAPE'; } > "$box/cli.tape"
Type "zone list --since yesterday --limit 4"
Enter
Sleep 2800ms
Type "zone search landlord rent"
Enter
Sleep 3s
Type "zone clip"
Enter
Sleep 2200ms
TAPE
{ tape agent 400; cat <<TAPE; } > "$box/agent.tape"
Type 'claude -p "$question"'
Enter
Sleep 7s
TAPE

for name in cli agent; do vhs --quiet "$box/$name.tape" & done
wait $(jobs -p | grep -vx "$serve")
for name in cli agent; do gifsicle -O3 --colors 64 "$box/$name.gif" -o "$media/$name.gif"; done
ls -la "$media/cli.gif" "$media/agent.gif"
