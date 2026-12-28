---- MODULE ZoneLinkSession ----
EXTENDS Naturals

(*
 * Models how a Link session gets its place, and what happens to it when its phone dials
 * again (src/link.rs: Sessions, ClaimGuard, wait_for_place, exchange):
 * - an admitted session claims its phone, which tells the phone's earlier session to close
 * - its guard is in place before it waits, so however it ends the claim is given back
 * - it waits for one of the places. The wait looks at "replaced" first, so a session that was
 *   replaced takes no place and is never told `busy`
 * - `exchange` looks at "replaced" before it takes each frame
 *
 * Sessions 1 and 2 are phone A's, 3 is phone B's, and there is one place (MAX_SESSIONS is 8),
 * so a session waits both for its own phone's earlier one and for another phone.
 *
 * Left out: a session replaced between getting its place and its first look in `exchange` is
 * still sent `welcome`. Its phone has gone to the newer session and nothing is taken from it.
 *)

Tasks == {1, 2, 3}
Phones == {"A", "B"}
Places == 1
MaxGen == 3

PhoneOf(t) == IF t = 3 THEN "B" ELSE "A"

VARIABLES
  phase,     \* [Tasks -> {"idle", "waiting", "inside", "done"}]
  gen,       \* [Tasks -> 0..MaxGen]: the number of the session's claim
  replaced,  \* [Tasks -> BOOLEAN]: the cancel it was handed with its claim
  live,      \* [Phones -> 0..MaxGen]: whose claim the phone's is now (0: none)
  nextGen,   \* 0..MaxGen
  taken,     \* 0..Places
  wrongs     \* Ghost: what was done for a session that had been replaced

vars == <<phase, gen, replaced, live, nextGen, taken, wrongs>>

TypeOK ==
  /\ phase \in [Tasks -> {"idle", "waiting", "inside", "done"}]
  /\ gen \in [Tasks -> 0..MaxGen]
  /\ replaced \in [Tasks -> BOOLEAN]
  /\ live \in [Phones -> 0..MaxGen]
  /\ nextGen \in 0..MaxGen
  /\ taken \in 0..Places
  /\ wrongs \in SUBSET {"place", "busy", "items"}

Init ==
  /\ phase = [t \in Tasks |-> "idle"]
  /\ gen = [t \in Tasks |-> 0]
  /\ replaced = [t \in Tasks |-> FALSE]
  /\ live = [p \in Phones |-> 0]
  /\ nextGen = 0
  /\ taken = 0
  /\ wrongs = {}

Note(what, t) == wrongs' = IF replaced[t] THEN wrongs \cup {what} ELSE wrongs

\* ClaimGuard: gives the claim back, unless a newer session has it by now.
Release(t) ==
  live' = IF live[PhoneOf(t)] = gen[t] THEN [live EXCEPT ![PhoneOf(t)] = 0] ELSE live

Claim(t) ==
  /\ phase[t] = "idle"
  /\ nextGen < MaxGen
  /\ nextGen' = nextGen + 1
  /\ gen' = [gen EXCEPT ![t] = nextGen + 1]
  /\ live' = [live EXCEPT ![PhoneOf(t)] = nextGen + 1]
  /\ replaced' = [u \in Tasks |-> replaced[u] \/ (gen[u] # 0 /\ gen[u] = live[PhoneOf(t)])]
  /\ phase' = [phase EXCEPT ![t] = "waiting"]
  /\ UNCHANGED <<taken, wrongs>>

\* wait_for_place: Held.
GetPlace(t) ==
  /\ phase[t] = "waiting"
  /\ ~replaced[t] \* the wait looks at this first
  /\ taken < Places
  /\ taken' = taken + 1
  /\ phase' = [phase EXCEPT ![t] = "inside"]
  /\ Note("place", t)
  /\ UNCHANGED <<gen, replaced, live, nextGen>>

\* wait_for_place: Busy, after PLACE_PATIENCE.
SayBusy(t) ==
  /\ phase[t] = "waiting"
  /\ ~replaced[t] \* and so does the end of its patience
  /\ taken = Places
  /\ phase' = [phase EXCEPT ![t] = "done"]
  /\ Note("busy", t)
  /\ Release(t)
  /\ UNCHANGED <<gen, replaced, nextGen, taken>>

\* wait_for_place: Replaced, or the connection went while it waited.
LeaveQueue(t) ==
  /\ phase[t] = "waiting"
  /\ phase' = [phase EXCEPT ![t] = "done"]
  /\ Release(t)
  /\ UNCHANGED <<gen, replaced, nextGen, taken, wrongs>>

\* exchange takes a frame of items.
TakeItems(t) ==
  /\ phase[t] = "inside"
  /\ ~replaced[t] \* looked at before each frame
  /\ Note("items", t)
  /\ UNCHANGED <<phase, gen, replaced, live, nextGen, taken>>

\* bye, replaced, silent, closed or an error.
Finish(t) ==
  /\ phase[t] = "inside"
  /\ phase' = [phase EXCEPT ![t] = "done"]
  /\ taken' = taken - 1
  /\ Release(t)
  /\ UNCHANGED <<gen, replaced, nextGen, wrongs>>

AllDone ==
  /\ \A t \in Tasks : phase[t] = "done"
  /\ UNCHANGED vars

Next ==
  \/ \E t \in Tasks :
       \/ Claim(t)
       \/ GetPlace(t)
       \/ SayBusy(t)
       \/ LeaveQueue(t)
       \/ TakeItems(t)
       \/ Finish(t)
  \/ AllDone

Spec == Init /\ [][Next]_vars

NoPlaceForReplaced == "place" \notin wrongs

NoBusyForReplaced == "busy" \notin wrongs

NoItemsFromReplaced == "items" \notin wrongs

\* Once every session has ended, no claim and no place is left behind.
NothingLeftBehind ==
  (\A t \in Tasks : phase[t] \in {"idle", "done"}) =>
    (taken = 0 /\ \A p \in Phones : live[p] = 0)

\* A session that was not replaced is the one its phone's next dial will tell to close.
LiveOwnerPreserved ==
  \A t \in Tasks :
    (phase[t] \in {"waiting", "inside"} /\ ~replaced[t]) => live[PhoneOf(t)] = gen[t]

====
