import { test } from "node:test";
import assert from "node:assert/strict";

import { createScreenStack } from "./screens/stack.js";

function fakeCore() {
  const calls = [];
  return {
    calls,
    setJournalOpen: (open) => calls.push(["journal", open]),
    setOverlayOpen: (open) => calls.push(["overlay", open]),
  };
}

function fakeScreen(log, name) {
  return { show: (on) => log.push(`${name}:${on}`), key: (event) => event === `${name}-key` };
}

test("the game pauses while a screen is open and goes on after the last one closes", () => {
  const core = fakeCore();
  const log = [];
  const stack = createScreenStack({ core, now: () => 0 });
  stack.register("journal", fakeScreen(log, "journal"));
  stack.register("options", fakeScreen(log, "options"));

  stack.open("journal");
  assert.deepEqual(core.calls.splice(0), [["journal", true], ["overlay", false]]);
  stack.open("options");
  assert.deepEqual(core.calls.splice(0), [["journal", true], ["overlay", true]]);
  assert.equal(stack.top(), "options");
  stack.close();
  assert.deepEqual(core.calls.splice(0), [["journal", true], ["overlay", false]]);
  stack.close();
  assert.deepEqual(core.calls.splice(0), [["journal", false], ["overlay", false]]);
  assert.equal(stack.top(), null);
  assert.deepEqual(log, ["journal:true", "options:true", "options:false", "journal:false"]);
});

test("keys go to the top screen only, and toggle opens then closes", () => {
  const stack = createScreenStack({ core: fakeCore(), now: () => 0 });
  const log = [];
  stack.register("map", fakeScreen(log, "map"));
  stack.register("help", fakeScreen(log, "help"));
  assert.equal(stack.key("map-key"), false);
  stack.toggle("map");
  stack.open("help");
  assert.equal(stack.key("map-key"), false);
  assert.equal(stack.key("help-key"), true);
  stack.open("map");
  assert.equal(stack.top(), "map");
  stack.toggle("map");
  assert.equal(stack.top(), "help");
});
