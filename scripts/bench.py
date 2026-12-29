#!/usr/bin/env python3
"""How fast zone answers an AI client, over real stdio, and how large its answers are.

    ZONE_HOME=/a/copy/of/the/library scripts/bench.py --zone target/release/zone
    ZONE_HOME=/a/copy scripts/bench.py --zone new/zone --against old/zone

It prints timings, sizes and counts only, never the words of an item, so it is safe to run on
a copy of a private library. The searches are made of words taken from that library (a common
one, a rarer one, a misspelled one), and are not shown. ZONE_HOME must be set and must not be
the live library: copy zone.db there first (sqlite3 zone.db ".backup /a/copy/zone.db").

Runs are interleaved when two programs are compared, so a busy computer slows both alike.
"""
import argparse, json, os, sqlite3, statistics, subprocess, sys, time


class Server:
    def __init__(self, zone):
        started = time.perf_counter()
        self.proc = subprocess.Popen([zone, "mcp"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
        self.ident = 0
        self.request("initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "bench", "version": "1"}})
        self.start_ms = (time.perf_counter() - started) * 1000
        self.send({"jsonrpc": "2.0", "method": "notifications/initialized"})

    def send(self, message):
        self.proc.stdin.write(json.dumps(message).encode() + b"\n")
        self.proc.stdin.flush()

    def request(self, method, params):
        self.ident += 1
        started = time.perf_counter()
        self.send({"jsonrpc": "2.0", "id": self.ident, "method": method, "params": params})
        while True:
            line = self.proc.stdout.readline()
            if not line:
                sys.exit("zone mcp closed its output")
            took = (time.perf_counter() - started) * 1000
            message = json.loads(line)
            if message.get("id") == self.ident:
                if "error" in message:
                    sys.exit(f"{method}: {message['error']}")
                return message["result"], took, len(line)

    def close(self):
        self.proc.stdin.close()
        self.proc.wait(timeout=10)


def cases(home):
    # Not read-only: a library that was closed cleanly has no -shm file, and only a writer makes one.
    db = sqlite3.connect(f"{home}/zone.db")
    db.execute("CREATE VIRTUAL TABLE temp.v USING fts5vocab(main, items_fts, row)")
    words = [w for w, in db.execute("SELECT term FROM temp.v WHERE length(term) BETWEEN 6 AND 11 AND term GLOB '[a-z]*' AND doc > 1 ORDER BY doc DESC, term")]
    common, middling, rare = words[0], words[min(len(words) - 1, 400)], words[-1]
    typo = middling[:2] + middling[3] + middling[2] + middling[4:]
    meeting = db.execute("SELECT id FROM items WHERE kind = 'meeting' AND deleted = 0 ORDER BY length(text) DESC LIMIT 1").fetchone()
    ids = [i for i, in db.execute("SELECT id FROM items WHERE deleted = 0 ORDER BY created_at DESC LIMIT 20")]
    found = [
        ("sync_status", "sync_status", {}),
        ("list newest 20", "list_items", {"limit": 20}),
        ("list last week", "list_items", {"when": "last week", "limit": 50}),
        ("search common word", "search_items", {"query": common}),
        ("search two words", "search_items", {"query": f"{common} {middling}"}),
        ("search rare word", "search_items", {"query": rare}),
        ("search misspelled", "search_items", {"query": typo}),
        ("search a sentence", "search_items", {"query": f"what did I say about the {middling} and {rare}"}),
        ("get 20 items", "get_items", {"ids": ids}),
        ("library_stats", "library_stats", {}),
    ]
    if meeting:
        found.append(("longest meeting", "get_meeting", {"id": meeting[0]}))
    return found


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--zone", default="target/release/zone")
    parser.add_argument("--against", help="an older zone to compare with")
    parser.add_argument("--runs", type=int, default=15)
    parser.add_argument("--starts", type=int, default=7)
    parser.add_argument("--json", help="also write the numbers here")
    args = parser.parse_args()
    home = os.environ.get("ZONE_HOME") or sys.exit("set ZONE_HOME to a copy of the library first")
    live = os.path.expanduser("~/Library/Application Support/Zone")
    if os.path.realpath(home) == os.path.realpath(live):
        sys.exit("that is the live library: copy it first")
    programs = {"zone": args.zone} | ({"against": args.against} if args.against else {})

    times = {name: {} for name in programs}
    sizes = {name: {} for name in programs}
    for _ in range(args.starts):
        for name, zone in programs.items():
            server = Server(zone)
            times[name].setdefault("start and initialize", []).append(server.start_ms)
            server.close()
    servers = {name: Server(zone) for name, zone in programs.items()}
    for name, server in servers.items():
        _, took, size = server.request("tools/list", {})
        times[name]["tools/list"], sizes[name]["tools/list"] = [took], size
    for _ in range(args.runs):
        for label, tool, arguments in cases_:
            for name, server in servers.items():
                result, took, size = server.request("tools/call", {"name": tool, "arguments": arguments})
                if result.get("isError"):
                    sys.exit(f"{label}: the tool refused its arguments")
                times[name].setdefault(label, []).append(took)
                sizes[name][label] = size
    for server in servers.values():
        server.close()

    report = {}
    print(f"{'':24}" + "".join(f"{n + ' ms':>14}{'worst':>9}{'bytes':>9}" for n in programs))
    for label in times["zone"]:
        line = f"{label:24}"
        for name in programs:
            values = times[name][label]
            middle, worst = statistics.median(values), max(values)
            report.setdefault(label, {})[name] = {"median_ms": round(middle, 2), "worst_ms": round(worst, 2), "bytes": sizes[name].get(label)}
            line += f"{middle:14.1f}{worst:9.1f}{sizes[name].get(label, 0):9}"
        print(line)
    if args.json:
        with open(args.json, "w") as out:
            json.dump(report, out, indent=2)


if __name__ == "__main__":
    cases_ = cases(os.environ["ZONE_HOME"]) if os.environ.get("ZONE_HOME") else []
    main()
