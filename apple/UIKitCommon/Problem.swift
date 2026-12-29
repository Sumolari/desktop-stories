import UIKit

extension UIViewController {
    /// Tells the player about a problem while the game goes on.
    func showProblem(_ text: String) {
        let alert = UIAlertController(title: nil, message: text, preferredStyle: .alert)
        alert.addAction(UIAlertAction(title: Texts.text("apple-ok"), style: .default))
        present(alert, animated: true)
    }
}
