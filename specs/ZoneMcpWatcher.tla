---- MODULE ZoneMcpWatcher ----
EXTENDS Naturals

(*
 * Models how an AI client hears that agent access was switched (src/mcp.rs: Told, tell,
 * on_initialized and the four list_* requests):
 * - the client keeps four lists: tools, prompts, resources and resource templates
 * - `zone agents on|off` flips the switch in SQLite at any time, also twice between two
 *   looks of the watcher
 * - reading a list notes, for that list only, where the switch stood
 * - every 2 seconds the watcher compares the switch with what it noted for each list and
 *   says which lists changed; one message covers resources and templates (MCP has no other)
 * - the new position is noted only once the message was sent
 *
 * Key invariant, DriftIsDetectable: a client that holds a list from the other position of the
 * switch either has a message waiting that says so, or will get one at the next look.
 *
 * Left out: sending a message and noting it are one step here. In the code a read of the same
 * list with two flips of the switch would have to fit between them (microseconds).
 *)

Lists == {"tools", "prompts", "resources", "templates"}
Messages == {"tools", "prompts", "resources"}

\* The lists a message is about.
Covers(m) == IF m = "resources" THEN {"resources", "templates"} ELSE {m}

VARIABLES
  on,       \* BOOLEAN: the switch in SQLite
  holds,    \* [Lists -> BOOLEAN]: where the switch stood when the client read the list
  told,     \* [Lists -> BOOLEAN]: where the server thinks it stood (Told)
  waiting   \* [Lists -> BOOLEAN]: a "list changed" the client has not acted on yet

vars == <<on, holds, told, waiting>>

TypeOK ==
  /\ on \in BOOLEAN
  /\ holds \in [Lists -> BOOLEAN]
  /\ told \in [Lists -> BOOLEAN]
  /\ waiting \in [Lists -> BOOLEAN]

Init ==
  /\ on = TRUE
  /\ holds = [l \in Lists |-> TRUE]
  /\ told = [l \in Lists |-> TRUE]
  /\ waiting = [l \in Lists |-> FALSE]

Switch ==
  /\ on' = ~on
  /\ UNCHANGED <<holds, told, waiting>>

\* list_tools, list_prompts, list_resources, list_resource_templates.
Read(l) ==
  /\ holds' = [holds EXCEPT ![l] = on]
  /\ told' = [told EXCEPT ![l] = on]
  /\ waiting' = [waiting EXCEPT ![l] = FALSE]
  /\ UNCHANGED on

\* The watcher, for one message: `tell`. A message that could not be sent changes nothing.
Tell(m, sent) ==
  /\ \E l \in Covers(m) : told[l] # on
  /\ told' = IF sent THEN [l \in Lists |-> IF l \in Covers(m) THEN on ELSE told[l]] ELSE told
  /\ waiting' = IF sent THEN [l \in Lists |-> l \in Covers(m) \/ waiting[l]] ELSE waiting
  /\ UNCHANGED <<on, holds>>

Next ==
  \/ Switch
  \/ \E l \in Lists : Read(l)
  \/ \E m \in Messages, sent \in BOOLEAN : Tell(m, sent)

Spec == Init /\ [][Next]_vars

DriftIsDetectable ==
  \A l \in Lists : holds[l] # on => (told[l] # on \/ waiting[l])

====
