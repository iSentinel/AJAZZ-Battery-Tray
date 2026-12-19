// Plasma 6 widget: shows the mouse charge written by "ajazz-linux tray"
// or "ajazz-linux daemon" to ~/.local/state/ajazz-linux/state.json.
// The widget never talks to the mouse itself; it only reads that file
// every 30 seconds, so the tray or the daemon must be running.
// When the file is not renewed in time (see freshness.mjs), the values
// are shown gray as "out of date" instead of as the current charge.
import QtQuick
import QtQuick.Layouts
import org.kde.plasma.plasmoid
import org.kde.plasma.components as PlasmaComponents
import org.kde.plasma.plasma5support as P5Support
import "freshness.mjs" as Freshness

PlasmoidItem {
    id: root

    // Values from state.json: [{label, percent, detail, last_known}, ...]
    property var readings: []
    property string updated: ""
    // Parsed state.json, kept to check its age on every refresh.
    property var stateFile: null
    // False when the tray or daemon stopped renewing the file.
    property bool fresh: false
    readonly property string stateCommand:
        "cat \"${XDG_STATE_HOME:-$HOME/.local/state}/ajazz-linux/state.json\""

    // First fresh value, else the first one (same rule as the tray icon).
    readonly property var main: {
        const fresh = readings.filter(item => item.percent !== null)
        return fresh.length ? fresh[0] : (readings.length ? readings[0] : null)
    }

    function shortText(item) {
        if (!item || !root.fresh) return "?"
        if (item.percent !== null) return item.percent + "%"
        if (item.last_known !== null) return item.last_known + "%*"
        return "?"
    }

    function lineText(item) {
        if (!root.fresh) {
            const value = item.percent !== null ? item.percent : item.last_known
            return item.label + ": out of date"
                + (value != null ? " (was " + value + "%)" : "")
        }
        if (item.percent !== null) return item.label + ": " + item.percent + "%"
        if (item.last_known !== null)
            return item.label + ": asleep, last " + item.last_known + "%"
        return item.label + ": " + item.detail
    }

    function chargeColor(item) {
        if (!item || !root.fresh || item.percent === null) return "#808080"
        if (item.percent <= 10) return "#d03030"
        if (item.percent <= 20) return "#e0a000"
        return "#2e9e44"
    }

    // Runs shell commands; used to read the file and to open the app.
    P5Support.DataSource {
        id: runner
        engine: "executable"
        connectedSources: []
        onNewData: (source, data) => {
            if (source === root.stateCommand) {
                try {
                    root.stateFile = JSON.parse(data["stdout"])
                    root.readings = root.stateFile.readings
                    root.updated = root.stateFile.updated
                } catch (error) {
                    // No file yet, or it could not be read.
                    root.stateFile = null
                    root.readings = []
                }
                root.checkFresh()
            }
            disconnectSource(source)
        }
    }

    // Checked after every read of the file, so a stopped tray or daemon
    // is noticed even when the file itself stays on disk.
    function checkFresh() {
        root.fresh = Freshness.isFresh(root.stateFile, Date.now() / 1000)
    }

    Timer {
        interval: 30000
        running: true
        repeat: true
        triggeredOnStart: true
        onTriggered: runner.connectSource(root.stateCommand)
    }

    toolTipMainText: "AJAZZ"
    toolTipSubText: {
        const lines = readings.map(lineText)
        if (!fresh && readings.length)
            lines.push("No fresh data since " + updated
                       + ": is the tray or daemon running?")
        return lines.join("\n")
    }

    compactRepresentation: PlasmaComponents.Label {
        text: root.shortText(root.main)
        color: root.chargeColor(root.main)
        font.bold: true
        horizontalAlignment: Text.AlignHCenter
        verticalAlignment: Text.AlignVCenter
        MouseArea {
            anchors.fill: parent
            onClicked: root.expanded = !root.expanded
        }
    }

    fullRepresentation: ColumnLayout {
        Layout.minimumWidth: 260
        Repeater {
            model: root.readings
            PlasmaComponents.Label { text: root.lineText(modelData) }
        }
        PlasmaComponents.Label {
            visible: root.readings.length === 0
            text: "No data: start \"ajazz-linux tray\" or the daemon"
        }
        PlasmaComponents.Label {
            visible: !root.fresh && root.readings.length > 0
            text: "Out of date: start \"ajazz-linux tray\" or the daemon"
        }
        PlasmaComponents.Label {
            text: "Updated " + root.updated
            opacity: 0.7
        }
        PlasmaComponents.Button {
            text: "Open application"
            onClicked: runner.connectSource(
                "sh -c 'ajazz-linux app >/dev/null 2>&1 &'")
        }
    }
}
