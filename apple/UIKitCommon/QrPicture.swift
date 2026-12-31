import UIKit

/// The QR code of `text` with a white border of 4 modules, one pixel for each module.
func qrPicture(of text: String) -> UIImage? {
    guard let code = qrCode(text: text) else { return nil }
    let quiet = 4
    let size = Int(code.size)
    let side = size + 2 * quiet
    var pixels = [UInt8](repeating: 255, count: side * side)
    for (index, dark) in code.dark.enumerated() where dark {
        pixels[(index / size + quiet) * side + index % size + quiet] = 0
    }
    guard let provider = CGDataProvider(data: Data(pixels) as CFData),
          let image = CGImage(
            width: side, height: side, bitsPerComponent: 8, bitsPerPixel: 8,
            bytesPerRow: side, space: CGColorSpaceCreateDeviceGray(),
            bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.none.rawValue),
            provider: provider, decode: nil, shouldInterpolate: false,
            intent: .defaultIntent)
    else { return nil }
    return UIImage(cgImage: image)
}
