#!/usr/bin/env python3
"""The made-up library behind the terminal GIFs, as JSON Lines the stand-in phone sends.

Used by make-terminal-gifs.sh. Everybody and everything here is invented. Times are counted back from
today, so "yesterday afternoon" always has something in it.
"""
import datetime
import json
import random
import uuid

rng = random.Random(7)
midnight = datetime.datetime.now().replace(hour=0, minute=0, second=0, microsecond=0)

# days ago, time, kind, source, text, title
ITEMS = [
    (1, "9:05", "dictation", "keyboard", "Morning! Coffee at the usual place?"),
    (1, "10:40", "note", "note", "Idea: a reading lamp that dims with the sunset."),
    (1, "12:20", "note", "note", "Lease: the landlord says two years at the same rent if we sign by Friday."),
    (1, "13:30", "meeting", "meeting",
     "Me: Is launch still on for Tuesday?\nJordan: Yes, if the phone tests pass by Monday. Three devices are left.\n"
     "Me: Good. Priya, where is the hiring plan?\nPriya: The draft is done. Two engineers and a designer.", "Launch planning"),
    (1, "14:10", "dictation", "keyboard", "Can you look over the pricing page copy today?"),
    (1, "15:48", "note", "note", "Book the dentist for the second week of January, mornings only."),
    (1, "16:55", "dictation", "keyboard", "Dinner at seven works. Should I bring anything?"),
    (1, "19:20", "clip", "clipboard", "https://example.com/apartments/lease-checklist"),
    (2, "11:15", "dictation", "keyboard", "Just talked to the landlord, the rent stays the same if we sign this week."),
    (2, "17:30", "note", "note", "Gift ideas for Sam: film camera, a good notebook, concert tickets."),
    (4, "8:12", "note", "note", "Call the landlord about renewing the lease. Ask whether the rent changes if we sign for two years."),
    (5, "18:05", "dictation", "keyboard", "The train gets in at six, I can walk from the station."),
    (7, "9:30", "note", "note", "Groceries: oat milk, lemons, the good bread, coffee beans."),
    (9, "14:00", "dictation", "app", "Tell the review in this order: customer story, numbers, then the ask."),
]

for days, clock, kind, source, text, *title in ITEMS:
    hour, minute = map(int, clock.split(":"))
    at = (midnight - datetime.timedelta(days=days)).replace(hour=hour, minute=minute)
    seconds = at.timestamp()
    words = len(text.split())
    print(json.dumps({
        "id": str(uuid.UUID(int=rng.getrandbits(128), version=4)).upper(),
        "kind": kind, "source": source, "created_at": seconds, "updated_at": seconds + 2,
        "text": text, "title": title[0] if title else None,
        "duration_s": None if kind == "clip" else round(words / 2.6, 1),
        "engine": None, "status": None, "extra": {}, "rev": f"{rng.getrandbits(64):016x}",
    }))
