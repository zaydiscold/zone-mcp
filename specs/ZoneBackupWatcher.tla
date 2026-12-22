---- MODULE ZoneBackupWatcher ----
EXTENDS Naturals

(*
 * Models zone-mcp backup folder watcher thread & abandoned-read lifecycle in src/watch.rs:
 * - Watcher.in_flight (at most one active read for the current folder)
 * - Watcher.abandoned (threads left behind when backup_folder changed mid-read,
 *   bounded by MAX_ABANDONED and reaped once each thread exits via its DoneGuard)
 * - Published BackupWatch state in daemon.json (cleared when backup_folder is cleared)
 *)

Folders == {"none", "A", "B"}
MaxAbandoned == 2

VARIABLES
  configured,       \* Folders: current meta["backup_folder"]
  inFlightFolder,   \* Folders: "none" if no in_flight read, else folder being read
  inFlightDone,     \* BOOLEAN: whether the in_flight thread has finished (ready in channel)
  abandonedTracked, \* 0..MaxAbandoned+1: abandoned entries still tracked by Watcher
  abandonedRunning, \* 0..MaxAbandoned+1: abandoned threads actually still blocked in kernel
  publishedFolder,  \* Folders: folder currently published in daemon.json
  tickedSinceChange,\* BOOLEAN: whether tick() has run since configured last changed
  reapedSinceExit   \* BOOLEAN: whether tick() has run since an abandoned thread last exited

vars == <<configured, inFlightFolder, inFlightDone, abandonedTracked, abandonedRunning,
          publishedFolder, tickedSinceChange, reapedSinceExit>>

TypeOK ==
  /\ configured \in Folders
  /\ inFlightFolder \in Folders
  /\ inFlightDone \in BOOLEAN
  /\ abandonedTracked \in 0..(MaxAbandoned + 1)
  /\ abandonedRunning \in 0..(MaxAbandoned + 1)
  /\ publishedFolder \in Folders
  /\ tickedSinceChange \in BOOLEAN
  /\ reapedSinceExit \in BOOLEAN

Init ==
  /\ configured = "none"
  /\ inFlightFolder = "none"
  /\ inFlightDone = FALSE
  /\ abandonedTracked = 0
  /\ abandonedRunning = 0
  /\ publishedFolder = "none"
  /\ tickedSinceChange = TRUE
  /\ reapedSinceExit = TRUE

\* User changes or clears backup_folder in meta
ChangeFolder(f) ==
  /\ f \in Folders
  /\ f # configured
  /\ configured' = f
  /\ tickedSinceChange' = FALSE
  /\ UNCHANGED <<inFlightFolder, inFlightDone, abandonedTracked, abandonedRunning,
                 publishedFolder, reapedSinceExit>>

\* The active in_flight background thread finishes its scan
InFlightFinishes ==
  /\ inFlightFolder # "none"
  /\ ~inFlightDone
  /\ inFlightDone' = TRUE
  /\ UNCHANGED <<configured, inFlightFolder, abandonedTracked, abandonedRunning,
                 publishedFolder, tickedSinceChange, reapedSinceExit>>

\* One of the abandoned background threads finally unblocks and exits (setting its DoneGuard)
AbandonedThreadExits ==
  /\ abandonedRunning > 0
  /\ abandonedRunning' = abandonedRunning - 1
  /\ reapedSinceExit' = FALSE
  /\ UNCHANGED <<configured, inFlightFolder, inFlightDone, abandonedTracked,
                 publishedFolder, tickedSinceChange>>

\* Watcher::tick()
Tick ==
  LET \* Reap abandoned threads whose DoneGuard fired
      reapedTracked == abandonedRunning
  IN
  /\ tickedSinceChange' = TRUE
  /\ reapedSinceExit' = TRUE
  /\ IF inFlightFolder # "none"
     THEN IF inFlightDone
          THEN \* Active read finished: consume result, then start new folder if configured
               IF configured = "none"
               THEN /\ inFlightFolder' = "none"
                    /\ inFlightDone' = FALSE
                    /\ abandonedTracked' = reapedTracked
                    /\ publishedFolder' = "none"
                    /\ UNCHANGED abandonedRunning
               ELSE IF configured = inFlightFolder
                    THEN \* Finished for current folder (idle until next poll)
                         /\ inFlightFolder' = "none"
                         /\ inFlightDone' = FALSE
                         /\ abandonedTracked' = reapedTracked
                         /\ publishedFolder' = configured
                         /\ UNCHANGED abandonedRunning
                    ELSE \* Finished for stale folder; start reading the new configured folder
                         /\ inFlightFolder' = configured
                         /\ inFlightDone' = FALSE
                         /\ abandonedTracked' = reapedTracked
                         /\ publishedFolder' = configured
                         /\ UNCHANGED abandonedRunning
          ELSE \* Active read still running
               IF configured = inFlightFolder
               THEN \* Same folder: keep waiting
                    /\ abandonedTracked' = reapedTracked
                    /\ publishedFolder' = inFlightFolder
                    /\ UNCHANGED <<inFlightFolder, inFlightDone, abandonedRunning>>
               ELSE \* Folder changed while read is still in flight
                    IF reapedTracked >= MaxAbandoned
                    THEN \* At abandoned thread cap: do NOT spawn another thread
                         /\ abandonedTracked' = reapedTracked
                         /\ IF configured = "none"
                            THEN publishedFolder' = "none"
                            ELSE UNCHANGED publishedFolder
                         /\ UNCHANGED <<inFlightFolder, inFlightDone, abandonedRunning>>
                    ELSE \* Abandon current read; start new one only if configured # "none"
                         /\ abandonedTracked' = reapedTracked + 1
                         /\ abandonedRunning' = abandonedRunning + 1
                         /\ IF configured = "none"
                            THEN /\ inFlightFolder' = "none"
                                 /\ inFlightDone' = FALSE
                                 /\ publishedFolder' = "none"
                            ELSE /\ inFlightFolder' = configured
                                 /\ inFlightDone' = FALSE
                                 /\ publishedFolder' = configured
     ELSE \* No in_flight read
          /\ abandonedTracked' = reapedTracked
          /\ UNCHANGED abandonedRunning
          /\ IF configured = "none"
             THEN /\ inFlightFolder' = "none"
                  /\ inFlightDone' = FALSE
                  /\ publishedFolder' = "none"
             ELSE /\ inFlightFolder' = configured
                  /\ inFlightDone' = FALSE
                  /\ publishedFolder' = configured
  /\ UNCHANGED configured

Next ==
  \/ \E f \in Folders : ChangeFolder(f)
  \/ InFlightFinishes
  \/ AbandonedThreadExits
  \/ Tick

Spec == Init /\ [][Next]_vars

\* Safety: live background threads never exceed MaxAbandoned + 1
BoundedLiveThreads ==
  abandonedRunning + (IF inFlightFolder # "none" /\ ~inFlightDone THEN 1 ELSE 0) <= MaxAbandoned + 1

\* Safety: after tick() runs, tracked abandoned count matches actually-running abandoned threads
\* (finished abandoned threads never leak permanently)
NoAbandonedLeak ==
  reapedSinceExit => abandonedTracked = abandonedRunning

\* Safety: once tick() runs after clearing backup_folder to "none", daemon.json publishes "none"
PublishedMatchesClearedFolder ==
  (configured = "none" /\ tickedSinceChange) => publishedFolder = "none"

====
