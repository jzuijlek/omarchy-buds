import QtQuick
import qs.Commons

// Drawn rather than shipped as an SVG, same call omapods made for AirPods: a
// two-part silhouette loses its detail to rasterisation at bar size. Galaxy
// Buds 3 Pro are stemmed, so this is a rounded body plus a thin blade per bud.
Item {
  id: root

  property real iconSize: 16
  property color color: Color.foreground

  implicitWidth: iconSize
  implicitHeight: iconSize

  readonly property real budWidth: iconSize * 0.28
  readonly property real bodyHeight: iconSize * 0.42
  readonly property real stemHeight: iconSize * 0.38

  Row {
    anchors.centerIn: parent
    spacing: root.iconSize * 0.22

    Bud { w: root.budWidth; bodyH: root.bodyHeight; stemH: root.stemHeight; ink: root.color }
    Bud { w: root.budWidth; bodyH: root.bodyHeight; stemH: root.stemHeight; ink: root.color }
  }

  component Bud: Item {
    id: bud
    property real w: 0
    property real bodyH: 0
    property real stemH: 0
    property color ink: Color.foreground

    width: w
    height: bodyH + stemH * 0.72

    // The in-ear body.
    Rectangle {
      width: bud.w
      height: bud.bodyH
      radius: width / 2.2
      color: bud.ink
    }

    // The angular stem, a shade darker so the blade still reads at bar size.
    Rectangle {
      anchors.horizontalCenter: parent.horizontalCenter
      y: bud.bodyH * 0.78
      width: bud.w * 0.38
      height: bud.stemH
      radius: width / 3
      color: Qt.darker(bud.ink, 1.35)
    }
  }
}
