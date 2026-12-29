import CloudKit
import Foundation

/// The copy of the saves and the game files in iCloud (CloudKit, the private database of the
/// player), the same for the iOS, macOS and tvOS apps: a save or game files given on one
/// device reach the others. On tvOS also the options and the game in progress. tvOS has no iCloud Drive, so
/// all three use CloudKit. On a real Apple TV it is also the lasting copy: the app can write
/// only in Caches, which the system can empty (`GameFiles.tvFolder`).
///
/// One record of type `File` for each file, in the zone `Files`: `kind` (`saves`, `game`,
/// `game-yoda` or `app`), `name`, `modified` and the bytes in `file`. Each folder has a hidden list
/// (`CloudFiles.listName`) of the files and dates of the last sync:
/// - a file and its record: the side that changed since the last sync wins; when both
///   changed, the newer one;
/// - a file with no record: it goes up, but a file of the list that did not change was
///   deleted on another device, and goes;
/// - a record with no file: it comes down, but a file of the list (and the record is not
///   newer) was deleted here, and its record goes.
/// A folder with no list (the first sync, or the system emptied Caches) only takes the
/// records and sends its files: nothing is deleted.
final class CloudFiles {
    /// The container of the build (`DACloudContainer` in Info.plist, from the build setting
    /// `DA_ICLOUD`). It is empty in builds without iCloud: without the entitlement, CloudKit
    /// stops the app.
    static let shared: CloudFiles? = {
        guard !GameFiles.askForFiles, Playtest.folder == nil,
              let identifier = Bundle.main.object(forInfoDictionaryKey: "DACloudContainer") as? String,
              !identifier.isEmpty
        else { return nil }
        return CloudFiles(container: CKContainer(identifier: identifier))
    }()

    /// The hidden list of the last sync in each folder.
    static let listName = ".icloud"

    /// What a sync changed in the folders.
    struct Changes {
        var saves = false
        var game = false
    }

    private let container: CKContainer
    private let zone = CKRecordZone(zoneName: "Files")
    private var zoneReady = false
    private var running = false
    /// The calls that wait for the sync that runs.
    private var waiting: [() -> Void] = []
    private var timer: Timer?
    private var onChange: (Changes) -> Void = { _ in }

    private init(container: CKContainer) {
        self.container = container
    }

    private static let recordType = "File"

    /// The folders that the sync keeps, by kind. On tvOS also `app`: the options
    /// (`DESKADV.INI`) and the game in progress, the files at the top of the folder of the
    /// app, which the system can empty there. Each other device keeps its own.
    private static var folders: [(kind: String, url: URL)] {
        var folders = [
            ("saves", GameFiles.savesFolder), ("game", GameFiles.storedFolder),
            ("game-yoda", GameFiles.storedFolder(of: .yodaStories)),
        ]
        #if os(tvOS)
        folders.append(("app", GameFiles.appSupport))
        #endif
        return folders
    }

    /// Syncs now and each minute. `changed` gets what a sync changed in the folders, on the
    /// main thread.
    func start(_ changed: @escaping (Changes) -> Void) {
        onChange = changed
        sync()
        timer?.invalidate()
        timer = Timer.scheduledTimer(withTimeInterval: 60, repeats: true) { [weak self] _ in
            self?.sync()
        }
    }

    /// Syncs the folders with iCloud, then calls `done` on the main thread (also when a sync
    /// runs already: then at its end). Without an iCloud account or a network, nothing
    /// changes.
    func sync(_ done: @escaping () -> Void = {}) {
        waiting.append(done)
        guard !running else { return }
        running = true
        Task {
            let changes: Changes
            do {
                changes = try await syncAll()
            } catch {
                print("iCloud: \(error.localizedDescription)")
                changes = Changes()
            }
            await MainActor.run {
                running = false
                if changes.saves || changes.game {
                    onChange(changes)
                }
                let calls = waiting
                waiting = []
                calls.forEach { $0() }
            }
        }
    }

    private func syncAll() async throws -> Changes {
        guard try await container.accountStatus() == .available else {
            print("iCloud: no account")
            return Changes()
        }
        let database = container.privateCloudDatabase
        if !zoneReady {
            _ = try await database.modifyRecordZones(saving: [zone], deleting: [])
            zoneReady = true
        }
        let records = try await allRecords(database)
        var changes = Changes()
        for (kind, folder) in Self.folders {
            let changed = try await sync(
                kind: kind, folder: folder,
                records: records.filter { $0.kind == kind }, database: database)
            switch kind {
            case "saves": changes.saves = changed
            case "game", "game-yoda": changes.game = changes.game || changed
            default: break
            }
        }
        return changes
    }

    /// A record of the zone, with the fields of a file.
    private struct Remote {
        let record: CKRecord
        var kind: String { record["kind"] as? String ?? "" }
        var name: String { record["name"] as? String ?? "" }
        var modified: Date { record["modified"] as? Date ?? .distantPast }
        var file: URL? { (record["file"] as? CKAsset)?.fileURL }
    }

    private func allRecords(_ database: CKDatabase) async throws -> [Remote] {
        var records: [Remote] = []
        var token: CKServerChangeToken?
        var more = true
        while more {
            let page = try await database.recordZoneChanges(inZoneWith: zone.zoneID, since: token)
            for case .success(let change) in page.modificationResultsByID.values
            where change.record.recordType == Self.recordType {
                records.append(Remote(record: change.record))
            }
            token = page.changeToken
            more = page.moreComing
        }
        return records
    }

    /// Syncs one folder. Gives whether its files changed.
    private func sync(kind: String, folder: URL, records: [Remote],
                      database: CKDatabase) async throws -> Bool {
        let manager = FileManager.default
        try manager.createDirectory(at: folder, withIntermediateDirectories: true)
        let local = Self.files(in: folder)
        let list = Self.readList(in: folder)
        let remote = Dictionary(records.map { ($0.name, $0) }, uniquingKeysWith: { a, _ in a })
        var upload: [CKRecord] = []
        var delete: [CKRecord.ID] = []
        var changed = false

        for name in Set(local.keys).union(remote.keys) {
            let known = list?[name]
            switch (local[name], remote[name]) {
            case let (date?, nil):
                if let known, Self.same(known, date) {
                    // In the list, not changed here, and no record: deleted on another device.
                    try manager.removeItem(at: folder.appendingPathComponent(name))
                    changed = true
                } else {
                    upload.append(try Self.record(
                        kind: kind, name: name, date: date, folder: folder, zone: zone.zoneID,
                        old: nil))
                }
            case let (date?, record?):
                // The side that changed since the last sync wins; when both changed (or
                // there is no list), the newer one.
                let changedHere = known.map { !Self.same($0, date) } ?? true
                let changedThere = known.map { !Self.same($0, record.modified) } ?? true
                if Self.same(record.modified, date) {
                    break
                } else if changedThere && (!changedHere || record.modified > date) {
                    try Self.take(record, named: name, into: folder)
                    changed = true
                } else {
                    upload.append(try Self.record(
                        kind: kind, name: name, date: date, folder: folder, zone: zone.zoneID,
                        old: record.record))
                }
            case let (nil, record?):
                if let known, !(record.modified > known) {
                    // In the list, not in the folder, and not newer: deleted here.
                    delete.append(record.record.recordID)
                } else {
                    try Self.take(record, named: name, into: folder)
                    changed = true
                }
            case (nil, nil):
                break
            }
        }
        if !upload.isEmpty || !delete.isEmpty {
            let result = try await database.modifyRecords(
                saving: upload, deleting: delete, savePolicy: .allKeys, atomically: false)
            for case .failure(let error) in result.saveResults.values {
                print("iCloud: not sent (\(error.localizedDescription))")
            }
        }
        for record in upload {
            if let file = (record["file"] as? CKAsset)?.fileURL {
                try? manager.removeItem(at: file)
            }
        }
        Self.writeList(Self.files(in: folder), in: folder)
        print("iCloud: \(kind): \(upload.count) sent, \(delete.count) deleted, "
              + "\(changed ? "files changed" : "no file changed")")
        return changed
    }

    /// The plain files of `folder` and their dates.
    private static func files(in folder: URL) -> [String: Date] {
        let urls = (try? FileManager.default.contentsOfDirectory(
            at: folder, includingPropertiesForKeys: [.contentModificationDateKey, .isRegularFileKey],
            options: [.skipsHiddenFiles])) ?? []
        var files: [String: Date] = [:]
        for url in urls {
            let values = try? url.resourceValues(forKeys: [.contentModificationDateKey, .isRegularFileKey])
            if values?.isRegularFile == true, let date = values?.contentModificationDate {
                files[url.lastPathComponent] = date
            }
        }
        return files
    }

    /// Dates of the file system and of CloudKit differ below the millisecond.
    private static func same(_ a: Date, _ b: Date) -> Bool {
        abs(a.timeIntervalSince(b)) < 0.001
    }

    /// The record of a file to send: a copy of the file, so that a change of the file while
    /// it goes up does not matter.
    private static func record(kind: String, name: String, date: Date, folder: URL,
                               zone: CKRecordZone.ID, old: CKRecord?) throws -> CKRecord {
        let copy = FileManager.default.temporaryDirectory
            .appendingPathComponent(UUID().uuidString)
        try FileManager.default.copyItem(at: folder.appendingPathComponent(name), to: copy)
        let record = old ?? CKRecord(
            recordType: recordType,
            recordID: CKRecord.ID(recordName: "\(kind).\(name)", zoneID: zone))
        record["kind"] = kind
        record["name"] = name
        record["modified"] = date
        record["file"] = CKAsset(fileURL: copy)
        return record
    }

    /// Puts the bytes of `remote` in the folder, with the date of the record.
    private static func take(_ remote: Remote, named name: String, into folder: URL) throws {
        guard let source = remote.file, isPlainName(name) else { return }
        let manager = FileManager.default
        let temporary = folder.appendingPathComponent(".\(name).icloud-new")
        try? manager.removeItem(at: temporary)
        try manager.copyItem(at: source, to: temporary)
        try manager.setAttributes([.modificationDate: remote.modified], ofItemAtPath: temporary.path)
        let target = folder.appendingPathComponent(name)
        if manager.fileExists(atPath: target.path) {
            _ = try manager.replaceItemAt(target, withItemAt: temporary)
        } else {
            try manager.moveItem(at: temporary, to: target)
        }
    }

    /// A name from iCloud stays in its folder.
    private static func isPlainName(_ name: String) -> Bool {
        !name.isEmpty && !name.hasPrefix(".") && !name.contains("/") && !name.contains(":")
    }

    private static func readList(in folder: URL) -> [String: Date]? {
        guard let data = try? Data(contentsOf: folder.appendingPathComponent(listName)),
              let seconds = try? JSONDecoder().decode([String: Double].self, from: data)
        else { return nil }
        return seconds.mapValues { Date(timeIntervalSince1970: $0) }
    }

    private static func writeList(_ files: [String: Date], in folder: URL) {
        let seconds = files.mapValues(\.timeIntervalSince1970)
        guard let data = try? JSONEncoder().encode(seconds) else { return }
        try? data.write(to: folder.appendingPathComponent(listName), options: .atomic)
    }
}
