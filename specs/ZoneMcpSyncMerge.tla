---- MODULE ZoneMcpSyncMerge ----
EXTENDS Naturals

(*
 * Models zone-mcp dual-writer database merge (Link vs Flash with sealed_at) and atomic agents toggle:
 * - src/db.rs (merge_decision, apply_items_noting_sealed, apply_one)
 * - src/agents.rs (set_enabled)
 * - src/flash/worker.rs + src/flash/receive.rs (Flash import_shared)
 * - ZoneCore/Sources/ZoneCore/Link/LinkFlash.swift (LinkFlashPayload.json emits sealed_at)
 *
 * Callers modeled:
 * - Phone syncing newer edits or deletions via Link (advancing authorityTime)
 * - Phone sealing a Flash at time sealed_at (always emitted by iOS), which may carry either a
 *   current item or an older restored backup item
 * - User toggling Agents access on/off
 *
 * Left out:
 * - SQLite lock scheduling / WAL checkpointing (verified by Rust unit tests).
 *)

VARIABLES
  storedUpdatedAt, \* 0..3 (0 = absent): item's updated_at stored on computer
  staleOverwrite,  \* Ghost: TRUE if a Flash sealed before storedUpdatedAt ever overwrote the row
  storedDeleted,   \* BOOLEAN
  agentsEnabled,   \* BOOLEAN
  agentsEventOn    \* BOOLEAN (last recorded agents_switched event matches setting)

vars == <<storedUpdatedAt, staleOverwrite, storedDeleted, agentsEnabled, agentsEventOn>>

TypeOK ==
  /\ storedUpdatedAt \in 0..3
  /\ staleOverwrite \in BOOLEAN
  /\ storedDeleted \in BOOLEAN
  /\ agentsEnabled \in BOOLEAN
  /\ agentsEventOn \in BOOLEAN

Init ==
  /\ storedUpdatedAt = 0
  /\ staleOverwrite = FALSE
  /\ storedDeleted = FALSE
  /\ agentsEnabled = TRUE
  /\ agentsEventOn = TRUE

\* Link delivers an item edit or deletion at time t (phone is authoritative for Link)
LinkApply(t, del) ==
  /\ t \in 1..3
  /\ storedUpdatedAt' = t
  /\ storedDeleted' = del
  /\ UNCHANGED <<staleOverwrite, agentsEnabled, agentsEventOn>>

\* Flash delivers an item (updated_at t) sealed on the phone at time s (t <= s).
\* Guard: a Flash sealed before a newer stored item (storedUpdatedAt > s) MUST NOT overwrite the row.
\* A Flash sealed at or after storedUpdatedAt (s >= storedUpdatedAt) is newer phone truth (even if restoring older t).
FlashApply(t, s, del) ==
  /\ t \in 1..3
  /\ s \in 1..3
  /\ t <= s
  /\ LET staleFlash == storedUpdatedAt > 0 /\ storedUpdatedAt > s
     IN IF staleFlash
        THEN UNCHANGED <<storedUpdatedAt, staleOverwrite, storedDeleted>>
        ELSE /\ storedUpdatedAt' = t
             /\ staleOverwrite' = (storedUpdatedAt > 0 /\ storedUpdatedAt > s)
             /\ storedDeleted' = del
  /\ UNCHANGED <<agentsEnabled, agentsEventOn>>

\* agents::set_enabled writes meta setting, changed_at, and event in ONE SQLite transaction
ToggleAgents ==
  /\ agentsEnabled' = ~agentsEnabled
  /\ agentsEventOn' = ~agentsEnabled
  /\ UNCHANGED <<storedUpdatedAt, staleOverwrite, storedDeleted>>

Next ==
  \/ \E t \in 1..3, del \in BOOLEAN : LinkApply(t, del)
  \/ \E t \in 1..3, s \in 1..3, del \in BOOLEAN : FlashApply(t, s, del)
  \/ ToggleAgents

Spec == Init /\ [][Next]_vars

\* Safety: a Flash sealed before storedUpdatedAt never overwrites the stored item
NoStaleFlashOverwrite ==
  ~staleOverwrite

\* Safety: agents setting and its audit event are always consistent (single transaction)
AgentsEventMatchesSetting ==
  agentsEnabled = agentsEventOn

====
