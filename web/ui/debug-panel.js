// The debug panel: it shows only in debug mode, over both views. It has the switch to the
// classic Windows 3.1 picture, and the debug actions of the core by name (one button for each
// tool of `core.debugTools()`; the list is empty with a build of web/pkg that has no tools).

export function createDebugPanel(element, { core, debug, classicOn, onClassic }) {
  element.replaceChildren();
  const details = document.createElement("details");
  const summary = document.createElement("summary");
  summary.textContent = "Debug";
  const classic = document.createElement("label");
  classic.className = "switch";
  const box = document.createElement("input");
  box.type = "checkbox";
  box.checked = classicOn;
  box.addEventListener("change", () => {
    onClassic(box.checked);
    box.blur();
  });
  classic.append(box, " Classic Windows 3.1 window");
  const actions = document.createElement("div");
  actions.className = "debug-actions";
  actions.dataset.mount = "debug-actions";
  for (const { name, description } of core.debugTools()) {
    const button = document.createElement("button");
    button.className = "button";
    button.textContent = name;
    button.title = description;
    button.addEventListener("click", (event) => {
      core.debugAction(name, event.timeStamp);
      button.blur();
    });
    actions.append(button);
  }
  details.append(summary, classic, actions);
  element.append(details);
  debug.onDebugChange((on) => {
    element.hidden = !on;
  });
  return {
    /** The container of the debug actions, for a later module. */
    actions,
    setClassic(on) {
      box.checked = on;
    },
  };
}
