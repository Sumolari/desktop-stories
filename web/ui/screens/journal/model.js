// The pure part of the journal screen (decisions/journal.md): the sections, the People
// entries made from the journal lines of the core, the requests of the Hints section, the
// places of the Map section, and the paging of the People pages. No DOM here, so that the
// node tests can check it.

/** The sections, in the order of the tabs. LT / RT go round at the ends (answer 6). */
export const SECTIONS = Object.freeze(["people", "hints", "map"]);
export const SECTION_TITLES = Object.freeze({ people: "People", hints: "Hints", map: "Map" });

/** The section `delta` steps after `section`, round at the ends. */
export function stepSection(section, delta) {
  const index = Math.max(0, SECTIONS.indexOf(section));
  const count = SECTIONS.length;
  return SECTIONS[(((index + delta) % count) + count) % count];
}

/** One key for each person. The core gives no name to the hero and to the characters, so
 * the characters of one kind (one number) are one person. */
export function speakerKey(line) {
  if (line.speaker === "hero") return "hero";
  if (line.speaker === "character" || line.speaker === "tile") return `${line.speaker}:${line.speakerId}`;
  return "unknown";
}

/** The words of the boards: Indy is "You"; the other speakers were "Talked to". The core
 * has the name of some tiles only; the others are "Someone". */
export function speakerLabel(line) {
  if (line.speaker === "hero") return { name: "Indy", subtitle: "You" };
  return { name: line.name || "Someone", subtitle: "Talked to" };
}

/**
 * Parts of the text: the words of 3 or more capitals (names, places, things) are in bold on
 * a gold band (decisions/journal.md, from option D). `[{ text, caps }]`.
 */
export function textRuns(text) {
  const runs = [];
  const pattern = /(?<!\p{L})\p{Lu}{3,}(?!\p{L})/gu;
  let at = 0;
  for (const match of text.matchAll(pattern)) {
    if (match.index > at) runs.push({ text: text.slice(at, match.index), caps: false });
    runs.push({ text: match[0], caps: true });
    at = match.index + match[0].length;
  }
  if (at < text.length) runs.push({ text: text.slice(at), caps: false });
  return runs;
}

/** Runs of lines with the same talk and the same speaker, oldest first. */
function speakerRuns(lines) {
  const runs = [];
  for (const line of lines) {
    const key = speakerKey(line);
    const last = runs.at(-1);
    if (last && last.key === key && last.talk === line.talk) last.lines.push(line);
    else runs.push({ key, talk: line.talk, lines: [line] });
  }
  return runs;
}

/**
 * The People entries, newest first. Next talks of the same person make one entry, with a
 * "Talk N" label on each talk when that person has 2 or more talks in the whole journal
 * (decisions/journal.md, option A with the additions). Each entry:
 * `{ key, name, subtitle, speaker, speakerId, mapCell, zone, talks: [{ talk, label, lines }] }`,
 * talks newest first, the lines of a talk oldest first.
 */
export function peopleEntries(lines) {
  const runs = speakerRuns(lines);
  const talksOf = new Map();
  for (const run of runs) {
    const talks = talksOf.get(run.key) ?? [];
    if (talks.at(-1) !== run.talk) talks.push(run.talk);
    talksOf.set(run.key, talks);
  }
  const entries = [];
  for (const run of runs.toReversed()) {
    const talks = talksOf.get(run.key);
    const number = talks.indexOf(run.talk) + 1;
    const talk = {
      talk: run.talk,
      label: talks.length >= 2 ? `Talk ${number}` : null,
      lines: run.lines.map(({ sequence, text }) => ({ sequence, text })),
    };
    const last = entries.at(-1);
    if (last?.key === run.key) {
      const same = last.talks.at(-1);
      if (same.talk === run.talk) same.lines.unshift(...talk.lines);
      else last.talks.push(talk);
      continue;
    }
    const newest = run.lines.at(-1);
    entries.push({
      key: run.key,
      ...speakerLabel(newest),
      speaker: newest.speaker,
      speakerId: newest.speakerId,
      mapCell: newest.mapCell,
      zone: newest.zone,
      talks: [talk],
    });
  }
  return entries;
}

/**
 * The requests of the Hints section (H2): `{ open, done }`, each newest first. A request is
 * `{ cell, entry, key, name, speaker, speakerId, mapCell, ask, then }`: `ask` are the lines
 * of the request (the run of the speaker that ends at `entry`), `then` the lines of the
 * last later talk of the same person in the same cell (only for a done request).
 */
export function hintRequests(lines, requests) {
  const open = [];
  const done = [];
  for (const request of requests) {
    const last = lines[request.entry];
    if (!last) continue;
    const key = speakerKey(last);
    const ask = [];
    for (let index = request.entry; index >= 0; index--) {
      const line = lines[index];
      if (line.talk !== last.talk || speakerKey(line) !== key) break;
      ask.unshift(line.text);
    }
    let then = [];
    if (request.done) {
      const later = lines.slice(request.entry + 1).filter(
        (line) => speakerKey(line) === key && line.mapCell === last.mapCell && !line.request,
      );
      const talk = later.at(-1)?.talk;
      then = later.filter((line) => line.talk === talk).map((line) => line.text);
    }
    const item = {
      cell: request.cell,
      entry: request.entry,
      key,
      ...speakerLabel(last),
      speaker: last.speaker,
      speakerId: last.speakerId,
      mapCell: last.mapCell,
      ask,
      then,
    };
    (request.done ? done : open).push(item);
  }
  return { open, done };
}

/** The name of a place on the maps: zones have no names, so a place is "Start town" or
 * the name of its terrain (board JournalSections, M2). */
export function placeName(cell) {
  if (cell?.mark === "town") return "Start town";
  const terrain = cell?.terrain;
  return terrain ? terrain[0].toUpperCase() + terrain.slice(1) : "Place";
}

/**
 * The places with people that Indy talked to (Map section, "Places"), newest talk first:
 * `[{ cell, people: [{ key, name, speaker, speakerId }] }]`, the people newest first.
 * Lines of the hero, and lines with no map cell, do not count.
 */
export function placesWithPeople(lines) {
  const places = new Map();
  for (const line of lines.toReversed()) {
    if (line.speaker === "hero" || line.mapCell == null) continue;
    const place = places.get(line.mapCell) ?? { cell: line.mapCell, people: [] };
    places.set(line.mapCell, place);
    const key = speakerKey(line);
    if (!place.people.some((person) => person.key === key)) {
      place.people.push({ key, ...speakerLabel(line), speaker: line.speaker, speakerId: line.speakerId });
    }
  }
  return [...places.values()];
}

/**
 * Puts the People entries on pages. A block is `{ head, items: [{ height, keepWithNext }],
 * minHeight }`: the head (name and subtitle) shows again at the top of each part of the
 * block; a part is never shorter than `minHeight` (the mini map). An item with
 * `keepWithNext` (a "Talk N" label) does not end a part. `gap` goes between two parts on a
 * page. When one item does not fit on an empty page, it goes alone on that page.
 * Returns the pages: `[[{ block, from, to, continued }]]`, `to` not included.
 */
export function paginate(blocks, pageHeight, gap = 0) {
  const pages = [];
  let page = [];
  let used = 0;
  const newPage = () => {
    if (page.length) pages.push(page);
    page = [];
    used = 0;
  };
  blocks.forEach((block, index) => {
    let from = 0;
    while (from < block.items.length) {
      const start = page.length ? used + gap : 0;
      let height = block.head;
      let to = from;
      while (to < block.items.length) {
        const next = height + block.items[to].height;
        if (start + Math.max(block.minHeight, next) > pageHeight) break;
        height = next;
        to++;
      }
      while (to > from && to < block.items.length && block.items[to - 1].keepWithNext) {
        to--;
        height -= block.items[to].height;
      }
      if (to === from) {
        if (page.length) {
          newPage();
          continue;
        }
        to = from + 1;
        while (to < block.items.length && block.items[to - 1].keepWithNext) to++;
        height = block.head + block.items.slice(from, to).reduce((sum, item) => sum + item.height, 0);
      }
      page.push({ block: index, from, to, continued: from > 0 });
      used = start + Math.max(block.minHeight, height);
      from = to;
      if (from < block.items.length) newPage();
    }
  });
  newPage();
  return pages;
}

/** The first page of the entry with `key`, or -1. `pages` as `paginate` gives them. */
export function pageOfEntry(pages, entries, key) {
  return pages.findIndex((page) => page.some((part) => entries[part.block]?.key === key));
}
