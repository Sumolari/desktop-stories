import GameController

/// Reads the connected gamepads at each frame and gives them to the Rust UI in the W3C
/// standard mapping, as the web page does, with a name that tells the maker of the pad
/// (`da_ui_model::input::gamepad_ids::gamepad_family` reads the button symbols from it).
final class PadPoller {
    private var numbers: [ObjectIdentifier: UInt32] = [:]
    private var nextNumber: UInt32 = 0
    /// MENU of a Siri Remote is down. tvOS gives MENU of a coalesced remote to UIKit as a
    /// press, not to the remote of the Game Controller framework; the view gives it here.
    /// A press that ends before the next poll still shows down in that poll.
    var remoteMenu = false {
        didSet {
            if remoteMenu {
                menuSeen = false
            }
        }
    }
    private var menuSeen = true

    func poll(game: Game, timeMs: Double) {
        var seen = Set<ObjectIdentifier>()
        for controller in GCController.controllers() {
            let state: (id: String, buttons: [Float], axes: [Float])
            if let remote = Self.remote(controller, menu: remoteMenu || !menuSeen) {
                menuSeen = true
                state = remote
            } else if let pad = controller.extendedGamepad {
                state = (Self.name(controller), Self.buttons(pad), Self.axes(pad))
            } else {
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
            game.uiGamepad(
                index: number, id: state.id, buttons: state.buttons, axes: state.axes,
                timeMs: timeMs)
        }
        for (id, number) in numbers where !seen.contains(id) {
            numbers[id] = nil
            game.uiGamepadRemoved(index: number, timeMs: timeMs)
        }
    }

    /// A Siri Remote, in the slots of decisions/input-siri-remote.md: the press is South,
    /// Play/Pause is West, Back or MENU is Start, and the place of the thumb on the touch
    /// surface is the left stick (the UI walks when it is out of the dead zone of the
    /// stick). The ids are the convention of `da_ui_model::input::gamepad_ids`. By default
    /// tvOS joins the Siri Remote and the Control Center remote of a phone into one
    /// "coalesced" remote, but a remote can also come alone, with a gamepad profile too; the
    /// kind of a coalesced or other remote comes from its inputs: only the clickpad of the
    /// 2nd generation has a cardinal pad.
    private static func remote(_ controller: GCController, menu: Bool)
        -> (id: String, buttons: [Float], axes: [Float])? {
        #if os(tvOS)
        let id: String
        switch controller.productCategory {
        case GCProductCategorySiriRemote1stGen: id = "Siri Remote (1st generation)"
        case GCProductCategorySiriRemote2ndGen: id = "Siri Remote (2nd generation)"
        case GCProductCategoryCoalescedRemote, GCProductCategoryControlCenterRemote,
             GCProductCategoryUniversalElectronicsRemote:
            id = controller.physicalInputProfile.dpads[GCInputDirectionalCardinalDpad] == nil
                ? "Siri Remote (1st generation)" : "Siri Remote (2nd generation)"
        default: return nil
        }
        guard let pad = controller.microGamepad else { return nil }
        pad.reportsAbsoluteDpadValues = true
        pad.allowsRotation = false
        var buttons = [Float](repeating: 0, count: 17)
        buttons[0] = pad.buttonA.value
        buttons[2] = pad.buttonX.value
        buttons[9] = max(pad.buttonMenu.value, menu ? 1 : 0)
        return (id, buttons, [pad.dpad.xAxis.value, -pad.dpad.yAxis.value, 0, 0])
        #else
        return nil
        #endif
    }

    /// The kind of the pad (for example "DualSense" or "Xbox One") and the name of the maker.
    private static func name(_ controller: GCController) -> String {
        [controller.productCategory, controller.vendorName ?? ""]
            .filter { !$0.isEmpty }
            .joined(separator: " ")
    }

    /// The button values in the order of the W3C standard mapping: the four face buttons
    /// by place (south, east, west, north), the shoulders, the triggers, back, start, the
    /// stick presses, the four pad directions, and the home button.
    private static func buttons(_ pad: GCExtendedGamepad) -> [Float] {
        [
            pad.buttonA.value, pad.buttonB.value, pad.buttonX.value, pad.buttonY.value,
            pad.leftShoulder.value, pad.rightShoulder.value,
            pad.leftTrigger.value, pad.rightTrigger.value,
            pad.buttonOptions?.value ?? 0, pad.buttonMenu.value,
            pad.leftThumbstickButton?.value ?? 0, pad.rightThumbstickButton?.value ?? 0,
            pad.dpad.up.value, pad.dpad.down.value, pad.dpad.left.value, pad.dpad.right.value,
            pad.buttonHome?.value ?? 0,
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
