import SwiftUI

/// A first set of native controls for the window parts of the game: the weapon, the
/// health, the arrows and the inventory. They only show the state; the play itself is in
/// the play area. Each platform gets its own controls later.
struct NativeHud: View {
    @ObservedObject var model: GameModel

    var body: some View {
        let hud = model.hud
        VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 16) {
                itemIcon(hud?.weapon)
                    .frame(width: 48, height: 48)
                    .background(Color.white.opacity(0.1))
                health(hud)
                Spacer()
                arrows(hud?.arrows)
            }
            if let dialog = hud?.dialog {
                DialogOverlay(lines: dialog, model: model)
            }
            ScrollView {
                VStack(alignment: .leading, spacing: 4) {
                    ForEach(Array((hud?.inventory ?? []).enumerated()), id: \.offset) { _, item in
                        HStack {
                            itemIcon(item).frame(width: 32, height: 32)
                            Text(model.itemName(item))
                        }
                    }
                }
            }
        }
        .padding(12)
        .foregroundColor(.white)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }

    @ViewBuilder
    private func itemIcon(_ item: UInt16?) -> some View {
        if let item, let image = model.itemImage(item) {
            Image(decorative: image, scale: 1)
                .interpolation(.none)
                .resizable()
        } else {
            Color.clear
        }
    }

    /// Level 1 with 1 point is full health; level 3 with 100 points is the worst.
    private func health(_ hud: Hud?) -> some View {
        let level = Double(hud?.healthLevel ?? 1)
        let points = Double(hud?.healthPoints ?? 1)
        let damage = min(max(((level - 1) * 100 + points - 1) / 299, 0), 1)
        return VStack(alignment: .leading) {
            Text(Texts.text("apple-tv-health"))
                .font(.caption)
            ProgressView(value: 1 - damage)
                .frame(width: 100)
        }
    }

    private func arrows(_ arrows: Arrows?) -> some View {
        let lit = { (on: Bool?) in Color.green.opacity(on == true ? 1 : 0.2) }
        return VStack(spacing: 2) {
            Image(systemName: "arrowtriangle.up.fill").foregroundColor(lit(arrows?.up))
            HStack(spacing: 14) {
                Image(systemName: "arrowtriangle.left.fill").foregroundColor(lit(arrows?.left))
                Image(systemName: "arrowtriangle.right.fill").foregroundColor(lit(arrows?.right))
            }
            Image(systemName: "arrowtriangle.down.fill").foregroundColor(lit(arrows?.down))
        }
    }
}

/// The text of the game over the play area, with a native close button. The button acts
/// as the action button of the game (Space).
struct TextOverlay: View {
    @ObservedObject var model: GameModel

    var body: some View {
        if let text = model.hud?.text {
            VStack {
                Spacer()
                VStack(alignment: .trailing, spacing: 8) {
                    Text(text.text)
                        .frame(maxWidth: .infinity, alignment: .leading)
                    Button(Texts.text("apple-tv-close")) {
                        model.tap(code: "Space", key: " ")
                    }
                }
                .padding(12)
                .foregroundColor(.black)
                .background(Color.white.opacity(0.92))
                .cornerRadius(10)
                .padding(12)
            }
        }
    }
}

/// A dialog of the front end (menu questions, options, help), with native buttons for
/// its keys.
struct DialogOverlay: View {
    let lines: [String]
    @ObservedObject var model: GameModel

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            ForEach(Array(lines.enumerated()), id: \.offset) { _, line in
                Text(line).font(.system(.body, design: .monospaced))
            }
            HStack {
                Button(Texts.text("apple-tv-ok")) { model.tap(code: "Enter", key: "") }
                Button(Texts.text("apple-tv-cancel")) { model.tap(code: "Escape", key: "") }
            }
        }
        .padding(8)
        .background(Color.white.opacity(0.1))
    }
}
