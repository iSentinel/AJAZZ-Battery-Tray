import AppKit
import Foundation
import IOKit.hid
import ServiceManagement

/// Reads battery and can set only the dock's documented on-board clock.
enum ApexBattery {
    enum Status {
        case battery(Int)
        case notConnected
        case unavailable
    }

    private static let vendorID = 0x3151
    private static let productID = 0x5007
    private static let usagePage = 0xFFFF
    private static let usage = 0x02

    /// Decode a battery feature reply.
    ///
    /// macOS may return the report ID 0x05 or strip it from the dock's
    /// unnumbered report; both are reduced to the same body here.
    /// Body offsets: 0 ready, 1 keyboard battery, 2 mouse battery,
    /// 3 keyboard link, 4 mouse link (0 online, 1 asleep), 5 can send,
    /// 6 device type (2 mouse, 3 both), 8 radio start-up flag.
    static func parse(_ report: [UInt8]) -> Int? {
        let body = report.first == 0x05 ? Array(report.dropFirst()) : report
        guard body.count >= 3, (1...100).contains(Int(body[2])) else {
            return nil
        }
        if isMouseStatus(body) {
            // A sleeping AJ159 (body[4] = 1) keeps an old charge in body[2].
            return body[4] == 0 && body[5] == 1 && body[8] == 0
                ? Int(body[2]) : nil
        }
        return body[0] == 0 && body[1] == 0 ? Int(body[2]) : nil
    }

    /// The shared-receiver "mouse status" layout (see parse).
    private static func isMouseStatus(_ body: [UInt8]) -> Bool {
        return body.count >= 9 && body[0] <= 1 && body[3] <= 1 &&
            body[4] <= 1 && body[5] <= 1 && body[8] <= 1 &&
            (body[6] == 2 || body[6] == 3)
    }

    static func read() -> Status {
        let manager = IOHIDManagerCreate(kCFAllocatorDefault, IOOptionBits(kIOHIDOptionsTypeNone))
        let criteria: [String: Any] = [
            kIOHIDVendorIDKey as String: vendorID,
            kIOHIDProductIDKey as String: productID
        ]
        IOHIDManagerSetDeviceMatching(manager, criteria as CFDictionary)
        guard IOHIDManagerOpen(manager, IOOptionBits(kIOHIDOptionsTypeNone)) == kIOReturnSuccess else {
            return .unavailable
        }
        defer { IOHIDManagerClose(manager, IOOptionBits(kIOHIDOptionsTypeNone)) }

        guard let found = IOHIDManagerCopyDevices(manager) as? Set<IOHIDDevice>,
              !found.isEmpty else {
            return .notConnected
        }
        var attempted = false
        for device in found where matchesVendorUsage(device) {
            attempted = true
            if let value = poll(device) { return .battery(value) }
        }
        return attempted ? .unavailable : .notConnected
    }

    /// Builds the documented 64-byte macOS feature payload for dock RTC updates.
    static func makeClockPayload(_ date: Date) -> [UInt8] {
        let fields = Calendar.current.dateComponents(
            [.year, .month, .day, .hour, .minute, .second], from: date)
        let year = fields.year ?? 2000
        var payload = [UInt8](repeating: 0, count: 64)
        payload[0] = 0x28
        payload[7] = 0xD7
        payload[8] = UInt8((year >> 8) & 0xFF)
        payload[9] = UInt8(year & 0xFF)
        payload[10] = UInt8(fields.month ?? 1)
        payload[11] = UInt8(fields.day ?? 1)
        payload[12] = UInt8(fields.hour ?? 0)
        payload[13] = UInt8(fields.minute ?? 0)
        payload[14] = UInt8(fields.second ?? 0)
        return payload
    }

    /// Transfers local wall-clock time to the same vendor HID collection.
    static func syncClock() -> Bool {
        let manager = IOHIDManagerCreate(kCFAllocatorDefault, IOOptionBits(kIOHIDOptionsTypeNone))
        let criteria: [String: Any] = [
            kIOHIDVendorIDKey as String: vendorID,
            kIOHIDProductIDKey as String: productID
        ]
        IOHIDManagerSetDeviceMatching(manager, criteria as CFDictionary)
        guard IOHIDManagerOpen(manager, IOOptionBits(kIOHIDOptionsTypeNone)) == kIOReturnSuccess else {
            return false
        }
        defer { IOHIDManagerClose(manager, IOOptionBits(kIOHIDOptionsTypeNone)) }
        guard let found = IOHIDManagerCopyDevices(manager) as? Set<IOHIDDevice> else {
            return false
        }
        for device in found where matchesVendorUsage(device) {
            if sendClock(device) { return true }
        }
        return false
    }


    /// Gate every SetReport call to supported telemetry or RTC packets.
    static func validClockFrame(_ data: [UInt8]) -> Bool {
        guard data.count == 64, data[0] == 0x28, data[7] == 0xD7,
              data[1..<7].allSatisfy({ $0 == 0 }),
              data[15...].allSatisfy({ $0 == 0 }) else { return false }
        let year = Int(data[8]) * 256 + Int(data[9])
        let month = Int(data[10])
        let day = Int(data[11])
        let hour = Int(data[12])
        let minute = Int(data[13])
        let second = Int(data[14])
        guard (2020...2099).contains(year), (1...12).contains(month) else {
            return false
        }
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
        let days = [31, leap ? 29 : 28, 31, 30, 31, 30,
                    31, 31, 30, 31, 30, 31]
        return day >= 1 && day <= days[month - 1] &&
               hour < 24 && minute < 60 && second < 60
    }

    static func validTelemetryFrame(_ data: [UInt8]) -> Bool {
        return (65...256).contains(data.count) && data[0] == 0 &&
               data[1] == 0xF7 && data[2...].allSatisfy({ $0 == 0 })
    }

    private static func sendClock(_ device: IOHIDDevice) -> Bool {
        guard IOHIDDeviceOpen(device, IOOptionBits(kIOHIDOptionsTypeNone)) == kIOReturnSuccess else {
            return false
        }
        defer { IOHIDDeviceClose(device, IOOptionBits(kIOHIDOptionsTypeNone)) }
        let payload = makeClockPayload(Date())
        guard validClockFrame(payload) else { return false }
        let status = payload.withUnsafeBufferPointer { data in
            IOHIDDeviceSetReport(device, kIOHIDReportTypeFeature,
                                 CFIndex(payload[0]), data.baseAddress!, data.count)
        }
        return status == kIOReturnSuccess
    }


    /// Reads public HID product metadata without sending a device command.
    static func diagnostics() -> String {
        let manager = IOHIDManagerCreate(kCFAllocatorDefault, IOOptionBits(kIOHIDOptionsTypeNone))
        let criteria: [String: Any] = [
            kIOHIDVendorIDKey as String: vendorID,
            kIOHIDProductIDKey as String: productID
        ]
        IOHIDManagerSetDeviceMatching(manager, criteria as CFDictionary)
        guard IOHIDManagerOpen(manager, IOOptionBits(kIOHIDOptionsTypeNone)) == kIOReturnSuccess else {
            return "Unable to open HID manager."
        }
        defer { IOHIDManagerClose(manager, IOOptionBits(kIOHIDOptionsTypeNone)) }
        guard let found = IOHIDManagerCopyDevices(manager) as? Set<IOHIDDevice> else {
            return "No compatible receiver detected."
        }
        let matched = found.filter { matchesVendorUsage($0) }
        let product = matched.first.flatMap {
            IOHIDDeviceGetProperty($0, kIOHIDProductKey as CFString) as? String
        } ?? "unknown"
        return "VID:PID: 3151:5007\n" +
               "Product name: \(product)\n" +
               "Matching vendor HID collections: \(matched.count)\n" +
               "Usage page / usage: FFFF / 0002\n" +
               "Firmware / display capabilities: not queried\n" +
               "No serial numbers or private USB paths are shown."
    }

    private static func matchesVendorUsage(_ device: IOHIDDevice) -> Bool {
        let page = (IOHIDDeviceGetProperty(device, kIOHIDPrimaryUsagePageKey as CFString) as? NSNumber)?.intValue
        let item = (IOHIDDeviceGetProperty(device, kIOHIDPrimaryUsageKey as CFString) as? NSNumber)?.intValue
        return page == usagePage && item == usage
    }

    private static func poll(_ device: IOHIDDevice) -> Int? {
        guard IOHIDDeviceOpen(device, IOOptionBits(kIOHIDOptionsTypeNone)) == kIOReturnSuccess else {
            return nil
        }
        defer { IOHIDDeviceClose(device, IOOptionBits(kIOHIDOptionsTypeNone)) }
        // Match the receiver's Windows request: report ID 0, first payload byte 0xF7.
        for count in [65, 67] {
            var request = [UInt8](repeating: 0, count: count)
            request[1] = 0xF7
            guard validTelemetryFrame(request) else { continue }
            let write = request.withUnsafeBufferPointer { data in
                IOHIDDeviceSetReport(device, kIOHIDReportTypeFeature, 0, data.baseAddress!, data.count)
            }
            guard write == kIOReturnSuccess else { continue }
            Thread.sleep(forTimeInterval: 0.03)
            // Report 00 is the dock's real (unnumbered) report; on Linux it
            // returned the AJ159 charge, so it is the fallback after 05.
            for reportID in [0x05, 0x00] {
                if let percent = getReply(device, count: count, reportID: reportID) {
                    return percent
                }
            }
        }
        return nil
    }

    /// Read one battery reply with the given report ID and decode it.
    private static func getReply(_ device: IOHIDDevice, count: Int, reportID: Int) -> Int? {
        var reply = [UInt8](repeating: 0, count: count)
        reply[0] = UInt8(reportID)
        var actualLength: CFIndex = count
        let read = reply.withUnsafeMutableBufferPointer { data in
            IOHIDDeviceGetReport(device, kIOHIDReportTypeFeature,
                                 CFIndex(reportID), data.baseAddress!, &actualLength)
        }
        guard read == kIOReturnSuccess && actualLength >= 3 else { return nil }
        return parse(Array(reply.prefix(Int(actualLength))))
    }
}

/// Native AppKit menu bar user interface, without a Dock window.
final class TrayController: NSObject, NSApplicationDelegate {
    private var statusItem: NSStatusItem!
    private var statusMenu: NSMenu!
    private var detailItem: NSMenuItem!
    private var clockItem: NSMenuItem!
    private var lastClockAttempt = Date.distantPast
    private var receiverWasPresent = false
    private var manualClockSync = false
    private var timer: Timer?
    private var polling = false
    private let batteryHistory = BatteryHistoryWriter()
    private let batteryAlerts = BatteryAlertPolicy()
    private var historyWindow: BatteryHistoryWindowController?
    private var bluetoothWindow: BluetoothBatteryWindowController?
    private var startupMenuItem: NSMenuItem?
    private var intervalItems = [NSMenuItem]()
    private var displayedStatus = ApexBattery.Status.unavailable
    private var lastClockSent: Bool?
    private let updater = AppUpdater()

    func applicationDidFinishLaunching(_ notification: Notification) {
        NSApp.setActivationPolicy(.accessory)
        statusItem = NSStatusBar.system.statusItem(
            withLength: NSStatusItem.variableLength)
        statusItem.button?.title = "🔋?"
        buildStatusMenu()
        configureTimer()
        refresh()
        updater.schedule()
    }

    private func command(_ key: String, _ action: Selector) -> NSMenuItem {
        let item = NSMenuItem(title: AppText.text(key),
                              action: action, keyEquivalent: "")
        item.target = self
        return item
    }

    private func buildStatusMenu() {
        statusMenu = NSMenu(title: "AJAZZ Battery Tray")
        detailItem = NSMenuItem(
            title: AppText.text("Checking 2.4 GHz receiver…"),
            action: nil, keyEquivalent: "")
        detailItem.isEnabled = false
        statusMenu.addItem(detailItem)
        statusMenu.addItem(.separator())
        statusMenu.addItem(command("Refresh now", #selector(refresh)))
        statusMenu.addItem(command("Battery history chart...",
                                   #selector(showBatteryHistory)))
        statusMenu.addItem(command("Check connected Bluetooth battery...",
                                   #selector(showBluetoothBattery)))
        statusMenu.addItem(command("Sync dock time now", #selector(syncClockNow)))
        clockItem = NSMenuItem(title: "", action: nil, keyEquivalent: "")
        clockItem.isEnabled = false
        updateClockStatus()
        statusMenu.addItem(clockItem)
        statusMenu.addItem(.separator())
        let settings = NSMenuItem(title: AppText.text("Settings"),
                                  action: nil, keyEquivalent: "")
        settings.submenu = buildSettingsMenu()
        statusMenu.addItem(settings)
        let diagnostics = NSMenuItem(title: AppText.text("Diagnostics"),
                                     action: nil, keyEquivalent: "")
        diagnostics.submenu = buildDiagnosticsMenu()
        statusMenu.addItem(diagnostics)
        statusMenu.addItem(command("Check for updates...", #selector(checkForUpdates)))
        statusMenu.addItem(.separator())
        statusMenu.addItem(command("Quit AJAZZ Battery Tray", #selector(quit)))
        statusItem.menu = statusMenu
        refreshStartupMenu()
    }

    private func buildDiagnosticsMenu() -> NSMenu {
        let menu = NSMenu(title: AppText.text("Diagnostics"))
        menu.addItem(command("Device diagnostics...", #selector(showDiagnostics)))
        menu.addItem(command("Copy diagnostic report", #selector(copyDeviceReport)))
        menu.addItem(command("Open battery history folder...",
                              #selector(openHistoryFolder)))
        return menu
    }

    private func buildSettingsMenu() -> NSMenu {
        let menu = NSMenu(title: AppText.text("Settings"))
        let notifications = NSMenuItem(title: AppText.text("Notifications"),
                                       action: nil, keyEquivalent: "")
        notifications.submenu = buildNotificationsMenu()
        menu.addItem(notifications)
        let interval = NSMenuItem(title: AppText.text("Refresh interval"),
                                  action: nil, keyEquivalent: "")
        interval.submenu = buildIntervalMenu()
        menu.addItem(interval)
        let auto = command("Auto-sync dock clock (5 min)",
                           #selector(toggleClockSync(_:)))
        auto.state = autoClockEnabled ? .on : .off
        menu.addItem(auto)
        let history = command("Record battery history", #selector(toggleBatteryHistory(_:)))
        history.state = historyEnabled ? .on : .off
        menu.addItem(history)
        let startup = command("Start at login", #selector(toggleLoginStartup(_:)))
        startupMenuItem = startup
        menu.addItem(startup)
        menu.addItem(command("Open Login Items settings...",
                              #selector(openLoginItemsSettings)))
        let updates = command("Automatically check for updates",
                              #selector(toggleAutomaticUpdates(_:)))
        updates.state = updater.automaticChecks ? .on : .off
        menu.addItem(updates)
        menu.addItem(.separator())
        let language = NSMenuItem(title: AppText.text("Language"),
                                  action: nil, keyEquivalent: "")
        language.submenu = buildLanguageMenu()
        menu.addItem(language)
        return menu
    }

    private func buildNotificationsMenu() -> NSMenu {
        let menu = NSMenu(title: AppText.text("Notifications"))
        let low = command("Low battery notifications",
                          #selector(toggleLowBatteryAlerts(_:)))
        low.state = lowAlertsEnabled ? .on : .off
        menu.addItem(low)
        let thresholds = NSMenuItem(
            title: AppText.text("Battery notification thresholds"),
            action: nil, keyEquivalent: "")
        let levels = NSMenu()
        for threshold in [50, 25, 10] {
            let item = NSMenuItem(
                title: AppText.format("Below %d%%", threshold),
                action: #selector(toggleBatteryThreshold(_:)), keyEquivalent: "")
            item.tag = threshold
            item.target = self
            item.state = thresholdEnabled(threshold) ? .on : .off
            levels.addItem(item)
        }
        thresholds.submenu = levels
        menu.addItem(thresholds)
        let disconnect = command("Notify on receiver disconnect",
                                  #selector(toggleDisconnectAlerts(_:)))
        disconnect.state = disconnectAlertsEnabled ? .on : .off
        menu.addItem(disconnect)
        return menu
    }

    private func buildIntervalMenu() -> NSMenu {
        let menu = NSMenu()
        intervalItems = []
        for seconds in [15, 30, 60, 120] {
            let item = NSMenuItem(
                title: AppText.format("%d seconds", seconds),
                action: #selector(changeInterval(_:)), keyEquivalent: "")
            item.tag = seconds
            item.target = self
            intervalItems.append(item)
            menu.addItem(item)
        }
        return menu
    }

    private func buildLanguageMenu() -> NSMenu {
        let menu = NSMenu()
        for (code, title) in [("en", "English"), ("ru", "Русский"),
                              ("uk", "Українська")] {
            let item = NSMenuItem(title: title,
                                  action: #selector(selectLanguage(_:)),
                                  keyEquivalent: "")
            item.target = self
            item.representedObject = code
            item.state = code == AppText.language ? .on : .off
            menu.addItem(item)
        }
        return menu
    }

    @objc private func selectLanguage(_ sender: NSMenuItem) {
        guard let code = sender.representedObject as? String else { return }
        AppText.choose(code)
        buildStatusMenu()
        configureTimer()
        renderStatus(displayedStatus)
        historyWindow?.applyLanguage()
        bluetoothWindow?.applyLanguage()
    }

    private func configureTimer() {
        timer?.invalidate()
        let seconds = UserDefaults.standard.integer(forKey: "PollSeconds")
        let interval = [15, 30, 60, 120].contains(seconds) ? seconds : 30
        timer = Timer.scheduledTimer(timeInterval: TimeInterval(interval), target: self,
                                     selector: #selector(refresh), userInfo: nil, repeats: true)
        intervalItems.forEach { $0.state = $0.tag == interval ? .on : .off }
    }

    @objc private func changeInterval(_ sender: NSMenuItem) {
        UserDefaults.standard.set(sender.tag, forKey: "PollSeconds")
        configureTimer()
        refresh()
    }

    private var historyEnabled: Bool {
        if UserDefaults.standard.object(forKey: "RecordBatteryHistory") == nil {
            return true
        }
        return UserDefaults.standard.bool(forKey: "RecordBatteryHistory")
    }

    @objc private func showBatteryHistory() {
        if historyWindow == nil {
            historyWindow = BatteryHistoryWindowController(file: batteryHistory.file)
        }
        historyWindow?.refresh()
        historyWindow?.showWindow(nil)
        NSApp.activate(ignoringOtherApps: true)
    }

    @objc private func openHistoryFolder() {
        NSWorkspace.shared.open(batteryHistory.directory)
    }

    @objc private func toggleBatteryHistory(_ sender: NSMenuItem) {
        let enabled = !historyEnabled
        UserDefaults.standard.set(enabled, forKey: "RecordBatteryHistory")
        sender.state = enabled ? .on : .off
    }

    private var lowAlertsEnabled: Bool {
        UserDefaults.standard.bool(forKey: "NotifyLowBattery")
    }

    private var disconnectAlertsEnabled: Bool {
        UserDefaults.standard.bool(forKey: "NotifyOnDisconnect")
    }

    private func thresholdEnabled(_ threshold: Int) -> Bool {
        let key = "AlertBelow\(threshold)"
        if UserDefaults.standard.object(forKey: key) == nil { return true }
        return UserDefaults.standard.bool(forKey: key)
    }

    private var selectedBatteryThresholds: Set<Int> {
        Set([50, 25, 10].filter { thresholdEnabled($0) })
    }

    @objc private func toggleBatteryThreshold(_ sender: NSMenuItem) {
        let enabled = !thresholdEnabled(sender.tag)
        UserDefaults.standard.set(enabled, forKey: "AlertBelow\(sender.tag)")
        sender.state = enabled ? .on : .off
    }

    @objc private func toggleLowBatteryAlerts(_ sender: NSMenuItem) {
        let enabled = !lowAlertsEnabled
        UserDefaults.standard.set(enabled, forKey: "NotifyLowBattery")
        sender.state = enabled ? .on : .off
        if enabled { BatteryLocalNotifications.requestPermission() }
    }

    @objc private func toggleDisconnectAlerts(_ sender: NSMenuItem) {
        let enabled = !disconnectAlertsEnabled
        UserDefaults.standard.set(enabled, forKey: "NotifyOnDisconnect")
        sender.state = enabled ? .on : .off
        if enabled { BatteryLocalNotifications.requestPermission() }
    }

    private var autoClockEnabled: Bool {
        if UserDefaults.standard.object(forKey: "AutomaticDockClockSync") == nil {
            return true
        }
        return UserDefaults.standard.bool(forKey: "AutomaticDockClockSync")
    }

    @objc private func toggleClockSync(_ sender: NSMenuItem) {
        let enabled = !autoClockEnabled
        UserDefaults.standard.set(enabled, forKey: "AutomaticDockClockSync")
        sender.state = enabled ? .on : .off
        if enabled { syncClockNow() }
    }

    @objc private func copyDeviceReport() {
        let version = Bundle.main.infoDictionary?["CFBundleShortVersionString"]
            as? String ?? "unknown"
        let report = "AJAZZ Battery Tray diagnostic report\n" +
            "Version: \(version)\n" +
            "macOS: \(ProcessInfo.processInfo.operatingSystemVersionString)\n" +
            ApexBattery.diagnostics()
        let clipboard = NSPasteboard.general
        clipboard.clearContents()
        if !clipboard.setString(report, forType: .string) {
            let alert = NSAlert()
            alert.messageText = AppText.text("Unable to copy diagnostic report")
            alert.informativeText = AppText.text("The macOS clipboard is unavailable.")
            alert.alertStyle = .warning
            alert.runModal()
        }
    }

    @objc private func showBluetoothBattery() {
        if bluetoothWindow == nil {
            bluetoothWindow = BluetoothBatteryWindowController()
        }
        bluetoothWindow?.showWindow(nil)
        NSApp.activate(ignoringOtherApps: true)
    }

    @objc private func showDiagnostics() {
        let alert = NSAlert()
        alert.messageText = AppText.text("AJAZZ APEX — Device diagnostics")
        alert.informativeText = ApexBattery.diagnostics()
        alert.alertStyle = .informational
        alert.runModal()
    }

    @objc private func syncClockNow() {
        manualClockSync = true
        refresh()
    }

    @objc private func refresh() {
        guard !polling else { return }
        polling = true
        let manual = manualClockSync
        manualClockSync = false
        let automatic = autoClockEnabled
        let lastAttempt = lastClockAttempt
        let previouslyPresent = receiverWasPresent
        DispatchQueue.global(qos: .utility).async { [weak self] in
            let value = ApexBattery.read()
            let present: Bool
            switch value {
            case .notConnected: present = false
            default: present = true
            }
            let due = Date().timeIntervalSince(lastAttempt) >= 300
            let shouldSync = present && (manual ||
                (automatic && (due || !previouslyPresent)))
            let sent = shouldSync ? ApexBattery.syncClock() : false
            DispatchQueue.main.async {
                self?.update(value)
                if shouldSync { self?.recordClockResult(sent) }
            }
        }
    }

    private func recordClockResult(_ sent: Bool) {
        lastClockAttempt = Date()
        lastClockSent = sent
        updateClockStatus()
    }

    private func updateClockStatus() {
        guard let sent = lastClockSent else {
            clockItem.title = AppText.text("Dock clock: not yet synchronized")
            return
        }
        let stamp = DateFormatter.localizedString(
            from: lastClockAttempt, dateStyle: .none, timeStyle: .medium)
        clockItem.title = AppText.format(sent
            ? "Dock clock: command sent at %@"
            : "Dock clock: unable to send at %@", stamp)
    }

    private func update(_ status: ApexBattery.Status) {
        if historyEnabled { batteryHistory.record(status) }
        if let event = batteryAlerts.evaluate(
            status, notifyLow: lowAlertsEnabled,
            notifyDisconnect: disconnectAlertsEnabled,
            thresholds: selectedBatteryThresholds) {
            BatteryLocalNotifications.deliver(event)
        }
        switch status {
        case .notConnected: receiverWasPresent = false
        default: receiverWasPresent = true
        }
        polling = false
        displayedStatus = status
        renderStatus(status)
    }

    private func renderStatus(_ status: ApexBattery.Status) {
        switch status {
        case .battery(let level):
            statusItem.button?.title = "🔋\(level)%"
            detailItem.title = "AJAZZ APEX — \(level)% (2.4 GHz)"
        case .notConnected:
            statusItem.button?.title = "🔋—"
            detailItem.title = AppText.text("AJAZZ APEX receiver not found")
        case .unavailable:
            statusItem.button?.title = "🔋?"
            detailItem.title = AppText.text(
                "Receiver found; battery status unavailable")
        }
        statusItem.button?.toolTip = detailItem.title
    }

    private func refreshStartupMenu() {
        let service = SMAppService.mainApp
        startupMenuItem?.state = service.status == .enabled ? .on : .off
        startupMenuItem?.title = AppText.text(service.status == .requiresApproval
            ? "Start at login (approval needed)" : "Start at login")
    }

    @objc private func toggleLoginStartup(_ sender: NSMenuItem) {
        let service = SMAppService.mainApp
        do {
            if service.status == .enabled {
                try service.unregister()
            } else if service.status == .notRegistered {
                try service.register()
            }
        } catch {
            let alert = NSAlert()
            alert.messageText = AppText.text("Unable to change Start at Login")
            alert.informativeText = error.localizedDescription +
                "\n" + AppText.text("Install the app in Applications, then try again.")
            alert.alertStyle = .warning
            alert.runModal()
        }

        refreshStartupMenu()
        if service.status == .requiresApproval {
            SMAppService.openSystemSettingsLoginItems()
        }
    }

    @objc private func openLoginItemsSettings() {
        SMAppService.openSystemSettingsLoginItems()
        refreshStartupMenu()
    }

    @objc private func checkForUpdates() {
        updater.check(manual: true)
    }

    @objc private func toggleAutomaticUpdates(_ sender: NSMenuItem) {
        updater.automaticChecks.toggle()
        sender.state = updater.automaticChecks ? .on : .off
    }

        @objc private func quit() { NSApp.terminate(nil) }
}

/// Run ssh-keygen quietly for the signature self-test; true on success.
func runKeygen(_ arguments: [String]) -> Bool {
    let process = Process()
    process.executableURL = URL(fileURLWithPath: "/usr/bin/ssh-keygen")
    process.arguments = ["-q"] + arguments
    process.standardOutput = FileHandle.nullDevice
    process.standardError = FileHandle.nullDevice
    guard (try? process.run()) != nil else { return false }
    process.waitUntilExit()
    return process.terminationStatus == 0
}

/// Self-test of the release signature check with throw-away keys made in
/// a temporary folder: a signed file passes; a changed file and a file
/// signed by a key that is not listed are refused.
func signatureSelfTest() -> Bool {
    let folder = FileManager.default.temporaryDirectory
        .appendingPathComponent("ajazz-signature-test-\(UUID().uuidString)")
    defer { try? FileManager.default.removeItem(at: folder) }
    let key = folder.appendingPathComponent("key")
    let other = folder.appendingPathComponent("other")
    let file = folder.appendingPathComponent("sums")
    let signature = file.appendingPathExtension("sig")
    let signers = folder.appendingPathComponent("signers")
    func sign(with signingKey: URL) -> Bool {
        try? FileManager.default.removeItem(at: signature)
        return runKeygen(["-Y", "sign", "-f", signingKey.path, "-n", "ajazz-release", file.path])
    }
    func accepted() -> Bool {
        AppUpdater.signatureIsValid(file: file, signature: signature, signers: signers)
    }
    guard (try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)) != nil,
          (try? Data("abc  file.zip\n".utf8).write(to: file)) != nil,
          runKeygen(["-t", "ed25519", "-N", "", "-f", key.path]),
          runKeygen(["-t", "ed25519", "-N", "", "-f", other.path]),
          let publicKey = try? String(contentsOf: key.appendingPathExtension("pub"), encoding: .utf8),
          (try? Data("ajazz-release namespaces=\"ajazz-release\" \(publicKey)".utf8)
            .write(to: signers)) != nil,
          sign(with: key) else { return false }
    let signedAccepted = accepted()
    try? Data("changed  file.zip\n".utf8).write(to: file)
    let changedRefused = !accepted()
    let foreignRefused = sign(with: other) && !accepted()
    return signedAccepted && changedRefused && foreignRefused
}

/// Open a local TCP port that accepts connections but never answers, for
/// the cancellation self-test. Returns the socket and its port number.
func silentLocalServer() -> (socket: Int32, port: UInt16)? {
    let server = socket(AF_INET, SOCK_STREAM, 0)
    guard server >= 0 else { return nil }
    var address = sockaddr_in()
    address.sin_len = UInt8(MemoryLayout<sockaddr_in>.size)
    address.sin_family = sa_family_t(AF_INET)
    address.sin_addr.s_addr = inet_addr("127.0.0.1")
    address.sin_port = 0  // any free port
    var length = socklen_t(MemoryLayout<sockaddr_in>.size)
    let ready = withUnsafeMutablePointer(to: &address) { pointer in
        pointer.withMemoryRebound(to: sockaddr.self, capacity: 1) { generic in
            bind(server, generic, length) == 0 && listen(server, 4) == 0 &&
                getsockname(server, generic, &length) == 0
        }
    }
    guard ready else {
        close(server)
        return nil
    }
    return (server, UInt16(bigEndian: address.sin_port))
}

/// Carries the error of the background download in the cancellation self-test.
final class ErrorBox: @unchecked Sendable {
    var error: Error?
}

/// Self-test: turning automatic checks off must stop a download that is
/// running (the local server never answers, so only cancelling ends it),
/// and a cancelled check must not start another download.
func cancellationSelfTest() -> Bool {
    guard let server = silentLocalServer() else { return false }
    defer { close(server.socket) }
    let address = "http://127.0.0.1:\(server.port)/"
    let token = CheckToken()
    let box = ErrorBox()
    let finished = DispatchSemaphore(value: 0)
    DispatchQueue.global().async {
        do { _ = try AppUpdater.download(address, limit: 1024, token: token) } catch { box.error = error }
        finished.signal()
    }
    Thread.sleep(forTimeInterval: 0.5)
    token.cancel()
    let stopped = finished.wait(timeout: .now() + 5) == .success &&
        (box.error as? AppUpdater.UpdateError) == .cancelled
    let nothingNew = (try? AppUpdater.download(address, limit: 1024, token: token)) == nil
    return stopped && nothingNew
}

if CommandLine.arguments.contains("--help") || CommandLine.arguments.contains("-h") {
    print("AJAZZ Battery Tray for macOS (experimental 2.4 GHz/8K HID)")
    print("Usage: AJAZZBatteryTray [--help] [--diagnose] [--self-test]")
    print("Tray menu: sync dock time now or every five minutes.")
    print("Requires macOS 13+ and a compatible VID_3151:PID_5007 receiver.")
} else if CommandLine.arguments.contains("--self-test") {
    let originalLanguage = AppText.language
    AppText.choose("ru")
    let russianValid = AppText.text("Settings") == "Настройки" &&
        AppText.format("Below %d%%", 25) == "Ниже 25%"
    AppText.choose("uk")
    let ukrainianValid = AppText.text("Settings") == "Налаштування" &&
        AppText.format("%d seconds", 30) == "30 с"
    AppText.choose("en")
    let fallbackValid = AppText.text("Settings") == "Settings" &&
        AppText.normalize("other") == "en"
    AppText.choose(originalLanguage)
    let localizationValid = russianValid && ukrainianValid && fallbackValid
    let testDate = Calendar.current.date(from: DateComponents(
        year: 2026, month: 11, day: 6, hour: 9, minute: 57, second: 42))!
    let packet = ApexBattery.makeClockPayload(testDate)
    let clockValid = packet.count == 64 && packet[0] == 0x28 &&
        packet[7] == 0xD7 && packet[8] == 0x07 && packet[9] == 0xEA &&
        packet[10] == 11 && packet[11] == 6 && packet[12] == 9 &&
        packet[13] == 57 && packet[14] == 42 && packet[15] == 0
    var blocked = [UInt8](repeating: 0, count: 64)
    blocked[0] = 0x50
    let guardValid = ApexBattery.validClockFrame(packet) &&
        !ApexBattery.validClockFrame(blocked) &&
        !ApexBattery.validTelemetryFrame(blocked)
    let historyValid = !BatteryHistoryWriter.shouldRecord(
        previous: "70|online", current: "70|online", secondsSinceLast: 60) &&
        BatteryHistoryWriter.shouldRecord(
        previous: "70|online", current: "69|online", secondsSinceLast: 60) &&
        BatteryHistoryWriter.shouldRecord(
        previous: "70|online", current: "70|online", secondsSinceLast: 301) &&
        BatteryHistoryWriter.shouldRecord(
        previous: "70|online", current: "70|online", secondsSinceLast: -60)
    let chartValid = BatteryHistoryReader.parse(
        "2026-11-06T12:00:00Z,73,online")?.percent == 73 &&
        BatteryHistoryReader.parse(
            "2026-11-06T12:00:00Z,0,online")?.percent == 0 &&
        BatteryHistoryReader.parse(
            "2026-11-06T12:00:00Z,,disconnected")?.state == "disconnected" &&
        BatteryHistoryReader.parse(
            "2026-11-06T12:00:00Z,,unavailable")?.percent == nil &&
        BatteryHistoryReader.parse(
            "2026-11-06T12:00:00Z,,online") == nil &&
        BatteryHistoryReader.parse(
            "2026-11-06T12:00:00Z,1,disconnected") == nil &&
        BatteryHistoryReader.parse(
            "2026-11-06T12:00:00Z,101,online") == nil &&
        BatteryHistoryReader.parse(
            "2026-11-06T12:00:00Z,255,online") == nil &&
        BatteryHistoryReader.parse(
            "not-a-date,73,online") == nil
    let alerts = BatteryAlertPolicy()
    let alertTests = alerts.evaluate(
        .notConnected, notifyLow: true, notifyDisconnect: true) == nil &&
        alerts.evaluate(
            .battery(75), notifyLow: true, notifyDisconnect: true) == nil &&
        alerts.evaluate(
            .battery(50), notifyLow: true, notifyDisconnect: true) == nil &&
        alerts.evaluate(
            .battery(49), notifyLow: true, notifyDisconnect: true) == .lowBattery(49) &&
        alerts.evaluate(
            .battery(48), notifyLow: true, notifyDisconnect: true) == nil &&
        alerts.evaluate(
            .battery(25), notifyLow: true, notifyDisconnect: true) == nil &&
        alerts.evaluate(
            .battery(24), notifyLow: true, notifyDisconnect: true) == .lowBattery(24) &&
        alerts.evaluate(
            .battery(10), notifyLow: true, notifyDisconnect: true) == nil &&
        alerts.evaluate(
            .battery(9), notifyLow: true, notifyDisconnect: true) == .lowBattery(9) &&
        alerts.evaluate(
            .battery(8), notifyLow: true, notifyDisconnect: true) == nil &&
        alerts.evaluate(
            .unavailable, notifyLow: true, notifyDisconnect: true) == nil &&
        alerts.evaluate(
            .notConnected, notifyLow: true, notifyDisconnect: true) == nil &&
        alerts.evaluate(
            .notConnected, notifyLow: true, notifyDisconnect: true) == .receiverDisconnected
    let selectedAlerts = BatteryAlertPolicy()
    let selectedTests = selectedAlerts.evaluate(
        .battery(75), notifyLow: true, notifyDisconnect: true,
        thresholds: [25]) == nil &&
        selectedAlerts.evaluate(
            .battery(49), notifyLow: true, notifyDisconnect: true,
            thresholds: [25]) == nil &&
        selectedAlerts.evaluate(
            .battery(24), notifyLow: true, notifyDisconnect: true,
            thresholds: [25]) == .lowBattery(24) &&
        selectedAlerts.evaluate(
            .battery(9), notifyLow: true, notifyDisconnect: true,
            thresholds: [25]) == nil &&
        selectedAlerts.evaluate(
            .battery(30), notifyLow: true, notifyDisconnect: true,
            thresholds: [25]) == nil &&
        selectedAlerts.evaluate(
            .battery(24), notifyLow: true, notifyDisconnect: true,
            thresholds: [25]) == .lowBattery(24)
    let jumpAlerts = BatteryAlertPolicy()
    let jumpTests = jumpAlerts.evaluate(
        .battery(75), notifyLow: true, notifyDisconnect: true) == nil &&
        jumpAlerts.evaluate(
            .battery(9), notifyLow: true, notifyDisconnect: true) == .lowBattery(9) &&
        jumpAlerts.evaluate(
            .battery(9), notifyLow: true, notifyDisconnect: true) == nil
    let bluetoothValid = BluetoothBatteryPayload.parse(Data([0])) == 0 &&
        BluetoothBatteryPayload.parse(Data([100])) == 100 &&
        BluetoothBatteryPayload.parse(Data([101])) == nil &&
        BluetoothBatteryPayload.parse(Data([50, 0])) == nil &&
        BluetoothBatteryPayload.parse(nil) == nil &&
        BluetoothBatteryPayload.likelyAjazz("AJ179 APEX") &&
        BluetoothBatteryPayload.likelyAjazz("Ajazz mouse") &&
        !BluetoothBatteryPayload.likelyAjazz("Keyboard")
    // Update rules: version order, channel choice and checksum format.
    func entry(_ tag: String, draft: Bool = false, pre: Bool = false) -> UpdateRules.Entry {
        UpdateRules.Entry(tag_name: tag, draft: draft, prerelease: pre)
    }
    let beta60 = ReleaseTag("v0.3.0-beta.60")!
    let stable = ReleaseTag("v0.3.0")!
    let releases = [entry("v0.3.0-beta.61"), entry("v0.3.0-beta.70", draft: true),
                    entry("v0.3.0-beta.61-diag.1", pre: true), entry("v0.2.9")]
    let zipHash = UpdateRules.sha256(Data("abc".utf8))
    let updateValid = beta60 < ReleaseTag("v0.3.0-beta.61")! &&
        ReleaseTag("v0.3.0-beta.9")! < ReleaseTag("v0.3.0-beta.10")! &&
        beta60 < stable && ReleaseTag("../evil") == nil &&
        UpdateRules.newest(installed: beta60, entries: releases) == "v0.3.0-beta.61" &&
        UpdateRules.newest(installed: stable, entries: releases) == nil &&
        zipHash == "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad" &&
        UpdateRules.expectedHash(manifest: "\(zipHash)  \(UpdateRules.zipName)\n",
                                 fileName: UpdateRules.zipName) == zipHash &&
        UpdateRules.expectedHash(manifest: "\(zipHash)  other.zip",
                                 fileName: UpdateRules.zipName) == nil &&
        signatureSelfTest() && cancellationSelfTest()
    let valid = localizationValid && bluetoothValid && alertTests && updateValid &&
                selectedTests && jumpTests &&
                chartValid && historyValid &&
                clockValid && guardValid &&
                ApexBattery.parse([5, 0, 0, 73]) == 73 &&
                ApexBattery.parse([0, 0, 73]) == 73 &&
                ApexBattery.parse([5, 0, 0, 0]) == nil &&
                ApexBattery.parse([5, 0, 0, 255]) == nil &&
                ApexBattery.parse([4, 0, 0, 30]) == nil &&
                // Real AJ159 dock replies (Linux, 2026-12-13), report ID stripped.
                ApexBattery.parse([0, 0, 0x5A, 1, 0, 1, 2, 0, 0]) == 90 &&
                ApexBattery.parse([5, 0, 0, 0x64, 1, 0, 1, 2, 0, 0]) == 100 &&
                ApexBattery.parse([0, 0, 0x63, 1, 1, 1, 2, 0, 0]) == nil &&
                ApexBattery.parse([0, 0, 0x5A, 1, 0, 1, 2, 0, 1]) == nil
    print(valid ? "PASS: HID report parser" : "FAIL: HID report parser")
    if !valid { exit(1) }
} else if CommandLine.arguments.contains("--diagnose") {
    switch ApexBattery.read() {
    case .battery(let level): print("PASS: battery \(level)%")
    case .notConnected: print("UNKNOWN: compatible receiver not found")
    case .unavailable: print("UNKNOWN: receiver found, no valid battery report")
    }
} else {
    let application = NSApplication.shared
    let delegate = TrayController()
    application.delegate = delegate
    application.run()
}
