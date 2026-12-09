import GameController

/// Reads the connected gamepads at each frame and gives them to the game in the W3C
/// standard mapping, as the web page does.
final class Gamepads {
    private var numbers: [ObjectIdentifier: UInt32] = [:]
    private var nextNumber: UInt32 = 0

    func poll(game: Game, timeMs: Double) {
        var seen = Set<ObjectIdentifier>()
        for controller in GCController.controllers() {
            guard let pad = controller.extendedGamepad else {
                continue
            }
            let id = ObjectIdentifier(controller)
            seen.insert(id)
            let number = numbers[id] ?? {
                let number = nextNumber
                nextNumber += 1
                numbers[id] = number
                return number
            }()
            game.gamepad(
                index: number, buttons: Self.buttons(pad), axes: Self.axes(pad), timeMs: timeMs)
        }
        for (id, number) in numbers where !seen.contains(id) {
            numbers[id] = nil
            game.gamepadRemoved(index: number, timeMs: timeMs)
        }
    }

    /// The buttons in the order of the W3C standard mapping: the four face buttons by
    /// place (south, east, west, north), the shoulders, the triggers, back, start, the
    /// stick presses, the four pad directions, and the home button.
    private static func buttons(_ pad: GCExtendedGamepad) -> [Bool] {
        [
            pad.buttonA.isPressed, pad.buttonB.isPressed, pad.buttonX.isPressed,
            pad.buttonY.isPressed, pad.leftShoulder.isPressed, pad.rightShoulder.isPressed,
            pad.leftTrigger.isPressed, pad.rightTrigger.isPressed,
            pad.buttonOptions?.isPressed ?? false, pad.buttonMenu.isPressed,
            pad.leftThumbstickButton?.isPressed ?? false,
            pad.rightThumbstickButton?.isPressed ?? false,
            pad.dpad.up.isPressed, pad.dpad.down.isPressed, pad.dpad.left.isPressed,
            pad.dpad.right.isPressed, pad.buttonHome?.isPressed ?? false,
        ]
    }

    /// The stick axes in the W3C order and directions: up and left are -1.
    private static func axes(_ pad: GCExtendedGamepad) -> [Float] {
        [
            pad.leftThumbstick.xAxis.value, -pad.leftThumbstick.yAxis.value,
            pad.rightThumbstick.xAxis.value, -pad.rightThumbstick.yAxis.value,
        ]
    }
}
