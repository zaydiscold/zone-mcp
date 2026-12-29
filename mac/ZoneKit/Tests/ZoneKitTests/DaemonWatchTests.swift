import XCTest
@testable import ZoneKit

final class DaemonWatchTests: XCTestCase {
    private func temporaryFolder() throws -> URL {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("zonekit-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        addTeardownBlock { try? FileManager.default.removeItem(at: folder) }
        return folder
    }

    /// Writes daemon.json the way zone does: a new file moved over the old one.
    private func writeDaemon(in folder: URL, updated: Double, relay: Bool = true, backupRead: Double = 1) throws {
        let text = """
        {"pid": 41, "version": "0.1.5", "started_at": 1000.5, "updated_at": \(updated), "relay_connected": \(relay),
         "backup": {"folder": "/b", "read_started_at": null, "read_finished_at": \(backupRead), "error": null}}
        """
        try Data(text.utf8).write(to: folder.appendingPathComponent("daemon.json"), options: .atomic)
    }

    private func askToStop(in folder: URL, at time: Double) throws {
        try Data("\(time)\n".utf8).write(to: folder.appendingPathComponent("stop.request"))
    }

    // MARK: Stopped on purpose

    func testAStopReachesOnlyWhatStartedBeforeIt() throws {
        let folder = try temporaryFolder()
        XCTAssertFalse(StopRequest.applies(in: folder, since: Date(timeIntervalSince1970: 0)), "nobody asked")
        try askToStop(in: folder, at: 500.25)
        XCTAssertTrue(StopRequest.applies(in: folder, since: Date(timeIntervalSince1970: 500.25)))
        XCTAssertTrue(StopRequest.applies(in: folder, since: Date(timeIntervalSince1970: 400)))
        XCTAssertFalse(StopRequest.applies(in: folder, since: Date(timeIntervalSince1970: 501)), "started after it, so a crash is only a crash")
        try Data().write(to: folder.appendingPathComponent("stop.request"))
        XCTAssertFalse(StopRequest.applies(in: folder, since: Date(timeIntervalSince1970: 0)))
    }

    func testAZoneStoppedOnPurposeStaysStopped() {
        XCTAssertEqual(DaemonPlanner.plan(DaemonObservation(running: false, stoppedOnPurpose: true, stableBinary: "/z")), .stayStopped)
        XCTAssertEqual(DaemonPlanner.plan(DaemonObservation(running: false, loginItemLoaded: true, stoppedOnPurpose: true, stableBinary: "/z")), .stayStopped)
        // Running is running, whatever was asked before.
        XCTAssertEqual(DaemonPlanner.plan(DaemonObservation(running: true, pid: 5, childPID: 5, stoppedOnPurpose: true, stableBinary: "/z")), .attach(.app))
    }

    // MARK: The files

    func testTheHeartbeatIsNotAChange() throws {
        let folder = try temporaryFolder()
        try writeDaemon(in: folder, updated: 1)
        let first = DaemonFiles.read(in: folder)
        // Each heartbeat carries along when the backup folder was last read.
        try writeDaemon(in: folder, updated: 61, backupRead: 60)
        XCTAssertEqual(DaemonFiles.read(in: folder), first)
        try writeDaemon(in: folder, updated: 62, relay: false)
        XCTAssertNotEqual(DaemonFiles.read(in: folder), first)
        XCTAssertEqual(DaemonFiles.startedAt(pid: 41, in: folder), Date(timeIntervalSince1970: 1000.5))
        XCTAssertNil(DaemonFiles.startedAt(pid: 42, in: folder))
    }

    func testTheWatcherSpeaksUpForChangesOnly() throws {
        let folder = try temporaryFolder()
        try writeDaemon(in: folder, updated: 1)
        let watcher = DaemonFilesWatcher(directory: folder)
        defer { watcher.stop() }
        let quiet = expectation(description: "a heartbeat, and another file in the folder")
        quiet.isInverted = true
        let changed = expectation(description: "the relay went")
        let expecting = Flag()
        watcher.start { expecting.isSet ? changed.fulfill() : quiet.fulfill() }
        try writeDaemon(in: folder, updated: 61)
        try Data("x".utf8).write(to: folder.appendingPathComponent("zone.db-wal"))
        wait(for: [quiet], timeout: 0.8)
        expecting.set()
        try writeDaemon(in: folder, updated: 62, relay: false)
        wait(for: [changed], timeout: 5)
    }

    func testTheWatcherHearsAServiceGoAndCome() throws {
        let folder = try temporaryFolder()
        try writeDaemon(in: folder, updated: 1)
        let watcher = DaemonFilesWatcher(directory: folder)
        defer { watcher.stop() }
        let gone = expectation(description: "gone"), back = expectation(description: "back")
        let returning = Flag()
        watcher.start { returning.isSet ? back.fulfill() : gone.fulfill() }
        try FileManager.default.removeItem(at: folder.appendingPathComponent("daemon.json"))
        wait(for: [gone], timeout: 5)
        returning.set()
        try writeDaemon(in: folder, updated: 2)
        wait(for: [back], timeout: 5)
    }

    // MARK: The process

    func testTheEndOfAProcessIsHeard() throws {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: "/bin/sleep")
        process.arguments = ["30"]
        try process.run()
        let pid = Int(process.processIdentifier)
        let ended = expectation(description: "ended")
        ended.assertForOverFulfill = false
        let watcher = ProcessExitWatcher()
        watcher.watch(pid: pid) { XCTAssertEqual($0, pid); ended.fulfill() }
        kill(process.processIdentifier, SIGKILL)
        wait(for: [ended], timeout: 5)

        // One that was gone before anyone watched is reported all the same.
        process.waitUntilExit()
        let gone = expectation(description: "already gone")
        gone.assertForOverFulfill = false
        let late = ProcessExitWatcher()
        late.watch(pid: pid) { _ in gone.fulfill() }
        wait(for: [gone], timeout: 5)
    }

    private final class Flag: @unchecked Sendable {
        private let lock = NSLock()
        private var value = false
        var isSet: Bool { lock.withLock { value } }
        func set() { lock.withLock { value = true } }
    }
}
