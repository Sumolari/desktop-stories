import SwiftUI
import UniformTypeIdentifiers

/// The window of the app: the game, or the request for the game files.
struct GameScreen: View {
    @ObservedObject var model: GameModel
    @State private var choosingFiles = false
    @State private var showingVolume = false

    var body: some View {
        Group {
            switch model.phase {
            case .missingFiles(let text):
                missingFiles(text)
            case .running:
                running
            }
        }
        .background(Color.black)
        #if !os(macOS)
        .sheet(isPresented: $showingVolume) {
            VStack {
                VolumeView(model: model)
                Button("Cerrar") { showingVolume = false }
            }
        }
        #endif
        #if os(macOS)
        .frame(minWidth: 509, minHeight: 314)
        .navigationTitle(model.status.isEmpty ? "Aventuras de Despacho" : model.status)
        #endif
        #if !os(tvOS)
        .fileImporter(
            isPresented: $choosingFiles, allowedContentTypes: [.data],
            allowsMultipleSelection: true
        ) { result in
            if case .success(let urls) = result {
                model.use(files: urls)
            }
        }
        .fileExporter(
            isPresented: Binding(
                get: { model.worldToSave != nil },
                set: { if !$0 { model.worldToSave = nil } }),
            document: model.worldToSave, contentType: .data,
            defaultFilename: model.worldFileName
        ) { _ in
            model.worldToSave = nil
        }
        .fileImporter(isPresented: $model.openingWorld, allowedContentTypes: [.data]) { result in
            if case .success(let url) = result {
                model.openWorld(url)
            }
        }
        #endif
    }

    @ViewBuilder
    private var running: some View {
        switch model.presentation {
        case .classic:
            SurfaceRepresentable(surface: model.surface)
                .ignoresSafeArea()
                .overlay(alignment: .topTrailing) { presentationMenu }
        case .native:
            NativeLayout(model: model)
                .overlay(alignment: .topTrailing) { presentationMenu }
        }
    }

    /// The choice of presentation and the volume; macOS has them in the menu "Vista" and in
    /// the settings window.
    @ViewBuilder
    private var presentationMenu: some View {
        #if os(iOS)
        Menu {
            Picker("Presentación", selection: $model.presentation) {
                ForEach(Presentation.allCases) { presentation in
                    Text(presentation.title).tag(presentation)
                }
            }
            Button("Volumen…") { showingVolume = true }
        } label: {
            Image(systemName: "rectangle.3.group")
                .padding(8)
                .foregroundColor(.white.opacity(0.6))
        }
        #elseif os(tvOS)
        HStack {
            Button {
                model.presentation = model.presentation == .classic ? .native : .classic
            } label: {
                Image(systemName: "rectangle.3.group")
            }
            Button {
                showingVolume = true
            } label: {
                Image(systemName: "speaker.wave.2")
            }
        }
        #endif
    }

    private func missingFiles(_ text: String) -> some View {
        VStack(spacing: 16) {
            Text("Aventuras de Despacho")
                .font(.title)
            Text(text)
                .multilineTextAlignment(.center)
            #if os(tvOS)
            Text("El Apple TV no tiene selector de archivos. Instala una versión de desarrollo, que lleva los archivos de binary/.")
                .multilineTextAlignment(.center)
            #else
            Button("Elegir los archivos del juego…") {
                choosingFiles = true
            }
            #endif
        }
        .foregroundColor(.white)
        .padding(32)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

/// The play area with native controls: side by side in a wide window, one above the
/// other in a tall window.
struct NativeLayout: View {
    @ObservedObject var model: GameModel

    var body: some View {
        GeometryReader { geometry in
            let wide = geometry.size.width >= geometry.size.height
            let layout = wide
                ? AnyLayoutBox.horizontal : AnyLayoutBox.vertical
            layout.stack {
                SurfaceRepresentable(surface: model.surface)
                    .aspectRatio(1, contentMode: .fit)
                    .overlay { TextOverlay(model: model) }
                NativeHud(model: model)
                    .frame(
                        maxWidth: wide ? 320 : .infinity, maxHeight: wide ? .infinity : 280)
            }
            .frame(width: geometry.size.width, height: geometry.size.height)
        }
    }
}

/// A stack in one of two directions (`AnyLayout` needs iOS 16).
enum AnyLayoutBox {
    case horizontal, vertical

    @ViewBuilder
    func stack<Content: View>(@ViewBuilder content: () -> Content) -> some View {
        switch self {
        case .horizontal: HStack(spacing: 0, content: content)
        case .vertical: VStack(spacing: 0, content: content)
        }
    }
}
