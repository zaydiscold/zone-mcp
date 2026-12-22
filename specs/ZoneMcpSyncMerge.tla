---- MODULE ZoneMcpSyncMerge ----
EXTENDS Naturals

(*
 * Models zone-mcp dual-writer database merge (Link vs Flash with sealed_at),
 * local `removed` undo-table preservation, multi-phone `reconcile_live_ids`,
 * and atomic `agents::set_enabled`:
 * - src/db.rs (merge_decision, apply_items_noting_sealed, apply_one, reconcile_live_ids)
 * - src/agents.rs (set_enabled)
 * - src/flash/worker.rs + src/flash/receive.rs (Flash import_shared)
 * - ZoneCore/Sources/ZoneCore/Link/LinkFlash.swift (LinkFlashPayload.json emits sealed_at)
 *
 * Callers modeled:
 * - Phone syncing newer edits or deletions via Link (advancing storedUpdatedAt)
 * - User removing an item locally on this computer (populating the `removed` undo table)
 * - Phone sealing a Flash at time sealed_at, which may carry an older edit or deletion
 * - Either of two paired phones sending `reconcile_live_ids`, where B never said its
 *   phone_id, so its note carries none
 * - User toggling Agents access on/off
 *
 * Left out:
 * - SQLite lock scheduling / WAL checkpointing (verified by Rust unit tests).
 *)

VARIABLES
  storedUpdatedAt,       \* 0..3 (0 = absent): item's updated_at stored on computer
  staleOverwrite,        \* Ghost: TRUE if a Flash sealed before storedUpdatedAt ever overwrote the row
  storedDeleted,         \* BOOLEAN
  removedVersion,        \* 0..3 (0 = not in `removed` undo table)
  staleRemovedDrop,      \* Ghost: TRUE if a stale Flash dropped a `removed` undo row
  phoneANoteAlive,       \* BOOLEAN: a note from Phone A (it carries A's phone_id)
  phoneBNoteAlive,       \* BOOLEAN: unattributed note from Phone B (phone_id = NULL)
  phoneBPaired,          \* BOOLEAN: whether Phone B (phone_id = NULL) is also paired alongside Phone A
  agentsEnabled,         \* BOOLEAN
  agentsEventOn          \* BOOLEAN (last recorded agents_switched event matches setting)

vars == <<storedUpdatedAt, staleOverwrite, storedDeleted, removedVersion, staleRemovedDrop,
          phoneANoteAlive, phoneBNoteAlive, phoneBPaired, agentsEnabled, agentsEventOn>>

TypeOK ==
  /\ storedUpdatedAt \in 0..3
  /\ staleOverwrite \in BOOLEAN
  /\ storedDeleted \in BOOLEAN
  /\ removedVersion \in 0..3
  /\ staleRemovedDrop \in BOOLEAN
  /\ phoneANoteAlive \in BOOLEAN
  /\ phoneBNoteAlive \in BOOLEAN
  /\ phoneBPaired \in BOOLEAN
  /\ agentsEnabled \in BOOLEAN
  /\ agentsEventOn \in BOOLEAN

Init ==
  /\ storedUpdatedAt = 0
  /\ staleOverwrite = FALSE
  /\ storedDeleted = FALSE
  /\ removedVersion = 0
  /\ staleRemovedDrop = FALSE
  /\ phoneANoteAlive = TRUE
  /\ phoneBNoteAlive = TRUE
  /\ phoneBPaired = TRUE
  /\ agentsEnabled = TRUE
  /\ agentsEventOn = TRUE

\* Link delivers an item edit or deletion at time t (phone is authoritative for Link)
LinkApply(t, del) ==
  /\ t \in 1..3
  /\ IF removedVersion > 0
     THEN IF del \/ t > removedVersion
          THEN /\ removedVersion' = 0
               /\ storedUpdatedAt' = t
               /\ storedDeleted' = del
          ELSE UNCHANGED <<storedUpdatedAt, storedDeleted, removedVersion>>
     ELSE /\ storedUpdatedAt' = t
          /\ storedDeleted' = del
          /\ UNCHANGED removedVersion
  /\ UNCHANGED <<staleOverwrite, staleRemovedDrop, phoneANoteAlive, phoneBNoteAlive, phoneBPaired,
                 agentsEnabled, agentsEventOn>>

\* User removes a live stored item locally on this computer (populates `removed` undo table)
LocalRemove ==
  /\ storedUpdatedAt > 0
  /\ ~storedDeleted
  /\ removedVersion = 0
  /\ removedVersion' = storedUpdatedAt
  /\ storedDeleted' = TRUE
  /\ UNCHANGED <<storedUpdatedAt, staleOverwrite, staleRemovedDrop, phoneANoteAlive, phoneBNoteAlive,
                 phoneBPaired, agentsEnabled, agentsEventOn>>

\* Flash delivers an item (updated_at t) sealed on the phone at time s (t <= s).
\* Guard: a Flash sealed before a newer stored item (storedUpdatedAt > s) MUST NOT
\* overwrite the row OR drop its local `removed` undo entry.
FlashApply(t, s, del) ==
  /\ t \in 1..3
  /\ s \in 1..3
  /\ t <= s
  /\ LET stale == storedUpdatedAt > s
         \* Removed here in this version or a later one: it stays removed.
         stays == removedVersion > 0 /\ ~del /\ t <= removedVersion
         drops == ~stale /\ removedVersion > 0 /\ ~stays
     IN /\ removedVersion' = IF drops THEN 0 ELSE removedVersion
        /\ staleRemovedDrop' = (staleRemovedDrop \/ (drops /\ storedUpdatedAt > s))
        /\ IF stale \/ stays
           THEN UNCHANGED <<storedUpdatedAt, staleOverwrite, storedDeleted>>
           ELSE /\ storedUpdatedAt' = t
                /\ staleOverwrite' = (staleOverwrite \/ storedUpdatedAt > s)
                /\ storedDeleted' = del
  /\ UNCHANGED <<phoneANoteAlive, phoneBNoteAlive, phoneBPaired, agentsEnabled, agentsEventOn>>

\* A phone sends reconcile_live_ids with its own notes. While one phone is paired it also
\* speaks for the notes no phone's id is on, and a phone that never said its id speaks for
\* every note. Phones are counted by coalesce(phone_id, endpoint_id), so B counts too.
Reconcile(phone) ==
  /\ phone \in {"A", "B"}
  /\ phone = "B" => phoneBPaired
  /\ LET phones == IF phoneBPaired THEN 2 ELSE 1
     IN /\ phoneBNoteAlive' = (phoneBNoteAlive /\ (phone = "B" \/ phones > 1))
        /\ phoneANoteAlive' = (phoneANoteAlive /\ (phone = "A" \/ phones > 1))
  /\ UNCHANGED <<storedUpdatedAt, staleOverwrite, storedDeleted, removedVersion, staleRemovedDrop,
                 phoneBPaired, agentsEnabled, agentsEventOn>>

UnpairPhoneB ==
  /\ phoneBPaired
  /\ phoneBPaired' = FALSE
  /\ UNCHANGED <<storedUpdatedAt, staleOverwrite, storedDeleted, removedVersion, staleRemovedDrop,
                 phoneANoteAlive, phoneBNoteAlive, agentsEnabled, agentsEventOn>>

\* agents::set_enabled writes meta setting, changed_at, and event in ONE SQLite transaction
ToggleAgents ==
  /\ agentsEnabled' = ~agentsEnabled
  /\ agentsEventOn' = ~agentsEnabled
  /\ UNCHANGED <<storedUpdatedAt, staleOverwrite, storedDeleted, removedVersion, staleRemovedDrop,
                 phoneANoteAlive, phoneBNoteAlive, phoneBPaired>>

Next ==
  \/ \E t \in 1..3, del \in BOOLEAN : LinkApply(t, del)
  \/ LocalRemove
  \/ \E t \in 1..3, s \in 1..3, del \in BOOLEAN : FlashApply(t, s, del)
  \/ \E phone \in {"A", "B"} : Reconcile(phone)
  \/ UnpairPhoneB
  \/ ToggleAgents

Spec == Init /\ [][Next]_vars

\* Safety: a Flash sealed before storedUpdatedAt never overwrites the stored item
NoStaleFlashOverwrite ==
  ~staleOverwrite

\* Safety: a Flash sealed before storedUpdatedAt never destroys the local `removed` undo entry
RemovedSurvivesStaleFlash ==
  ~staleRemovedDrop

\* Safety: no phone's reconcile prunes the other's note while both are paired
NoCrossPhoneReconcilePrune ==
  phoneBPaired => (phoneANoteAlive /\ phoneBNoteAlive)

\* Safety: agents setting and its audit event are always consistent (single transaction)
AgentsEventMatchesSetting ==
  agentsEnabled = agentsEventOn

====
