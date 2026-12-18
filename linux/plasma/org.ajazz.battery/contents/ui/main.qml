// Plasma 6 widget: shows the mouse charge written by "ajazz-linux tray"
// or "ajazz-linux daemon" to ~/.local/state/ajazz-linux/state.json.
// The widget never talks to the mouse itself; it only reads that file
// every 30 seconds, so the tray or the daemon must be running.
import QtQuick
import QtQuick.Layouts
import org.kde.plasma.plasmoid
import org.kde.plasma.components as PlasmaComponents
import org.kde.plasma.plasma5support as P5Support

PlasmoidItem {
    id: root

    // Values from state.json: [{label, percent, detail, last_known}, ...]
    property var readings: []
    property string updated: ""
    readonly property string stateCommand:
        "cat \"${XDG_STATE_HOME:-$HOME/.local/state}/ajazz-linux/state.json\""

    // First fresh value, else the first one (same rule as the tray icon).
    readonly property var main: {
        const fresh = readings.filter(item => item.percent !== null)
        return fresh.length ? fresh[0] : (readings.length ? readings[0] : null)
    }

    function shortText(item) {
        if (!item) return "?"
        if (item.percent !== null) return item.percent + "%"
        if (item.last_known !== null) return item.last_known + "%*"
        return "?"
    }

    function lineText(item) {
        if (item.percent !== null) return item.label + ": " + item.percent + "%"
        if (item.last_known !== null)
            return item.label + ": asleep, last " + item.last_known + "%"
        return item.label + ": " + item.detail
    }

    function chargeColor(item) {
        if (!item || item.percent === null) return "#808080"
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
                    const state = JSON.parse(data["stdout"])
                    root.readings = state.readings
                    root.updated = state.updated
                } catch (error) {
                    root.readings = []
                }
            }
            disconnectSource(source)
        }
    }

    Timer {
        interval: 30000
        running: true
        repeat: true
        triggeredOnStart: true
        onTriggered: runner.connectSource(root.stateCommand)
    }

    toolTipMainText: "AJAZZ"
    toolTipSubText: readings.map(lineText).join("\n")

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
