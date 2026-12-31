# The English texts of the UI. Each message here must also be in es.ftl (a test checks it).
# The texts of the original game (dialogues, items, help) are not here: they come from the
# game files.

language-automatic = Automatic ({ $language })
language-name-en = English
language-name-es = Español

## Dialogs

dialog-new-game-title = Start a new game?
dialog-new-game-body = Your game is saved automatically. To go on with it later, use Load game.
dialog-new-game-change = The game changes to { $new }. Your { $old } game is saved automatically. To go on with it later, use Load game.
dialog-game = Game
dialog-game-in-play = You play it now
dialog-game-last-played = Last played { $month ->
    [1] Jan
    [2] Feb
    [3] Mar
    [4] Apr
    [5] May
    [6] Jun
    [7] Jul
    [8] Aug
    [9] Sep
    [10] Oct
    [11] Nov
   *[12] Dec
} { $day }
dialog-world-size = World size
dialog-seed = World seed
dialog-seed-note = The same seed and size make the same world. Clear it for a world as the original game makes it.
dialog-seed-empty = None
dialog-start-new-game = Start new game
dialog-start-game = Start { $game }
dialog-cancel = Cancel
dialog-close = Close
dialog-save-link = Save game…
dialog-open-link = Load game…
dialog-save-title = Save this game
dialog-save = Save
dialog-cannot-save = You cannot save now. The game saves only while the hero is alive and plays: not during a text, a zone change or the end of the game. Close this dialog and try again later.
dialog-open-title = Open a game file
dialog-no-journal-title = No journal available
    .yoda = No data holocron available
dialog-no-journal-body = The game opened. The file has no journal because the original game saved it. The journal starts empty now.
    .yoda = The game opened. The file has no data holocron because the original game saved it. The data holocron starts empty now.
dialog-continue = Continue
dialog-story-complete-kicker = Story complete
dialog-story-complete-title = You did it!
dialog-score-note = Score of this game
dialog-your-games = Your games
dialog-games-won = Won
dialog-games-lost = Lost
dialog-score = Score
dialog-high-score = High
dialog-last-score = Last
dialog-new-game = New game
dialog-replay-story = Replay story
dialog-game-over = Game over
dialog-game-over-title = The hero is dead
dialog-game-over-body = Start a new game, or replay this story: a new world with the same goal.
dialog-help = Help
dialog-about = About
dialog-game-message = Message of the game
dialog-paused = Paused
dialog-resume = Resume
dialog-items = Items
dialog-map = Map
    .yoda = Locator
dialog-journal = Journal
    .yoda = Data holocron
dialog-options = Options
dialog-no-items = The hero carries no items yet.
dialog-back-to-menu = Back to the menu
dialog-quit-title = Quit the game?
dialog-quit-body = Your game is saved automatically. It goes on when you start the app again.
dialog-quit = Quit
dialog-game-files = Game files
dialog-change-files = Change files…
dialog-replay-title = Replay this story?
dialog-replay-body = A new world with the same goal starts. Your game is saved automatically. To go on with it later, use Load game.
world-size-small = Small
world-size-small-note = Smallest world
world-size-middle = Middle
world-size-middle-note = The default
world-size-large = Large
world-size-large-note = Largest world

## Options

options-title = Settings
options-language = Language
options-close = Close settings
options-tab-sound = Sound
options-tab-game = Game
options-tab-controls = Controls
options-volume-overall = Overall volume
options-volume-music = Music
options-volume-effects = Effects
options-difficulty = Combat difficulty
options-difficulty-easy = Easy
options-difficulty-hard = Hard
options-speed = Game speed
options-speed-slow = Slow
options-speed-fast = Fast
options-world = World
options-copy-seed = Copy seed
options-seed-copied = Seed copied
options-seed-of-world = Seed of this world: { $seed }
options-no-seed = This game has no world seed: it did not start in a new world.
options-changes = Enhancements
options-smooth-movement = Smooth movement
options-smooth-movement-note = Move the hero smoothly from cell to cell, between two ticks, with an ease-in-out curve. The original moves the hero by whole cells, so the hero shows up to one tick later than the game state.
options-complete-animations = Complete animations
options-complete-animations-note = Show a walking frame in each tick in which the hero moves one cell: the two walking frames take turns. The original shows the standing frame in every second step of a walk.
options-cheats = Cheats
options-cheats-note = Use them here, or open the locator and type the word on a keyboard.
options-cheat-goyoda-note = The hero cannot be hurt, but he also cannot be healed. It stays on until you turn it off or quit.
options-cheat-gojedi-note = Adds these items to the inventory: { $items }.
options-cheat-gojedi-use = Add items
options-link-save = Save…
options-link-open = Open…
options-link-quit = Quit
options-no-gamepad = No gamepad found
options-unknown-gamepad = unknown gamepad
options-connected = Connected: { $name }
options-button-symbols = Button symbols
options-generic-gamepad = Generic
options-same-control = Same control as: { $actions }
options-reset-all = Reset all
options-soundfont-loading = Loading the SoundFont…
options-soundfont-failed = Cannot load the SoundFont: { $error }
options-unknown-key = The game cannot use this key. Press another key.
options-press-key = Press a key…
options-press-button = Press a button…
options-wait-stop = Press { $key } to stop.
options-wait-time = { $seconds ->
    [one] It also stops in 1 second.
   *[other] It also stops in { $seconds } seconds.
}
options-wait-keyboard = Use a keyboard connected to this device.
options-wait-gamepad = Use a gamepad connected to this device.
options-add-key = Add a key
options-add-button = Add a button
options-no-key = No key
options-no-button = No button
options-lost-key = No key. Choose one here.
options-lost-button = No button. Choose one here.
options-lost-both = No key and no button. Choose them here.
options-still-gamepad = You can still { $purpose } with the gamepad.
options-still-keyboard = You can still { $purpose } with the keyboard.
options-always = always
options-always-note = In Settings and in all menus, the arrows, { $enter }, { $escape }, the D-pad, { $ok } and { $back } always work, also when you changed them for the game.
options-remove-control = Remove { $control }
options-reset = Reset
options-done = Done
options-undo = Undo
options-other-use = { $control } has another use
options-other-use-key = It is also the key to { $purpose }.
options-other-use-button = It is also the button to { $purpose }.
options-move-here = Move it here
options-another-key = Use another key
options-another-button = Use another button
options-moved-key = { $control } is now the key to { $purpose }.
options-moved-button = { $control } is now the button to { $purpose }.
options-reset-question = Reset this action?
options-reset-controls = { $count ->
    [one] Its original control is { $controls }.
   *[other] Its original controls are { $controls }.
}
options-controls-and = { $first } and { $second }
options-reset-all-question = Reset all controls?
options-reset-all-note = { $count ->
    [one] 1 action gets its original keys and buttons again.
   *[other] { $count } actions get their original keys and buttons again.
}
options-no-controls = { $count ->
    [one] 1 action has no controls
   *[other] { $count } actions have no controls
}
options-no-controls-note = { $count ->
    [one] It has no key and no button, so you cannot do it in the game.
   *[other] They have no key and no button, so you cannot do them in the game.
}
options-keep-controls = { $count ->
    [one] Keep it
   *[other] Keep them
}
options-remote-note = The buttons of the Siri Remote cannot change. Connect a gamepad to choose its buttons.
options-column-action = Action
options-column-keyboard = Keyboard
options-column-gamepad = Gamepad
options-binding-none = none
common-back = Back

## The actions of the controls

action-walk = { $direction ->
    [up-right] walk up and right
    [right] walk right
    [down-right] walk down and right
    [down] walk down
    [down-left] walk down and left
    [left] walk left
    [up-left] walk up and left
   *[up] walk up
}
action-select-item = select inventory item { $number }
action-interact = talk, use, next text
action-attack = attack, take a found item
action-push = hold to push and pull
action-close-dialog = close a text or the journal
    .yoda = close a text or the data holocron
action-journal = open the journal
    .yoda = open the data holocron
action-map = open the map of the journal
    .yoda = open the locator of the data holocron
action-options = open the settings
action-help = open the help
action-pause = pause, or go on
action-previous-item = select the previous item
action-next-item = select the next item
action-use-item = use the selected item on the hero
action-scroll-up = scroll up
action-scroll-down = scroll down
action-journal-previous-section = previous journal section
    .yoda = previous data holocron section
action-journal-next-section = next journal section
    .yoda = next data holocron section
action-journal-previous-page = previous journal page
    .yoda = previous data holocron page
action-journal-next-page = next journal page
    .yoda = next data holocron page
action-new-game = start a new game
action-replay-story = replay the story
action-save-game = save the game
action-open-game = load a saved game
action-sound = turn the sound off or on
action-music = turn the music off or on
action-difficulty = change the combat difficulty
action-speed = change the game speed
action-world-size = choose the world size of a new game
action-about = show About
action-minimize = minimize the window
action-quit = quit the game

## What a control does, in the middle of a sentence: "It is also the key to attack."

purpose-interact = talk or use something
purpose-attack = attack
purpose-push = push and pull
purpose-pause = pause
purpose-previous-section = go to the previous section of the journal
    .yoda = go to the previous section of the data holocron
purpose-next-section = go to the next section of the journal
    .yoda = go to the next section of the data holocron
purpose-previous-page = go to the previous page of the journal
    .yoda = go to the previous page of the data holocron
purpose-next-page = go to the next page of the journal
    .yoda = go to the next page of the data holocron

## HUD

hud-continue = Continue
hud-game-text = Game text
hud-map = Map
    .yoda = Locator
hud-world-map = World map
    .yoda = Locator
hud-journal = Journal
    .yoda = Holocron
hud-health = Health
hud-health-percent = Health { $percent } percent, { $state }
hud-healthy = Healthy
hud-hurt = Hurt
hud-badly-hurt = Badly hurt
hud-health-and-weapon = Health and weapon
hud-weapon = Weapon
hud-weapon-named = Weapon: { $name }
hud-weapon-none = None
hud-weapon-none-lower = none
hud-weapon-drop = Weapon · drop to equip
hud-weapon-dot = Weapon ·
hud-weapon-use = Weapon · use to equip
hud-weapon-drag = Weapon · drag here to equip
hud-to-equip = to equip
hud-item = Item
hud-item-none = None
hud-item-number = Item { $number }
hud-items = Items
hud-inventory = Inventory
hud-select = Select
hud-pushing = Pushing · stop to end
hud-use-item = Use item
hud-equip = Equip
hud-take-it = Take it
hud-use-it = Use it
hud-take = Take
hud-use = Use
hud-paused = Paused
hud-paused-resume = Paused: resume
hud-saved = Game saved
hud-cheat-invincible = The hero cannot be hurt
hud-cheat-items = Items added
hud-play-area = Play area
hud-play-area-note = Click or tap a place to walk there or to use the selected item
hud-options = Options
hud-title = Title
hud-mute = Mute the sound
hud-unmute = Unmute the sound
hud-walk-pad = Walk pad
hud-make-larger = Make the window larger
hud-smaller-tiles = Continue with smaller tiles
hud-window-size = This window is { $width } × { $height } pixels.
hud-window-needs = The game needs a window of at least { $width } × { $height } pixels at 100 % zoom. On a phone or a tablet, turn the device.

## Prompts and controls

prompt-walk = Walk
prompt-talk-use = Talk, use
prompt-attack = Attack
prompt-push = Push
prompt-take = Take
prompt-menu = Menu
prompt-hold-walk = Hold: walk toward the pointer
prompt-hold = hold { $control }
prompt-hold-tag = HOLD
prompt-controls = Controls
prompt-or = Or
prompt-tile-walk = a tile to walk to it
prompt-tap-tile-walk = Or tap a tile to walk to it
pad-cross = Cross
pad-circle = Circle
pad-square = Square
pad-triangle = Triangle
pad-view = View
pad-menu = Menu
pad-minus = Minus
pad-plus = Plus
pad-back = Back
pad-bottom = Bottom button
pad-right = Right button
pad-left = Left button
pad-top = Top button
pad-d-pad = D-pad
pad-left-stick = Left stick
pad-right-stick = Right stick
remote-clickpad-edges = Clickpad edges
remote-thumb-edge = Thumb near an edge
remote-clickpad-press = Clickpad press
remote-touch-press = Touch surface press
remote-play-pause = Play/Pause
mouse-left = Left mouse button
mouse-right = Right mouse button
mouse-wheel = Mouse wheel
key-home = Home
key-end = End
key-page-up = Page Up
key-page-down = Page Down
key-insert = Insert
key-delete = Delete
key-space = Space
key-enter = Enter
key-backspace = Backspace
key-shift = Shift
key-right-shift = Right Shift
key-right-ctrl = Right Ctrl
key-right-alt = Right Alt
key-right-meta = Right Meta
key-num-enter = Num Enter
hud-too-small-warning = Smaller windows are not supported, and they won't be. You can continue with smaller tiles, but the pixel art will not be sharp, and some parts can be hard to read or to use.

## Journal and map

journal-people = People
journal-hints = Hints
journal-map = Map
    .yoda = Locator
journal-someone = Someone
journal-something = Something
journal-talk = Talk { $number }
journal-left-page = Left page
journal-right-page = Right page
journal-page = Page
journal-sections = Journal sections
    .yoda = Data holocron sections
journal-title = Journal
    .yoda = Data holocron
journal-close = Close the journal and resume
    .yoda = Close the data holocron and resume
journal-scroll = Scroll
journal-teleport-here = Teleport here
journal-read-in-people = Read in People
journal-close-details = Close the details
journal-done-stamp = Done
journal-note-to-self = Note to self
journal-then-inline = Then: { $then }
journal-then = Then
journal-open-requests = Open requests
journal-to-do = { $count } to do
journal-nobody-asks = Nobody asks you for anything now.
journal-done-head = Done
journal-done-count = { $count } done
journal-no-request-done = No request done yet.
journal-requests = Requests
journal-requests-count = { $open } open · { $done } done
journal-requests-empty = When someone asks you for something, the request goes here.
journal-hints-caption = Hints · Requests
journal-done-requests = Done requests
journal-pages-of = Pages { $first }–{ $last } of { $count }
journal-page-of = Page { $page } of { $count }
journal-continued = continued
journal-continues = continues…
journal-no-talks = No talks yet
journal-no-talks-note = Talk to the people that you meet. What they say goes in this journal.
    .yoda = Talk to the people that you meet. What they say goes in this data holocron.
journal-newer = Newer
journal-older = Older
journal-talk-map = Map: where you talked to { $who }
    .yoda = Locator: where you talked to { $who }
journal-talk-no-map-stamp = NO MAP YET
    .yoda = NO LOCATOR YET
journal-talk-no-map = No map yet: find the map to see where you talked to { $who }
    .yoda = No locator yet: find the locator to see where you talked to { $who }
map-here = You are here.
map-not-visited-yet = Not visited yet
map-way-opened = Way opened
map-blocked-way = Blocked way
map-start-town = Start town
map-done = Done
map-something-to-do = Something to do
map-passage = Passage
map-goal-reached = Goal reached
map-goal = Goal
map-teleporter = Teleporter
map-visited-place = Visited place
map-not-visited = Not visited
map-passage-closed = Passage, closed
map-passage-open = Passage, open
map-needs-item = Needs an item
map-you-are-here = You are here
map-place = { $place }, row { $row }, column { $column }
map-place-needs-item = { $place }, needs an item
map-place-here = { $place }, you are here
map-close-details = Close details
map-view-details = View details
map-select-place = Select a place
map-click-close = Click the ✕ or outside the note to close it
map-click-place = Click a place to see who is there
map-tap-close = Tap the ✕ or outside the note to close it
map-tap-place = Tap a place to see who is there
map-no-map = No map yet
    .yoda = No locator yet
map-find-map = Find the map: the world shows here.
    .yoda = Find the locator: the world shows here.
map-no-map-full = No map yet. Find the map: the world shows here.
    .yoda = No locator yet. Find the locator: the world shows here.
map-key = Key
map-key-list = Map key
    .yoda = Locator key
map-chart = World map: each square is a zone
    .yoda = Locator: each square is a zone
journal-done-sentence = Done.

## About, help and the seed pad

about-close = Close about
about-summary = Desktop Stories is a new engine for two LucasArts games: Indiana Jones and His Desktop Adventures (1996) and Star Wars: Yoda Stories (1997). It plays the files of the original game, which you give to it. It includes no file of the original games, and your files stay on your device.
about-license = License:
about-license-line = License: { $license }.
about-note = This program uses the data, fonts and code of these other projects, under their licenses.
about-notices = Notices
help-close = Close help
help-contents = Contents
help-previous-topic = Previous topic
help-next-topic = Next topic
help-no-file = No help file
help-no-file-body = The page did not get the help file of the game (*.HLP). Give it with the other game files to read the help here.
help-close-note = Close the note
seed-digits = Digits of the seed
seed-delete = Delete the last digit
seed-done = Done
hud-close-icon = close button

## The menus and the files screen of the Apple apps (Swift). `da-apple core` writes them to
## apple/Generated/Localizable.xcstrings: change them here. Only variables, no selects.
apple-about = About { $app }
apple-options = Options…
apple-hide = Hide { $app }
apple-hide-others = Hide Others
apple-show-all = Show All
apple-quit-app = Quit { $app }
apple-game = Game
apple-new-game = New Game…
apple-load-game = Load Game…
apple-save-game = Save Game…
apple-pause = Pause
apple-resume = Resume
apple-view = View
apple-full-screen = Enter Full Screen
apple-window = Window
apple-minimize = Minimize
apple-zoom = Zoom
apple-help = Help
apple-ok = OK
apple-app-help = { $app } Help
apple-files-title = Add the game files
apple-files-intro-computer = The app plays the files of the original game. They stay on this computer.
apple-files-intro-device = The app plays the files of the original game. They stay on this device.
apple-files-optional-note = Sounds, music and help are optional.
apple-files-data = Game data
apple-files-program = Program
apple-files-sounds = Sounds
apple-files-music = Music
apple-files-help = Help
apple-files-play = Play
apple-files-quit = Quit
apple-files-cancel = Cancel
apple-files-change-title = Change the game files
apple-files-change-intro = Give all the files of the new set. Play starts a new game with them. Your current game is saved automatically.
apple-files-choose = Choose…
apple-files-choose-folder = Choose the game folder
apple-files-choose-prompt = Choose the game files, or the folder of the game.
apple-files-drop-folder = Drop the game folder
apple-files-drop-from-files = or drop the folder here from Files
apple-files-drop-hint = or files, here or on the app icon
apple-files-needed = Needed
apple-files-optional = Optional
apple-files-in-sounds = In the sounds
apple-files-game-indy = Desktop Adventures
apple-files-game-yoda = Yoda Stories
apple-files-added = Added
apple-files-not-added = Not added
apple-files-found = { $count } found
apple-files-cannot-read = The game files cannot be read: { $error }
apple-files-none = There are no game files there.
apple-files-refused = These files are damaged or are not from the game: { $files }
apple-files-mixed-title = Files of two games
apple-files-mixed-intro = The game data and the program must be from the same game.
apple-files-mixed-drop = Drop the files of one game
apple-files-mixed-choose = Choose the files of one game
apple-files-not-used = Not used: { $file }
apple-files-from-indy = It is from Desktop Adventures.
apple-files-from-yoda = It is from Yoda Stories.
apple-files-choice-title = Two games found
apple-files-choice-intro = The app keeps both. Choose the one to play now.
apple-files-choice-needed = Data, program
apple-files-choice-sounds = sounds: { $count }
apple-files-choice-music = music: { $count }
apple-files-choice-help = help
apple-files-use = Use this game
apple-files-change-folder = Change folder…
apple-files-receive = Receive from a computer…
apple-receive-title = Receive the files
apple-receive-intro = On a computer on the same Wi-Fi, open the page of this app and add the game files there.
apple-receive-send = Send the link…
apple-receive-send-note = AirDrop it to your Mac: the page opens there, and you do not type the code.
apple-receive-scan = Or open this address on the computer, or scan the QR code with another device:
apple-receive-note = Keep this window open until the computer sent all the files.
apple-receive-failed = The files cannot be received: { $error }
apple-receive-done = Done

## The Apple TV app (apple/tvOS, Swift), as the other `apple-` texts.
apple-tv-missing-files = The game files are missing. Add desktop.daw and deskadv.exe, or yodesk.dta and yodesk.exe, with the sounds and the help of their folder.

## The files screen of the web page (web/). The page gets them from the WebAssembly module.
web-files-title = Add the game files
web-files-intro = The page plays the files of the original game. They stay on this device: the page sends them to no server.
web-files-drop-label = Game files
web-files-drop = Drop the game folder here
web-files-drop-hint = or its files, anywhere on this page
web-files-drop-hint-window = or its files, anywhere in this window
web-files-drop-hint-touch = or choose its files
web-files-choose-folder = Choose folder…
web-files-choose-files = Choose files
web-files-optional-note = Sounds, music and help are optional.
web-files-play = Play
web-files-cancel = Cancel
web-files-change-title = Change the game files
web-files-change-intro = Give all the files of the new set. Play starts a new game with them. Your current game is saved automatically.
web-files-data = Game data
web-files-program = Program
web-files-sounds = Sounds
web-files-music = Music
web-files-help = Help
web-files-needed = Needed
web-files-optional = Optional
web-files-found = { $count } found
web-files-none = There are no game files there.
web-files-refused = These files are damaged or are not from the game: { $files }
web-files-error = The game cannot use these files: { $error }

saves-new = New save
saves-new-file = A new file: { $file }
saves-when = { $month }/{ $day }/{ $year } { $hour }:{ $minute }
saves-autosave = Autosave
saves-autosave-when = Autosave · { $when }
saves-puzzles = { $solved } of { $puzzles } puzzles
saves-world-small = Small world
saves-world-middle = Middle world
saves-world-large = Large world
saves-files-missing = Cannot open: files missing
saves-games = Game
saves-show-hidden = Show saves that cannot open
saves-hidden-note = { $count } from { $game }: its game files are missing
saves-add-files = Add the files of { $game } to open this save. You can still export it or delete it.
saves-add-files-share = Add the files of { $game } to open this save. You can still share it or delete it.
saves-game-stays = This save is from { $game }, the game you play now.
saves-game-changes = This save is from { $game }: the game changes when you open it.
saves-reading = Reading…
saves-broken = Not a game file
saves-empty = No saved games yet.
saves-replace = Replace
saves-open = Open
saves-delete = Delete
saves-delete-confirm = Delete for good
saves-delete-title = Delete this saved game?
saves-delete-body = This saved game will be deleted for good. You cannot undo this.
saves-download = Download
saves-share = Share…
saves-other-file = Other file…
saves-show-finder = Show in Finder
saves-show-explorer = Show in the file explorer
saves-export = Export
share-files-title = Share files
share-files-body = On a phone or a computer on the same network, scan the code or open this address:
share-files-code = Code
share-files-address = Address
share-files-note = There you can download, add and delete saved games and game files. The sharing stops when you close this window. Restart to play with new game files: the game in progress is kept.
share-files-restart = Restart
share-files-starting = Starting…
share-files-failed = The files cannot be shared: { $error }
share-files-no-network = this device has no network
share-link-body = Manage your saved games and game files from a Mac or another device on the same Wi-Fi.
share-link-send = Send the link…
share-link-send-note = AirDrop it to your Mac: the page opens there, and you do not type the code.
share-link-scan = Or scan this code with the camera of the other device. Tap the code to make it larger.
share-link-note = Keep this window open: the sharing stops when you close it or leave the app.
share-code-title = Scan the code
share-code-note = Use the camera of the other device, on the same Wi-Fi.
options-link-share-files = Share files…

## The choice of the app icon

app-icon-title = App icon
app-icon-both = Both games
# The name of an icon for the accessibility tree.
app-icon-name = { $group }, icon { $number }
apple-tv-share-missing = The game files are not on this Apple TV. On a phone or a computer on the same network, scan the code or open the address, and add the files of the original game: desktop.daw and deskadv.exe, or yodesk.dta and yodesk.exe. Then press Play.
apple-share-code = Code: { $code }
web-share-title = Desktop Stories files
web-share-intro = { $device ->
    [tv] Add, download and delete the files on your TV. The sharing stops when you close the window there.
   *[other] Add, download and delete the files on your iPhone or iPad. The sharing stops when you close the window there.
}
web-share-code-prompt = { $device ->
    [tv] Type the 6 digits that the TV shows
   *[other] Type the 6 digits that the iPhone or iPad shows
}
web-share-code-hint = { $device ->
    [tv] You can paste the code. Or scan the QR code on the TV with the camera of your phone: then you need no code.
   *[other] You can paste the code. Or scan the QR code with the camera of another device: then you need no code.
}
web-share-code-wrong = The code is not correct.
web-share-locked = { $device ->
    [tv] Too many wrong codes. Open the window again on the TV.
   *[other] Too many wrong codes. Open the window again on the iPhone or iPad.
}
web-share-game-files = Game files
web-share-saves = Saved games
web-share-tab-saves = Saves
web-share-tab-indy = Adventures
web-share-tab-yoda = Yoda
web-share-add-saves = Add saves…
web-share-add-folder = Add folder…
web-share-add-files = Add files…
web-share-show-files = Show { $count } files
web-share-no-saves = There are no saved games. Add a save, or drop it here.
web-share-playing = Playing now
web-share-ready = Ready to play
web-share-incomplete = Files missing
web-share-no-files = No files
web-share-download = Download
web-share-delete = Delete
web-share-cancel = Cancel
web-share-delete-ask = Delete { $file }?
web-share-sending = Sending { $done } of { $count }…
web-share-sent = Files sent: { $count }
web-share-nothing = There are no game files or saved games there.
web-share-refused = These files are damaged or are not from the game: { $files }
web-share-failed = That did not work: { $files }
web-share-closed = { $device ->
    [tv] The TV stopped sharing. Open the window again on the TV.
   *[other] The iPhone or iPad stopped sharing. Open the window again there.
}
web-share-in-app = In the app, read only
