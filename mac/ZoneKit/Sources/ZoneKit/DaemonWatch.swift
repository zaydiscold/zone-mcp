import Darwin
import Foundation

// How the app notices that zone's service changed without asking `zone status` over and over:
// the files the service keeps about itself, and its process ending.

/// `zone stop` leaves the time it was asked in the file `stop.request`. As in zone itself, a
/// stop reaches only what was started before it: the file can stay behind for weeks, and a
/// service that crashed since is started again as usual.
public enum StopRequest {
    static func file(in directory: URL) -> URL { directory.appendingPathComponent("stop.request") }

    /// When stopping was last asked, if ever.
    public static func asked(in directory: URL) -> Date? {
        guard let text = try? String(contentsOf: file(in: directory), encoding: .utf8),
              let seconds = Double(text.trimmingCharacters(in: .whitespacesAndNewlines))
        else { return nil }
        return Date(timeIntervalSince1970: seconds)
    }

    /// True when a stop was asked after `since`: the last time zone was started, or was
    /// wanted by the person.
    public static func applies(in directory: URL, since: Date) -> Bool {
        guard let asked = asked(in: directory) else { return false }
        return asked >= since
    }
}

/// What the service says about itself in `daemon.json`, and whether it was asked to stop.
public struct DaemonFiles: Equatable {
    private var daemon: NSDictionary?
    private var stopAsked: Date?

    /// Reads both files, without the times that move while nothing else does: the heartbeat,
    /// and when the backup folder was last read (which each heartbeat carries along).
    public static func read(in directory: URL) -> DaemonFiles {
        var object = daemonObject(in: directory)
        object?["updated_at"] = nil
        if var backup = object?["backup"] as? [String: Any] {
            backup["read_finished_at"] = nil
            object?["backup"] = backup
        }
        return DaemonFiles(daemon: object.map { $0 as NSDictionary }, stopAsked: StopRequest.asked(in: directory))
    }

    /// When the service with this process number started. Nil when the file is about another.
    public static func startedAt(pid: Int, in directory: URL) -> Date? {
        guard let object = daemonObject(in: directory),
              (object["pid"] as? NSNumber)?.intValue == pid,
              let started = (object["started_at"] as? NSNumber)?.doubleValue
        else { return nil }
        return Date(timeIntervalSince1970: started)
    }

    private static func daemonObject(in directory: URL) -> [String: Any]? {
        guard let data = try? Data(contentsOf: directory.appendingPathComponent("daemon.json")) else { return nil }
        return (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
    }
}

/// Says when what `DaemonFiles` reads changed. zone replaces `daemon.json` in one step (a new
/// file moved over the old one), so it is the folder that is watched, not the file.
public final class DaemonFilesWatcher: @unchecked Sendable {
    private let directory: URL
    private let queue = DispatchQueue(label: "wtf.zayd.zone.mac.daemon-files", qos: .utility)
    private var source: DispatchSourceFileSystemObject?
    private var seen: DaemonFiles?
    private var lookPending = false
    private var onChange: (@Sendable () -> Void)?

    public init(directory: URL) {
        self.directory = directory
    }

    deinit { source?.cancel() }

    /// `onChange` is called on a background queue.
    public func start(_ onChange: @escaping @Sendable () -> Void) {
        queue.sync {
            guard self.onChange == nil else { return }
            self.onChange = onChange
            // The watch first: a change while the files are read is then looked at again.
            open()
            seen = DaemonFiles.read(in: directory)
        }
    }

    public func stop() {
        queue.sync {
            onChange = nil
            source?.cancel()
            source = nil
        }
    }

    private func open() {
        guard onChange != nil, source == nil else { return }
        let descriptor = Darwin.open(directory.path, O_EVTONLY)
        guard descriptor >= 0 else {
            queue.asyncAfter(deadline: .now() + 60) { [weak self] in self?.reopen() }
            return
        }
        let source = DispatchSource.makeFileSystemObjectSource(fileDescriptor: descriptor, eventMask: [.write, .delete, .rename, .revoke], queue: queue)
        source.setEventHandler { [weak self, weak source] in
            guard let self, let source, source === self.source else { return }
            if source.data.isDisjoint(with: [.delete, .rename, .revoke]) {
                self.lookSoon()
            } else {
                // The folder itself went away: watch the one that takes its place.
                source.cancel()
                self.source = nil
                self.queue.asyncAfter(deadline: .now() + 1) { [weak self] in self?.reopen() }
            }
        }
        source.setCancelHandler { close(descriptor) }
        self.source = source
        source.resume()
    }

    private func reopen() {
        open()
        look()
    }

    /// One look for a burst of changes. Most have nothing to do with the service: the library
    /// and the app's own memory are in the same folder.
    private func lookSoon() {
        guard !lookPending else { return }
        lookPending = true
        queue.asyncAfter(deadline: .now() + 0.2) { [weak self] in
            self?.lookPending = false
            self?.look()
        }
    }

    private func look() {
        guard let onChange else { return }
        let files = DaemonFiles.read(in: directory)
        guard files != seen else { return }
        seen = files
        onChange()
    }
}

/// Says when a process this app did not start ends. One process at a time.
public final class ProcessExitWatcher {
    private let queue = DispatchQueue(label: "wtf.zayd.zone.mac.process-exit", qos: .utility)
    private var source: DispatchSourceProcess?
    public private(set) var pid: Int?

    public init() {}

    deinit { source?.cancel() }

    /// Watches this process instead of the one before (nil: none). `onExit` is called on a
    /// background queue, also when the process was gone already. It can come twice.
    public func watch(pid: Int?, onExit: @escaping @Sendable (Int) -> Void) {
        guard pid != self.pid else { return }
        source?.cancel()
        source = nil
        self.pid = pid
        guard let pid else { return }
        let source = DispatchSource.makeProcessSource(identifier: pid_t(pid), eventMask: .exit, queue: queue)
        source.setEventHandler { onExit(pid) }
        self.source = source
        source.resume()
        // One that ended before the watch began may never be reported by it.
        if !ProcessLookup.isAlive(pid) {
            queue.async { onExit(pid) }
        }
    }
}
