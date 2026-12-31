import UIKit

enum AppIcon {
    /// Gives the app the icon `name` of the asset catalog, or its own icon with `nil`. The system
    /// tells the player about each change, so an icon that the app has already is no change. The simulator of iOS 27.2 changes no icon:
    /// its error is "the feature is not supported".
    static func use(_ name: String?) {
        let app = UIApplication.shared
        guard app.alternateIconName != name else { return }
        app.setAlternateIconName(name) { error in
            if let error {
                NSLog("app icon %@: %@", name ?? "(own)", error.localizedDescription)
            }
        }
    }
}
