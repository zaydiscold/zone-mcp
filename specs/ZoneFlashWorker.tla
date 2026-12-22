---- MODULE ZoneFlashWorker ----
EXTENDS Naturals

(*
 * Models the Flash thread, "Start over", closing, and a phone's row changing while its flash
 * is being opened:
 * - src/flash/worker.rs (reset, Drop, run, take)
 * - src/flash/receive.rs (import_shared, store_opened, finish)
 * - src/db.rs (touch_device says whether the row it was opened for is still there)
 *
 * reset() empties the queue, sets `cancel` and queues one Reset, all under one lock. So at most
 * one Reset waits, and it is at the front. The thread takes it under the lock and clears
 * `cancel` after letting go; a second Start over can land in between and have its `cancel`
 * cleared, which is harmless: its Reset is the very next thing taken.
 *
 * Left out: a Start over after the solve's last look at `cancel` does not stop the flash from
 * being stored. Start over forgets every flash but the ones stored, so that is what it says.
 *)

VARIABLES
  thread,     \* "idle" | "resetting" | "solving" | "opening" | "stopped"
  frames,     \* 0..2: pictures waiting
  resetWaits, \* BOOLEAN: a Reset is queued
  cancel,     \* BOOLEAN
  closing,    \* BOOLEAN
  row,        \* the phone's row: "flash" (paired by Flash), "endpoint" (it came online), "none"
  openedFor,  \* the row whose key opened the flash
  solvedCancelled, \* Ghost: a solve finished although it had been stopped
  storedForGone,   \* Ghost: a flash was stored for a row that was not there any more
  refusedPaired    \* Ghost: a flash of a paired phone was turned away for good

vars == <<thread, frames, resetWaits, cancel, closing, row, openedFor, solvedCancelled, storedForGone, refusedPaired>>

TypeOK ==
  /\ thread \in {"idle", "resetting", "solving", "opening", "stopped"}
  /\ frames \in 0..2
  /\ resetWaits \in BOOLEAN
  /\ cancel \in BOOLEAN
  /\ closing \in BOOLEAN
  /\ row \in {"flash", "endpoint", "none"}
  /\ openedFor \in {"flash", "endpoint", "none"}
  /\ solvedCancelled \in BOOLEAN
  /\ storedForGone \in BOOLEAN
  /\ refusedPaired \in BOOLEAN

Init ==
  /\ thread = "idle"
  /\ frames = 0
  /\ resetWaits = FALSE
  /\ cancel = FALSE
  /\ closing = FALSE
  /\ row = "flash"
  /\ openedFor = "none"
  /\ solvedCancelled = FALSE
  /\ storedForGone = FALSE
  /\ refusedPaired = FALSE

Picture ==
  /\ ~closing
  /\ frames < 2
  /\ frames' = frames + 1
  /\ UNCHANGED <<thread, resetWaits, cancel, closing, row, openedFor, solvedCancelled, storedForGone, refusedPaired>>

StartOver ==
  /\ ~closing
  /\ frames' = 0
  /\ resetWaits' = TRUE
  /\ cancel' = TRUE
  /\ UNCHANGED <<thread, closing, row, openedFor, solvedCancelled, storedForGone, refusedPaired>>

Close ==
  /\ ~closing
  /\ closing' = TRUE
  /\ cancel' = TRUE
  /\ UNCHANGED <<thread, frames, resetWaits, row, openedFor, solvedCancelled, storedForGone, refusedPaired>>

\* The phone's first Link session: its row takes its endpoint's id (admit).
ComesOnline ==
  /\ row = "flash"
  /\ row' = "endpoint"
  /\ UNCHANGED <<thread, frames, resetWaits, cancel, closing, openedFor, solvedCancelled, storedForGone, refusedPaired>>

Unpair ==
  /\ row # "none"
  /\ row' = "none"
  /\ UNCHANGED <<thread, frames, resetWaits, cancel, closing, openedFor, solvedCancelled, storedForGone, refusedPaired>>

\* The top of `run`, under the lock.
TakeJob ==
  /\ thread = "idle"
  /\ \/ /\ closing
        /\ thread' = "stopped"
        /\ UNCHANGED <<frames, resetWaits>>
     \/ /\ ~closing
        /\ resetWaits
        /\ resetWaits' = FALSE
        /\ thread' = "resetting"
        /\ UNCHANGED frames
     \/ /\ ~closing
        /\ ~resetWaits
        /\ frames > 0
        /\ frames' = frames - 1
        /\ thread' = "solving"
        /\ UNCHANGED resetWaits
  /\ UNCHANGED <<cancel, closing, row, openedFor, solvedCancelled, storedForGone, refusedPaired>>

\* Job::Reset, after the lock is let go.
ClearCancel ==
  /\ thread = "resetting"
  /\ cancel' = FALSE
  /\ thread' = "idle"
  /\ UNCHANGED <<frames, resetWaits, closing, row, openedFor, solvedCancelled, storedForGone, refusedPaired>>

\* The solve looks at `cancel` for the last time. Not stopped, it reads the keys and opens.
FinishSolve ==
  /\ thread = "solving"
  /\ LET stopped == cancel
     IN /\ thread' = IF stopped \/ row = "none" THEN "idle" ELSE "opening"
        /\ openedFor' = IF stopped THEN openedFor ELSE row
        /\ solvedCancelled' = (solvedCancelled \/ (cancel /\ ~stopped))
  /\ UNCHANGED <<frames, resetWaits, cancel, closing, row, storedForGone, refusedPaired>>

\* store_opened, in one transaction. When the row is not there any more nothing is stored and
\* the flash is tried again with a later picture (Outcome::NotStored), which reads the keys anew.
Store ==
  /\ thread = "opening"
  /\ LET there == row = openedFor
         forGood == FALSE
     IN /\ storedForGone' = (storedForGone \/ (there /\ row # openedFor))
        /\ refusedPaired' = (refusedPaired \/ (~there /\ forGood /\ row # "none"))
  /\ thread' = "idle"
  /\ UNCHANGED <<frames, resetWaits, cancel, closing, row, openedFor, solvedCancelled>>

Stopped ==
  /\ thread = "stopped"
  /\ UNCHANGED vars

Next ==
  \/ Picture
  \/ StartOver
  \/ Close
  \/ ComesOnline
  \/ Unpair
  \/ TakeJob
  \/ ClearCancel
  \/ FinishSolve
  \/ Store
  \/ Stopped

Spec == Init /\ [][Next]_vars

\* Start over and closing always reach a solve that is running.
SolveIsStopped ==
  (thread = "solving" /\ (resetWaits \/ closing)) => cancel

NoStoreAfterStop == ~solvedCancelled

NothingStoredForAGoneRow == ~storedForGone

APairedPhoneIsNotTurnedAway == ~refusedPaired

====
