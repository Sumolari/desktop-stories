import SwiftUI

extension VolumeControl: CaseIterable, Identifiable {
    public static var allCases: [VolumeControl] { [.overall, .music, .effects] }
    public var id: Self { self }

    var title: String {
        switch self {
        case .overall: return Texts.text("apple-tv-volume-overall")
        case .music: return Texts.text("apple-tv-volume-music")
        case .effects: return Texts.text("apple-tv-volume-effects")
        }
    }
}

/// The volume controls of the game (overall, music and effects), and in debug builds the
/// music synthesizer.
struct VolumeView: View {
    @ObservedObject var model: GameModel
    @State private var showingNotices = false

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            ForEach(VolumeControl.allCases) { control in
                VStack(alignment: .leading, spacing: 4) {
                    Text("\(control.title): \(model.volume(control)) %")
                    adjuster(control)
                }
            }
            #if DEBUG
            Picker(
                "Synthesizer",
                selection: Binding(get: { model.synthesizer }, set: { model.setSynthesizer($0) })
            ) {
                ForEach(model.synthesizerNames, id: \.self) { name in
                    Text(name).tag(name)
                }
            }
            #endif
            Button(showingNotices ? Texts.text("apple-tv-hide-licenses") : Texts.text("apple-tv-show-licenses")) {
                showingNotices.toggle()
            }
            if showingNotices {
                ScrollView {
                    Text(model.notices).font(.footnote)
                }
                .frame(maxHeight: 240)
            }
        }
        .padding(24)
        .frame(minWidth: 280)
    }

    @ViewBuilder
    private func adjuster(_ control: VolumeControl) -> some View {
        #if os(tvOS)
        // tvOS has no slider.
        HStack {
            Button("−") { model.setVolume(control, Int(model.volume(control)) - 10) }
            Button("+") { model.setVolume(control, Int(model.volume(control)) + 10) }
        }
        #else
        Slider(
            value: Binding(
                get: { Double(model.volume(control)) },
                set: { model.setVolume(control, Int($0.rounded())) }),
            in: 0...Double(model.maxVolume), step: 5)
        #endif
    }
}
