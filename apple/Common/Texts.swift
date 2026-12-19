import Foundation

/// The texts of the native menus and screens. They are the `apple-` messages of
/// crates/da-i18n/locales/*.ftl: `da-apple core` writes them to
/// Generated/Localizable.xcstrings, with the ids as keys and `%1$@`, `%2$@`… for the
/// variables, in their order in the English text.
enum Texts {
    /// The text `id` in the language of the app, with `values` in place of its variables.
    static func text(_ id: String, _ values: String...) -> String {
        let format = Bundle.main.localizedString(forKey: id, value: nil, table: nil)
        if values.isEmpty {
            return format
        }
        return String(format: format, arguments: values.map { NSString(string: $0) as CVarArg })
    }
}
