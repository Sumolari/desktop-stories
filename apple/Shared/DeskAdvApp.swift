import SwiftUI

@main
struct DeskAdvApp: App {
    @StateObject private var model = GameModel()
    @Environment(\.scenePhase) private var scenePhase

    var body: some Scene {
        WindowGroup {
            GameScreen(model: model)
        }
        .onChange(of: scenePhase) { phase in
            model.setActive(phase == .active)
            model.setMinimized(phase == .background)
            if phase == .background {
                model.exit()
            }
        }
        #if os(macOS)
        .commands {
            CommandMenu("Vista") {
                Picker("Presentación", selection: $model.presentation) {
                    ForEach(Presentation.allCases) { presentation in
                        Text(presentation.title).tag(presentation)
                    }
                }
            }
        }
        #endif
        #if os(macOS)
        Settings {
            VolumeView(model: model)
        }
        #endif
    }
}
