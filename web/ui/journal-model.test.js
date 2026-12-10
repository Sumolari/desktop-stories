import { test } from "node:test";
import assert from "node:assert/strict";

import {
  hintRequests,
  pageOfEntry,
  paginate,
  peopleEntries,
  placeName,
  placesWithPeople,
  speakerKey,
  speakerLabel,
  stepSection,
  textRuns,
} from "./screens/journal/model.js";

let sequence = 0;
const line = (talk, speaker, speakerId, text, extra = {}) => ({
  sequence: sequence++,
  talk,
  zone: 1,
  mapCell: 44,
  speaker,
  speakerId,
  name: speaker === "tile" && speakerId === 447 ? "Bonifacio" : null,
  text,
  request: false,
  ...extra,
});

test("LT and RT go round the sections at the ends", () => {
  assert.equal(stepSection("people", 1), "hints");
  assert.equal(stepSection("map", 1), "people");
  assert.equal(stepSection("people", -1), "map");
  assert.equal(stepSection("hints", -1), "people");
});

test("speakers: the hero is Indy, named tiles keep their name, the others are Someone", () => {
  assert.deepEqual(speakerLabel({ speaker: "hero" }), { name: "Indy", subtitle: "You" });
  assert.deepEqual(speakerLabel({ speaker: "tile", name: "Bonifacio" }), { name: "Bonifacio", subtitle: "Talked to" });
  assert.deepEqual(speakerLabel({ speaker: "character", name: null }), { name: "Someone", subtitle: "Talked to" });
  assert.equal(speakerKey({ speaker: "character", speakerId: 7 }), "character:7");
  assert.equal(speakerKey({ speaker: "unknown", speakerId: null }), "unknown");
});

test("words of 3 or more capitals are marked, also with accents", () => {
  assert.deepEqual(textRuns("Habla con JOSÉ y MARCUS, no con EL."), [
    { text: "Habla con ", caps: false },
    { text: "JOSÉ", caps: true },
    { text: " y ", caps: false },
    { text: "MARCUS", caps: true },
    { text: ", no con EL.", caps: false },
  ]);
  assert.deepEqual(textRuns(""), []);
});

test("People entries: newest first, next talks of one person in one entry, Talk N labels", () => {
  sequence = 0;
  const lines = [
    line(0, "tile", 447, "¡Bienvenido!"),
    line(0, "tile", 447, "Habla conmigo de nuevo."),
    line(1, "tile", 447, "¿Has hablado con MARCUS?"),
    line(2, "hero", null, "Ah, mi casa..."),
    line(3, "character", 9, "Hola."),
  ];
  const entries = peopleEntries(lines);
  assert.deepEqual(
    entries.map((entry) => [entry.name, entry.talks.map((talk) => [talk.label, talk.lines.map((l) => l.text)])]),
    [
      ["Someone", [[null, ["Hola."]]]],
      ["Indy", [[null, ["Ah, mi casa..."]]]],
      [
        "Bonifacio",
        [
          ["Talk 2", ["¿Has hablado con MARCUS?"]],
          ["Talk 1", ["¡Bienvenido!", "Habla conmigo de nuevo."]],
        ],
      ],
    ],
  );
});

test("the Talk N label counts the talks of the person in the whole journal", () => {
  sequence = 0;
  const lines = [line(0, "tile", 447, "uno"), line(1, "hero", null, "yo"), line(2, "tile", 447, "dos")];
  const entries = peopleEntries(lines);
  assert.deepEqual(
    entries.map((entry) => [entry.name, entry.talks[0].label]),
    [
      ["Bonifacio", "Talk 2"],
      ["Indy", null],
      ["Bonifacio", "Talk 1"],
    ],
  );
});

test("one talk with two speakers gives one entry for each speaker", () => {
  sequence = 0;
  const lines = [line(0, "tile", 447, "pregunta"), line(0, "hero", null, "respuesta")];
  assert.deepEqual(
    peopleEntries(lines).map((entry) => entry.name),
    ["Indy", "Bonifacio"],
  );
});

test("hint requests: open and done, with the request lines and the later answer", () => {
  sequence = 0;
  const lines = [
    line(0, "tile", 500, "Necesito un AMULETO.", { request: true, mapCell: 12 }),
    line(0, "tile", 500, "Tráemelo.", { request: true, mapCell: 12 }),
    line(1, "tile", 600, "Busco un CRÁNEO.", { request: true, mapCell: 20 }),
    line(2, "tile", 500, "Puedes pasar.", { mapCell: 12 }),
  ];
  const { open, done } = hintRequests(lines, [
    { cell: 20, entry: 2, done: false },
    { cell: 12, entry: 1, done: true },
  ]);
  assert.deepEqual(
    open.map((r) => [r.cell, r.ask, r.then]),
    [[20, ["Busco un CRÁNEO."], []]],
  );
  assert.deepEqual(
    done.map((r) => [r.cell, r.ask, r.then]),
    [[12, ["Necesito un AMULETO.", "Tráemelo."], ["Puedes pasar."]]],
  );
});

test("hint requests skip an entry that the journal does not have", () => {
  assert.deepEqual(hintRequests([], [{ cell: 1, entry: 5, done: false }]), { open: [], done: [] });
});

test("places: cells with people, newest first, without the hero", () => {
  sequence = 0;
  const lines = [
    line(0, "tile", 447, "a", { mapCell: 44 }),
    line(1, "tile", 500, "b", { mapCell: 12 }),
    line(2, "hero", null, "c", { mapCell: 30 }),
    line(3, "character", 9, "d", { mapCell: 44 }),
    line(4, "tile", 1, "e", { mapCell: null }),
  ];
  assert.deepEqual(
    placesWithPeople(lines).map((place) => [place.cell, place.people.map((p) => p.key)]),
    [
      [44, ["character:9", "tile:447"]],
      [12, ["tile:500"]],
    ],
  );
  assert.equal(placeName({ mark: "town", terrain: "sand" }), "Start town");
  assert.equal(placeName({ mark: "puzzle", terrain: "forest" }), "Forest");
  assert.equal(placeName(null), "Place");
});

const block = (head, heights, minHeight = 0, keep = []) => ({
  head,
  minHeight,
  items: heights.map((height, index) => ({ height, keepWithNext: keep.includes(index) })),
});

test("paging: blocks fill a page, then go on to the next page with the head again", () => {
  const pages = paginate([block(20, [30, 30]), block(20, [30, 30, 30])], 150, 10);
  assert.deepEqual(pages, [
    [
      { block: 0, from: 0, to: 2, continued: false },
      { block: 1, from: 0, to: 1, continued: false },
    ],
    [{ block: 1, from: 1, to: 3, continued: true }],
  ]);
});

test("paging: the mini map height counts, and a Talk N label stays with its line", () => {
  const pages = paginate([block(20, [10], 60), block(20, [10, 30, 30], 60, [0])], 120, 10);
  assert.deepEqual(pages, [
    [{ block: 0, from: 0, to: 1, continued: false }],
    [{ block: 1, from: 0, to: 3, continued: false }],
  ]);
});

test("paging: an item that is too tall goes alone on its page", () => {
  const pages = paginate([block(20, [500, 10])], 100);
  assert.deepEqual(pages, [
    [{ block: 0, from: 0, to: 1, continued: false }],
    [{ block: 0, from: 1, to: 2, continued: true }],
  ]);
  assert.deepEqual(paginate([], 100), []);
});

test("the page of an entry", () => {
  const entries = [{ key: "a" }, { key: "b" }];
  const pages = [[{ block: 0, from: 0, to: 1 }], [{ block: 1, from: 0, to: 1 }]];
  assert.equal(pageOfEntry(pages, entries, "b"), 1);
  assert.equal(pageOfEntry(pages, entries, "c"), -1);
});
