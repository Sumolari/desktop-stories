import CoreText
import Foundation

/// The fonts of the Rust UI (`crates/da-ui-rendering/fonts`, app resources from
/// `project.yml`), for the few native screens: Josefin Sans for the interface text, as in
/// the dialogs of the Rust UI, and JetBrains Mono for file names. They are variable fonts: the weight
/// is the value of their `wght` axis.
enum GameFonts {
    enum Family: String {
        case josefinSans = "Josefin Sans"
        case jetBrainsMono = "JetBrains Mono"

        fileprivate var file: String {
            switch self {
            case .josefinSans: "JosefinSans-wght"
            case .jetBrainsMono: "JetBrainsMono-wght"
            }
        }
    }

    /// The font of `family` at `size` points and the CSS `weight` (400 regular, 700 bold).
    /// The system font stands in when the font file is not in the app.
    static func font(_ family: Family, size: CGFloat, weight: CGFloat = 400) -> CTFont {
        _ = registered
        let weightAxis = 0x7767_6874  // "wght"
        let descriptor = CTFontDescriptorCreateWithAttributes([
            kCTFontFamilyNameAttribute: family.rawValue,
            kCTFontVariationAttribute: [weightAxis: weight],
        ] as CFDictionary)
        return CTFontCreateWithFontDescriptor(descriptor, size, nil)
    }

    /// How far a line of `font` must move down so that its capitals, and not the whole
    /// line (ascender and descender), are in the middle of a box. AppKit and UIKit centre
    /// the whole line; in Josefin Sans the capitals then sit too high (1.6 points at 16
    /// points), because the capitals are almost as high as the ascender.
    static func capitalsShift(_ font: CTFont) -> CGFloat {
        (CTFontGetDescent(font) - CTFontGetAscent(font) + CTFontGetCapHeight(font)) / 2
    }

    private static let registered: Void = {
        for family in [Family.josefinSans, .jetBrainsMono] {
            guard let url = Bundle.main.url(forResource: family.file, withExtension: "ttf") else {
                print("fonts: \(family.file).ttf is not in the app")
                continue
            }
            var error: Unmanaged<CFError>?
            if !CTFontManagerRegisterFontsForURL(url as CFURL, .process, &error) {
                print("fonts: \(family.file) not registered (\(String(describing: error)))")
            }
        }
    }()
}
