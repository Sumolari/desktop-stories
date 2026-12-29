//! The model of the journal screen (`docs/ui-rework/decisions/journal.md`): the sections,
//! the People entries that come from the journal lines of the core, the requests of the
//! Hints section, the places of the Map section, and the pages of the People section.
//! No drawing here.
//!
//! The lines come from [`Play::journal`](da_frontend::Play::journal) (oldest first), the
//! requests from [`Play::journal_requests`](da_frontend::Play::journal_requests).
//!
//! The People pages are measured with a [`TextMeasure`]. The sizes of [`PeopleMetrics`]
//! come from the CSS of the deleted JS journal (`web/ui/screens/journal/journal.css` in
//! git commit `43f7f98`).

use std::ops::Range;

use da_frontend::{JournalEntry, JournalRequest, Speaker};

use crate::mention::{self, Mention};
use crate::{FontFamily, TextMeasure, TextStyle};

/// A section of the journal, in the order of the tabs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    People,
    Hints,
    Map,
}

impl Section {
    pub const ALL: [Self; 3] = [Self::People, Self::Hints, Self::Map];

    /// The name on the tab.
    #[must_use]
    pub fn title(self) -> &'static str {
        match self {
            Self::People => da_i18n::text("journal-people"),
            Self::Hints => da_i18n::text("journal-hints"),
            Self::Map => da_i18n::text("journal-map"),
        }
    }

    /// The section `delta` steps after this one. LT / RT go round at the ends (answer 6).
    #[must_use]
    pub fn step(self, delta: i32) -> Self {
        let count = i64::try_from(Self::ALL.len()).unwrap_or(1);
        let index = Self::ALL
            .iter()
            .position(|&section| section == self)
            .unwrap_or(0);
        let index = i64::try_from(index).unwrap_or(0) + i64::from(delta);
        let index = usize::try_from(index.rem_euclid(count)).unwrap_or(0);
        Self::ALL[index]
    }
}

/// The words of the boards for a speaker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpeakerLabel {
    pub name: String,
}

/// The words for the speaker of `line`. The core has the name of the hero and of some tiles
/// only; the others are "Someone".
#[must_use]
pub fn speaker_label(line: &JournalEntry) -> SpeakerLabel {
    SpeakerLabel {
        name: line
            .name
            .clone()
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| da_i18n::text("journal-someone").to_owned()),
    }
}

/// One part of a text: a word of 3 or more capitals (`caps`), the marked mention of an item
/// (`mention`, see [`crate::mention::mark`]) or the text between them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextRun {
    /// The part as a byte range of the text.
    pub bytes: Range<usize>,
    /// The part as a range of `char`s of the text.
    pub chars: Range<usize>,
    pub caps: bool,
    pub mention: Option<Mention>,
}

/// The parts of `text`. The words of 3 or more capitals (names, places, things) show in
/// bold on a gold band (`decisions/journal.md`, from option D). A word is a run of letters
/// with no letter before or after it. A marked mention of an item is one part.
#[must_use]
pub fn text_runs(text: &str) -> Vec<TextRun> {
    let chars_to = |byte: usize| text[..byte].chars().count();
    let mut runs = Vec::new();
    let mut at = 0;
    for (bytes, mention) in mention::marked(text) {
        plain_runs(text, at..bytes.start, &mut runs);
        runs.push(TextRun {
            chars: chars_to(bytes.start)..chars_to(bytes.end),
            bytes: bytes.clone(),
            caps: false,
            mention: Some(mention),
        });
        at = bytes.end;
    }
    plain_runs(text, at..text.len(), &mut runs);
    runs
}

/// The runs of the part `span` of `text`, which has no mention.
fn plain_runs(text: &str, span: Range<usize>, runs: &mut Vec<TextRun>) {
    if span.is_empty() {
        return;
    }
    let part = &text[span.clone()];
    let first_char = text[..span.start].chars().count();
    let mut push = |bytes: Range<usize>, chars: Range<usize>, caps: bool| {
        runs.push(TextRun {
            bytes: span.start + bytes.start..span.start + bytes.end,
            chars: first_char + chars.start..first_char + chars.end,
            caps,
            mention: None,
        });
    };
    let mut at = (0, 0);
    for (bytes, chars) in caps_words(part) {
        if bytes.start > at.0 {
            push(at.0..bytes.start, at.1..chars.start, false);
        }
        at = (bytes.end, chars.end);
        push(bytes, chars, true);
    }
    if at.0 < part.len() {
        push(at.0..part.len(), at.1..part.chars().count(), false);
    }
}

/// The byte ranges and the `char` ranges of the runs of words in capitals
/// ([`crate::hud_geometry::caps_runs`]).
fn caps_words(text: &str) -> Vec<(Range<usize>, Range<usize>)> {
    let chars_to = |byte: usize| text[..byte].chars().count();
    crate::hud_geometry::caps_runs(text)
        .into_iter()
        .map(|run| {
            let chars = chars_to(run.start)..chars_to(run.end);
            (run, chars)
        })
        .collect()
}

/// One line of a talk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TalkLine {
    pub sequence: u32,
    pub text: String,
}

/// One talk of a People entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Talk {
    pub talk: u32,
    /// "Talk N" when the person has 2 or more talks in the whole journal.
    pub label: Option<String>,
    /// Oldest first.
    pub lines: Vec<TalkLine>,
}

/// One entry of the People section: next talks of one person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersonEntry {
    /// The person. The core gives no name to the hero and to the characters, so the
    /// characters of one kind (one number) are one person.
    pub key: Speaker,
    pub label: SpeakerLabel,
    /// The map cell and zone of the newest line.
    pub map_cell: Option<usize>,
    pub zone: u16,
    /// Newest first.
    pub talks: Vec<Talk>,
}

/// Runs of lines with the same talk and the same speaker, oldest first.
fn speaker_runs(lines: &[JournalEntry]) -> Vec<(Speaker, u32, Vec<&JournalEntry>)> {
    let mut runs: Vec<(Speaker, u32, Vec<&JournalEntry>)> = Vec::new();
    for line in lines {
        match runs.last_mut() {
            Some((key, talk, run)) if *key == line.speaker && *talk == line.talk => run.push(line),
            _ => runs.push((line.speaker, line.talk, vec![line])),
        }
    }
    runs
}

/// The People entries, newest first. Next talks of the same person make one entry, with a
/// "Talk N" label on each talk when that person has 2 or more talks in the whole journal
/// (`decisions/journal.md`, option A with the additions). A talk with the same texts as a later
/// talk of the same person is not shown.
#[must_use]
pub fn people_entries(lines: &[JournalEntry]) -> Vec<PersonEntry> {
    let mut runs = speaker_runs(lines);
    let texts =
        |run: &[&JournalEntry]| run.iter().map(|line| line.text.clone()).collect::<Vec<_>>();
    let mut index = 0;
    while index < runs.len() {
        let (key, _, run) = &runs[index];
        let repeated = runs[index + 1..]
            .iter()
            .any(|(other, _, later)| other == key && texts(later) == texts(run));
        if repeated {
            runs.remove(index);
        } else {
            index += 1;
        }
    }
    let mut talks_of: Vec<(Speaker, Vec<u32>)> = Vec::new();
    for (key, talk, _) in &runs {
        let index = talks_of
            .iter()
            .position(|(other, _)| other == key)
            .unwrap_or_else(|| {
                talks_of.push((*key, Vec::new()));
                talks_of.len() - 1
            });
        let talks = &mut talks_of[index].1;
        if talks.last() != Some(talk) {
            talks.push(*talk);
        }
    }
    let mut entries: Vec<PersonEntry> = Vec::new();
    for (key, talk_number, run) in runs.iter().rev() {
        let talks = talks_of
            .iter()
            .find(|(other, _)| other == key)
            .map_or(&[][..], |(_, talks)| talks.as_slice());
        let number = talks
            .iter()
            .position(|talk| talk == talk_number)
            .unwrap_or(0)
            + 1;
        let talk = Talk {
            talk: *talk_number,
            label: (talks.len() >= 2)
                .then(|| da_i18n::text_with("journal-talk", &[("number", number.into())])),
            lines: run
                .iter()
                .map(|line| TalkLine {
                    sequence: line.sequence,
                    text: line.text.clone(),
                })
                .collect(),
        };
        if let Some(last) = entries.last_mut().filter(|last| last.key == *key) {
            match last.talks.last_mut() {
                Some(same) if same.talk == talk.talk => {
                    same.lines.splice(0..0, talk.lines);
                }
                _ => last.talks.push(talk),
            }
            continue;
        }
        let Some(newest) = run.last() else { continue };
        entries.push(PersonEntry {
            key: *key,
            label: speaker_label(newest),
            map_cell: newest.map_cell,
            zone: newest.zone,
            talks: vec![talk],
        });
    }
    entries
}

/// A request of the Hints section (H2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HintRequest {
    /// The map cell of the gate puzzle.
    pub cell: usize,
    /// The index in the journal of the last line of the request.
    pub entry: usize,
    pub key: Speaker,
    pub label: SpeakerLabel,
    pub map_cell: Option<usize>,
    /// The lines of the request: the run of the speaker in one talk that ends at `entry`.
    pub ask: Vec<String>,
    /// For a done request: the lines of the last later talk of the same person in the same
    /// cell.
    pub then: Vec<String>,
}

/// The requests of the Hints section, in the order of the core.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HintRequests {
    pub open: Vec<HintRequest>,
    pub done: Vec<HintRequest>,
}

/// The requests of the Hints section. A request with an entry that the journal does not
/// have is skipped.
#[must_use]
pub fn hint_requests(lines: &[JournalEntry], requests: &[JournalRequest]) -> HintRequests {
    let mut result = HintRequests::default();
    for request in requests {
        let Some(last) = lines.get(request.entry) else {
            continue;
        };
        let key = last.speaker;
        let mut ask: Vec<String> = lines[..=request.entry]
            .iter()
            .rev()
            .take_while(|line| line.talk == last.talk && line.speaker == key)
            .map(|line| line.text.clone())
            .collect();
        ask.reverse();
        let mut then = Vec::new();
        if request.done {
            let later: Vec<&JournalEntry> = lines[request.entry + 1..]
                .iter()
                .filter(|line| {
                    line.speaker == key && line.map_cell == last.map_cell && !line.request
                })
                .collect();
            if let Some(talk) = later.last().map(|line| line.talk) {
                then = later
                    .iter()
                    .filter(|line| line.talk == talk)
                    .map(|line| line.text.clone())
                    .collect();
            }
        }
        let item = HintRequest {
            cell: request.cell,
            entry: request.entry,
            key,
            label: speaker_label(last),
            map_cell: last.map_cell,
            ask,
            then,
        };
        if request.done {
            result.done.push(item);
        } else {
            result.open.push(item);
        }
    }
    result
}

/// A person of a place in the Map section.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlacePerson {
    pub key: Speaker,
    pub label: SpeakerLabel,
}

/// A place with people that Indy talked to (Map section, "Places").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub cell: usize,
    /// Newest first.
    pub people: Vec<PlacePerson>,
}

/// The places with people that Indy talked to, newest talk first. Lines of the hero and
/// lines with no map cell do not count.
#[must_use]
pub fn places_with_people(lines: &[JournalEntry]) -> Vec<Place> {
    let mut places: Vec<Place> = Vec::new();
    for line in lines.iter().rev() {
        let Some(cell) = line.map_cell else { continue };
        if line.speaker == Speaker::Hero {
            continue;
        }
        let index = places
            .iter()
            .position(|place| place.cell == cell)
            .unwrap_or_else(|| {
                places.push(Place {
                    cell,
                    people: Vec::new(),
                });
                places.len() - 1
            });
        let people = &mut places[index].people;
        if !people.iter().any(|person| person.key == line.speaker) {
            people.push(PlacePerson {
                key: line.speaker,
                label: speaker_label(line),
            });
        }
    }
    places
}

// Paging of the People section.

/// One item of a block: it can end a part of the block unless `keep_with_next`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlockItem {
    pub height: f32,
    pub keep_with_next: bool,
}

/// A thing to put on pages: a head that shows again at the top of each part of the block,
/// and items. A part is never shorter than `min_height` (the mini map). A part that does
/// not end the block keeps `tail` under its items (the "continues" line).
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub head: f32,
    pub min_height: f32,
    pub tail: f32,
    pub items: Vec<BlockItem>,
}

/// The items `from..to` of the block `block` on a page. `continued`: the part is not the
/// start of the block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    pub block: usize,
    pub from: usize,
    pub to: usize,
    pub continued: bool,
}

/// Puts `blocks` on pages of `page_height`, with `gap` between two parts on a page. An
/// item with `keep_with_next` (a "Talk N" label) does not end a part. When one item does
/// not fit on an empty page, it goes alone on that page.
#[must_use]
pub fn paginate(blocks: &[Block], page_height: f32, gap: f32) -> Vec<Vec<Part>> {
    let mut pages = Vec::new();
    let mut page: Vec<Part> = Vec::new();
    let mut used = 0.0_f32;
    let mut new_page = |page: &mut Vec<Part>, used: &mut f32| {
        if !page.is_empty() {
            pages.push(std::mem::take(page));
        }
        *used = 0.0;
    };
    for (index, block) in blocks.iter().enumerate() {
        let items = &block.items;
        let mut from = 0;
        while from < items.len() {
            let start = if page.is_empty() { 0.0 } else { used + gap };
            let mut height = block.head;
            let mut to = from;
            while to < items.len() {
                let next = height + items[to].height;
                let tail = if to + 1 < items.len() {
                    block.tail
                } else {
                    0.0
                };
                if start + block.min_height.max(next + tail) > page_height {
                    break;
                }
                height = next;
                to += 1;
            }
            while to > from && to < items.len() && items[to - 1].keep_with_next {
                to -= 1;
                height -= items[to].height;
            }
            if to == from {
                if !page.is_empty() {
                    new_page(&mut page, &mut used);
                    continue;
                }
                to = from + 1;
                while to < items.len() && items[to - 1].keep_with_next {
                    to += 1;
                }
                height = block.head + items[from..to].iter().map(|item| item.height).sum::<f32>();
            }
            page.push(Part {
                block: index,
                from,
                to,
                continued: from > 0,
            });
            let tail = if to < items.len() { block.tail } else { 0.0 };
            used = start + block.min_height.max(height + tail);
            from = to;
            if from < items.len() {
                new_page(&mut page, &mut used);
            }
        }
    }
    new_page(&mut page, &mut used);
    pages
}

/// The first page with a part of the entry with `key`. `pages` as [`paginate`] gives them
/// for `entries`.
#[must_use]
pub fn page_of_entry(pages: &[Vec<Part>], entries: &[PersonEntry], key: Speaker) -> Option<usize> {
    pages.iter().position(|page| {
        page.iter().any(|part| {
            entries
                .get(part.block)
                .is_some_and(|entry| entry.key == key)
        })
    })
}

/// One item of a People entry, in the order of the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryItem<'a> {
    /// A "Talk N" label. It stays on the page of the next item.
    TalkLabel(&'a str),
    /// One line of a talk: one paragraph on the page.
    /// Row `row` of the `rows` rows of one line of a talk in the width of the metrics: a
    /// long line goes on to the next page at a row, not over the page buttons (the user,
    /// 2026-12-22).
    Row {
        text: &'a str,
        row: usize,
        rows: usize,
    },
}

/// The items of `entry`: for each talk, its label and the rows of its lines.
#[must_use]
pub fn entry_items<'a>(
    entry: &'a PersonEntry,
    metrics: &PeopleMetrics,
    measure: &dyn TextMeasure,
) -> Vec<EntryItem<'a>> {
    let mut items = Vec::new();
    for talk in &entry.talks {
        if let Some(label) = &talk.label {
            items.push(EntryItem::TalkLabel(label));
        }
        for line in &talk.lines {
            let text = line.text.as_str();
            let rows = wrap_text(
                text,
                metrics.body_width,
                &metrics.line,
                &metrics.line_caps,
                measure,
            )
            .len()
            .max(1);
            items.extend((0..rows).map(|row| EntryItem::Row { text, row, rows }));
        }
    }
    items
}

/// The subtitle of the head of an entry part: only a part after a page break has one (W25).
#[must_use]
pub fn head_subtitle(continued: bool) -> Option<&'static str> {
    continued.then(|| da_i18n::text("journal-continued"))
}

/// The two forms of the journal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// Two pages with side tabs.
    Book,
    /// One page with top tabs (phones).
    Page,
}

/// The space between two entry parts on a People page: the rule and 14 px on each side.
pub const ENTRY_GAP: f32 = 29.0;

/// The space at the bottom of a People page that the paging keeps free.
const PAGE_SLACK: f32 = 2.0;

/// The space that each item takes after its own height (the JS measure added it to round
/// up the measured heights).
const ITEM_SLACK: f32 = 1.0;

/// The `line-height` of the journal text, as a factor of the font size.
const PAPER_LINE_HEIGHT: f32 = 1.45;

/// The CSS `normal` line height, as a factor of the font size. The real value comes from
/// the font; 1.2 is not checked against Josefin Sans.
const NORMAL_LINE_HEIGHT: f32 = 1.2;

/// The sizes of the content of a page, in the design px of the journal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PeopleSizes {
    pub text: f32,
    /// The line height, as a factor of the font size.
    pub text_line: f32,
    pub name: f32,
    /// "Talk N", and the subtitle of a head.
    pub label: f32,
    /// The side of the mini map.
    pub mini_map: f32,
    /// The space between the mini map and the text.
    pub map_gap: f32,
    pub map_padding_bottom: f32,
}

impl PeopleSizes {
    /// The sizes of the paper journal (`journal.css`).
    #[must_use]
    pub const fn paper(form: Form) -> Self {
        let (text, name, mini_map, map_gap, map_padding_bottom) = match form {
            Form::Book => (19.0, 16.0, 84.0, 18.0, 13.0),
            Form::Page => (16.0, 15.0, 60.0, 14.0, 9.0),
        };
        Self {
            text,
            text_line: PAPER_LINE_HEIGHT,
            name,
            label: 13.0,
            mini_map,
            map_gap,
            map_padding_bottom,
        }
    }
}

/// The text styles and spaces of a People entry, in device px.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PeopleMetrics {
    /// The width of the entry text: the page content less the mini map and its gap.
    pub body_width: f32,
    /// The person name; it shows in capitals.
    pub name: TextStyle,
    pub name_line_height: f32,
    pub subtitle: TextStyle,
    pub subtitle_line_height: f32,
    /// The space between the name and the subtitle.
    pub head_gap: f32,
    /// The space under the subtitle.
    pub head_padding_bottom: f32,
    /// The "Talk N" label; it shows in capitals.
    pub talk: TextStyle,
    pub talk_line_height: f32,
    pub talk_padding_top: f32,
    pub line: TextStyle,
    /// The style of the words of 3 or more capitals in a line.
    pub line_caps: TextStyle,
    pub line_height: f32,
    pub line_padding_bottom: f32,
    /// The height of the mini map with its padding: the smallest height of a part.
    pub mini_map_height: f32,
}

impl PeopleMetrics {
    /// The metrics of `sizes` for a page content `content_width` px wide. Multiply the sizes by
    /// the scale of the journal for device px.
    #[must_use]
    pub fn new(sizes: &PeopleSizes, content_width: f32) -> Self {
        let PeopleSizes {
            text,
            text_line,
            name,
            label,
            mini_map,
            map_gap,
            map_padding_bottom,
        } = *sizes;
        let ui = |weight, size_px, letter_spacing_em| TextStyle {
            family: FontFamily::JosefinSans,
            weight,
            size_px,
            letter_spacing_em,
        };
        let line = TextStyle {
            family: FontFamily::Alegreya,
            weight: 400,
            size_px: text,
            letter_spacing_em: 0.0,
        };
        Self {
            body_width: (content_width - mini_map - map_gap).max(0.0),
            name: TextStyle {
                family: FontFamily::Spectral,
                weight: 500,
                size_px: name,
                letter_spacing_em: 0.08,
            },
            name_line_height: name * text_line,
            subtitle: ui(400, label, 0.0),
            subtitle_line_height: label * NORMAL_LINE_HEIGHT,
            head_gap: 2.0,
            head_padding_bottom: 6.0,
            talk: ui(400, label, 0.1),
            talk_line_height: label * NORMAL_LINE_HEIGHT,
            talk_padding_top: 6.0,
            line,
            line_caps: TextStyle {
                weight: 700,
                ..line
            },
            line_height: text * text_line,
            line_padding_bottom: 6.0,
            mini_map_height: 4.0 + mini_map + map_padding_bottom,
        }
    }
}

/// The lines of `text` in `max_width` px, as byte ranges of `text` without the spaces at
/// the line breaks. A line breaks at white space only, and always at a line end of the
/// text (an empty line gives no line); a word that is wider than
/// `max_width` goes alone on its line. The words of 3 or more capitals are measured in
/// `caps`, the rest in `regular`.
#[must_use]
pub fn wrap_text(
    text: &str,
    max_width: f32,
    regular: &TextStyle,
    caps: &TextStyle,
    measure: &dyn TextMeasure,
) -> Vec<Range<usize>> {
    type WrapKey = (u64, String, u32, StyleBits, StyleBits);
    /// The most wraps that are kept; then all go.
    const KEPT: usize = 4096;
    thread_local! {
        /// Each journal build wraps all the lines of People again: the wraps were a third
        /// of a build of People, and builds of 7 ms were slow frames on the Apple TV HD.
        static WRAPS: std::cell::RefCell<std::collections::HashMap<WrapKey, Vec<Range<usize>>>> =
            std::cell::RefCell::default();
    }
    let Some(id) = measure.cache_id() else {
        return new_wrap(text, max_width, regular, caps, measure);
    };
    let key = (
        id,
        text.to_owned(),
        max_width.to_bits(),
        style_bits(regular),
        style_bits(caps),
    );
    if let Some(lines) = WRAPS.with_borrow(|wraps| wraps.get(&key).cloned()) {
        return lines;
    }
    let (lines, keep) = if measure.real_widths() {
        (new_wrap(text, max_width, regular, caps, measure), true)
    } else {
        // A measure that collects texts (`Ui::prepare_step`): its wrap is kept when each
        // width was a real one, so that the next builds of People do not wrap again.
        let shaped = Shaped {
            measure,
            all: std::cell::Cell::new(true),
        };
        let lines = new_wrap(text, max_width, regular, caps, &shaped);
        (lines, shaped.all.get())
    };
    if !keep {
        return lines;
    }
    WRAPS.with_borrow_mut(|wraps| {
        if wraps.len() >= KEPT {
            wraps.clear();
        }
        wraps.insert(key, lines.clone());
    });
    lines
}

/// A measure that gives the widths of the shapes that `measure` has
/// ([`TextMeasure::shaped_widths`]), else the widths of `measure`: `all` becomes false
/// then.
struct Shaped<'a> {
    measure: &'a dyn TextMeasure,
    all: std::cell::Cell<bool>,
}

impl TextMeasure for Shaped<'_> {
    fn width(&self, text: &str, style: &TextStyle) -> f32 {
        self.measure.shaped_width(text, style).unwrap_or_else(|| {
            self.all.set(false);
            self.measure.width(text, style)
        })
    }

    fn widths(&self, text: &str, ranges: &[Range<usize>], style: &TextStyle) -> Vec<f32> {
        self.measure
            .shaped_widths(text, ranges, style)
            .unwrap_or_else(|| {
                self.all.set(false);
                self.measure.widths(text, ranges, style)
            })
    }

    fn baseline(&self, style: &TextStyle) -> f32 {
        self.measure.baseline(style)
    }

    fn cap_height(&self, style: &TextStyle) -> f32 {
        self.measure.cap_height(style)
    }

    fn real_widths(&self) -> bool {
        self.measure.real_widths()
    }
}

/// The parts of a [`TextStyle`] as keys: family, weight, size and letter spacing.
type StyleBits = (FontFamily, u16, u32, u32);

fn style_bits(style: &TextStyle) -> StyleBits {
    (
        style.family,
        style.weight,
        style.size_px.to_bits(),
        style.letter_spacing_em.to_bits(),
    )
}

fn new_wrap(
    text: &str,
    max_width: f32,
    regular: &TextStyle,
    caps: &TextStyle,
    measure: &dyn TextMeasure,
) -> Vec<Range<usize>> {
    let words = words(text);
    let mut widths = vec![0.0; words.len()];
    for run in text_runs(text) {
        // The parts of the words in the run, from the run start.
        let (indexes, parts): (Vec<usize>, Vec<Range<usize>>) = words
            .iter()
            .enumerate()
            .filter_map(|(index, word)| {
                let start = run.bytes.start.max(word.start);
                let end = run.bytes.end.min(word.end);
                (start < end).then(|| (index, start - run.bytes.start..end - run.bytes.start))
            })
            .unzip();
        let style = if run.caps { caps } else { regular };
        let part_widths = run.mention.as_ref().map_or_else(
            || measure.widths(&text[run.bytes.clone()], &parts, style),
            |mention| vec![mention.width(regular, measure); parts.len()],
        );
        for (index, width) in indexes.into_iter().zip(part_widths) {
            widths[index] += width;
        }
    }
    let space = measure.width(" ", regular);
    let mut lines = Vec::new();
    let mut line: Option<(Range<usize>, f32)> = None;
    for (word, width) in words.into_iter().zip(widths) {
        let new_paragraph = line
            .as_ref()
            .is_some_and(|(current, _)| text[current.end..word.start].contains('\n'));
        line = match line {
            Some((current, _)) if new_paragraph => {
                lines.push(current);
                Some((word, width))
            }
            Some((current, used)) if used + space + width <= max_width => {
                Some((current.start..word.end, used + space + width))
            }
            Some((current, _)) => {
                lines.push(current);
                Some((word, width))
            }
            None => Some((word, width)),
        };
    }
    lines.extend(line.map(|(range, _)| range));
    lines
}

/// The byte ranges of the words of `text`: the parts between white space. The white space
/// in the name of a marked mention does not break a word.
fn words(text: &str) -> Vec<Range<usize>> {
    let mentions: Vec<Range<usize>> = mention::marked(text)
        .into_iter()
        .map(|(range, _)| range)
        .collect();
    let mut words = Vec::new();
    let mut start = None;
    for (byte, letter) in text.char_indices() {
        let space = letter.is_whitespace() && !mentions.iter().any(|range| range.contains(&byte));
        match (space, start) {
            (true, Some(from)) => {
                words.push(from..byte);
                start = None;
            }
            (false, None) => start = Some(byte),
            _ => {}
        }
    }
    words.extend(start.map(|from| from..text.len()));
    words
}

/// The number of lines of `text` in `max_width` px, in one style.
fn line_count(text: &str, max_width: f32, style: &TextStyle, measure: &dyn TextMeasure) -> f32 {
    let lines = wrap_text(text, max_width, style, style, measure)
        .len()
        .max(1);
    #[expect(
        clippy::cast_precision_loss,
        reason = "a text has few lines, so the count is exact in f32"
    )]
    let lines = lines as f32;
    lines
}

/// The height of the head of `entry` (name and subtitle), measured with the "continued"
/// subtitle, the longest one.
#[must_use]
pub fn head_height(entry: &PersonEntry, metrics: &PeopleMetrics, measure: &dyn TextMeasure) -> f32 {
    let name = entry.label.name.to_uppercase();
    let subtitle = head_subtitle(true).unwrap_or_default();
    line_count(&name, metrics.body_width, &metrics.name, measure) * metrics.name_line_height
        + metrics.head_gap
        + line_count(subtitle, metrics.body_width, &metrics.subtitle, measure)
            * metrics.subtitle_line_height
        + metrics.head_padding_bottom
}

/// The height of one item of an entry.
#[must_use]
pub fn item_height(item: EntryItem<'_>, metrics: &PeopleMetrics, measure: &dyn TextMeasure) -> f32 {
    let height = match item {
        EntryItem::TalkLabel(label) => {
            metrics.talk_padding_top
                + line_count(
                    &label.to_uppercase(),
                    metrics.body_width,
                    &metrics.talk,
                    measure,
                ) * metrics.talk_line_height
        }
        EntryItem::Row { row, rows, .. } if row + 1 < rows => return metrics.line_height,
        EntryItem::Row { .. } => metrics.line_height + metrics.line_padding_bottom,
    };
    height + ITEM_SLACK
}

/// The height of the "continues" line under a part that goes on to the next page.
#[must_use]
pub fn tail_height(metrics: &PeopleMetrics) -> f32 {
    metrics.head_gap + metrics.subtitle_line_height
}

/// The blocks of `entries` for [`paginate`].
#[must_use]
pub fn people_blocks(
    entries: &[PersonEntry],
    metrics: &PeopleMetrics,
    measure: &dyn TextMeasure,
) -> Vec<Block> {
    entries
        .iter()
        .map(|entry| Block {
            head: head_height(entry, metrics, measure),
            min_height: metrics.mini_map_height,
            tail: tail_height(metrics),
            items: entry_items(entry, metrics, measure)
                .into_iter()
                .map(|item| BlockItem {
                    height: item_height(item, metrics, measure),
                    // A label stays with its line; a paragraph leaves no single row at the
                    // end or at the start of a page.
                    keep_with_next: match item {
                        EntryItem::TalkLabel(_) => true,
                        EntryItem::Row { row, rows, .. } => {
                            rows > 1 && (row == 0 || row + 2 == rows)
                        }
                    },
                })
                .collect(),
        })
        .collect()
}

/// The People pages of `entries` for a page content `page_height` px high. Each part shows
/// the entry head again; a part after a break has the [`head_subtitle`] "continued".
#[must_use]
pub fn page_people(
    entries: &[PersonEntry],
    metrics: &PeopleMetrics,
    measure: &dyn TextMeasure,
    page_height: f32,
) -> Vec<Vec<Part>> {
    paginate(
        &people_blocks(entries, metrics, measure),
        page_height - PAGE_SLACK,
        ENTRY_GAP,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A journal line in cell 44 of zone 1; tile 447 is "Bonifacio".
    fn line(sequence: u32, talk: u32, speaker: Speaker, text: &str) -> JournalEntry {
        JournalEntry {
            sequence,
            talk,
            zone: 1,
            map_cell: Some(44),
            speaker,
            name: match speaker {
                Speaker::Hero => Some("Indy".to_owned()),
                Speaker::Tile(447) => Some("Bonifacio".to_owned()),
                _ => None,
            },
            text: text.to_owned(),
            request: false,
            item: None,
        }
    }

    fn in_cell(mut line: JournalEntry, cell: Option<usize>, request: bool) -> JournalEntry {
        line.map_cell = cell;
        line.request = request;
        line
    }

    const BONIFACIO: Speaker = Speaker::Tile(447);

    #[test]
    fn lt_and_rt_go_round_the_sections_at_the_ends() {
        assert_eq!(Section::People.step(1), Section::Hints);
        assert_eq!(Section::Map.step(1), Section::People);
        assert_eq!(Section::People.step(-1), Section::Map);
        assert_eq!(Section::Hints.step(-1), Section::People);
    }

    #[test]
    fn speakers_with_a_name_keep_it_and_the_others_are_someone() {
        let label = |speaker| speaker_label(&line(0, 0, speaker, ""));
        assert_eq!(
            label(Speaker::Hero),
            SpeakerLabel {
                name: "Indy".to_owned(),
            }
        );
        assert_eq!(
            label(BONIFACIO),
            SpeakerLabel {
                name: "Bonifacio".to_owned(),
            }
        );
        assert_eq!(
            label(Speaker::Character(7)),
            SpeakerLabel {
                name: "Someone".to_owned(),
            }
        );
    }

    #[test]
    fn words_of_capitals_are_marked_also_short_and_with_accents() {
        let text = "Habla con JOSÉ y MARCUS, no con EL.";
        let runs: Vec<(&str, bool)> = text_runs(text)
            .into_iter()
            .map(|run| (&text[run.bytes], run.caps))
            .collect();
        assert_eq!(
            runs,
            [
                ("Habla con ", false),
                ("JOSÉ", true),
                (" y ", false),
                ("MARCUS", true),
                (", no con ", false),
                ("EL", true),
                (".", false),
            ]
        );
        assert_eq!(text_runs(""), Vec::new());
    }

    #[test]
    fn caps_runs_also_give_char_ranges() {
        let runs = text_runs("¡JOSÉ!");
        assert_eq!(runs[1].chars, 1..5);
        assert_eq!(runs[1].bytes, 2..7);
        assert_eq!(runs[2].chars, 5..6);
        assert!(text_runs("MARCUSito ABc").iter().all(|run| !run.caps));
    }

    /// The label and the line texts of a talk.
    type TalkSummary = (Option<String>, Vec<String>);

    fn summary(entries: &[PersonEntry]) -> Vec<(String, Vec<TalkSummary>)> {
        entries
            .iter()
            .map(|entry| {
                let talks = entry
                    .talks
                    .iter()
                    .map(|talk| {
                        let lines = talk.lines.iter().map(|line| line.text.clone()).collect();
                        (talk.label.clone(), lines)
                    })
                    .collect();
                (entry.label.name.clone(), talks)
            })
            .collect()
    }

    fn owned(texts: &[&str]) -> Vec<String> {
        texts.iter().map(|&text| text.to_owned()).collect()
    }

    #[test]
    fn people_entries_newest_first_next_talks_of_one_person_in_one_entry_talk_n_labels() {
        let lines = [
            line(0, 0, BONIFACIO, "¡Bienvenido!"),
            line(1, 0, BONIFACIO, "Habla conmigo de nuevo."),
            line(2, 1, BONIFACIO, "¿Has hablado con MARCUS?"),
            line(3, 2, Speaker::Hero, "Ah, mi casa..."),
            line(4, 3, Speaker::Character(9), "Hola."),
        ];
        assert_eq!(
            summary(&people_entries(&lines)),
            [
                ("Someone".to_owned(), vec![(None, owned(&["Hola."]))]),
                ("Indy".to_owned(), vec![(None, owned(&["Ah, mi casa..."]))]),
                (
                    "Bonifacio".to_owned(),
                    vec![
                        (
                            Some("Talk 2".to_owned()),
                            owned(&["¿Has hablado con MARCUS?"])
                        ),
                        (
                            Some("Talk 1".to_owned()),
                            owned(&["¡Bienvenido!", "Habla conmigo de nuevo."])
                        ),
                    ]
                ),
            ]
        );
    }

    #[test]
    fn a_talk_with_the_same_text_as_a_later_talk_of_the_person_is_not_shown() {
        let toll = "Paga peaje.";
        let lines = [
            line(0, 0, BONIFACIO, toll),
            line(1, 1, BONIFACIO, "Cuidado."),
            line(2, 2, BONIFACIO, toll),
            line(3, 3, Speaker::Hero, toll),
        ];
        assert_eq!(
            summary(&people_entries(&lines)),
            [
                ("Indy".to_owned(), vec![(None, owned(&[toll]))]),
                (
                    "Bonifacio".to_owned(),
                    vec![
                        (Some("Talk 2".to_owned()), owned(&[toll])),
                        (Some("Talk 1".to_owned()), owned(&["Cuidado."])),
                    ]
                ),
            ]
        );
    }

    #[test]
    fn the_talk_n_label_counts_the_talks_of_the_person_in_the_whole_journal() {
        let lines = [
            line(0, 0, BONIFACIO, "uno"),
            line(1, 1, Speaker::Hero, "yo"),
            line(2, 2, BONIFACIO, "dos"),
        ];
        let labels: Vec<(String, Option<String>)> = people_entries(&lines)
            .into_iter()
            .map(|entry| (entry.label.name, entry.talks[0].label.clone()))
            .collect();
        assert_eq!(
            labels,
            [
                ("Bonifacio".to_owned(), Some("Talk 2".to_owned())),
                ("Indy".to_owned(), None),
                ("Bonifacio".to_owned(), Some("Talk 1".to_owned())),
            ]
        );
    }

    #[test]
    fn one_talk_with_two_speakers_gives_one_entry_for_each_speaker() {
        let lines = [
            line(0, 0, BONIFACIO, "pregunta"),
            line(1, 0, Speaker::Hero, "respuesta"),
        ];
        let names: Vec<String> = people_entries(&lines)
            .into_iter()
            .map(|entry| entry.label.name)
            .collect();
        assert_eq!(names, ["Indy", "Bonifacio"]);
    }

    #[test]
    fn hint_requests_open_and_done_with_the_request_lines_and_the_later_answer() {
        let lines = [
            in_cell(
                line(0, 0, Speaker::Tile(500), "Necesito un AMULETO."),
                Some(12),
                true,
            ),
            in_cell(line(1, 0, Speaker::Tile(500), "Tráemelo."), Some(12), true),
            in_cell(
                line(2, 1, Speaker::Tile(600), "Busco un CRÁNEO."),
                Some(20),
                true,
            ),
            in_cell(
                line(3, 2, Speaker::Tile(500), "Puedes pasar."),
                Some(12),
                false,
            ),
        ];
        let requests = hint_requests(
            &lines,
            &[
                JournalRequest {
                    cell: 20,
                    entry: 2,
                    done: false,
                },
                JournalRequest {
                    cell: 12,
                    entry: 1,
                    done: true,
                },
            ],
        );
        let short = |requests: &[HintRequest]| -> Vec<(usize, Vec<String>, Vec<String>)> {
            requests
                .iter()
                .map(|request| (request.cell, request.ask.clone(), request.then.clone()))
                .collect()
        };
        assert_eq!(
            short(&requests.open),
            [(20, owned(&["Busco un CRÁNEO."]), Vec::new())]
        );
        assert_eq!(
            short(&requests.done),
            [(
                12,
                owned(&["Necesito un AMULETO.", "Tráemelo."]),
                owned(&["Puedes pasar."])
            )]
        );
    }

    #[test]
    fn hint_requests_skip_an_entry_that_the_journal_does_not_have() {
        let requests = hint_requests(
            &[],
            &[JournalRequest {
                cell: 1,
                entry: 5,
                done: false,
            }],
        );
        assert_eq!(requests, HintRequests::default());
    }

    #[test]
    fn places_cells_with_people_newest_first_without_the_hero() {
        let lines = [
            in_cell(line(0, 0, BONIFACIO, "a"), Some(44), false),
            in_cell(line(1, 1, Speaker::Tile(500), "b"), Some(12), false),
            in_cell(line(2, 2, Speaker::Hero, "c"), Some(30), false),
            in_cell(line(3, 3, Speaker::Character(9), "d"), Some(44), false),
            in_cell(line(4, 4, Speaker::Tile(1), "e"), None, false),
        ];
        let places: Vec<(usize, Vec<Speaker>)> = places_with_people(&lines)
            .into_iter()
            .map(|place| {
                (
                    place.cell,
                    place.people.iter().map(|person| person.key).collect(),
                )
            })
            .collect();
        assert_eq!(
            places,
            [
                (44, vec![Speaker::Character(9), BONIFACIO]),
                (12, vec![Speaker::Tile(500)]),
            ]
        );
    }

    fn block(head: f32, heights: &[f32], min_height: f32, keep: &[usize]) -> Block {
        Block {
            head,
            min_height,
            tail: 0.0,
            items: heights
                .iter()
                .enumerate()
                .map(|(index, &height)| BlockItem {
                    height,
                    keep_with_next: keep.contains(&index),
                })
                .collect(),
        }
    }

    fn part(block: usize, from: usize, to: usize, continued: bool) -> Part {
        Part {
            block,
            from,
            to,
            continued,
        }
    }

    #[test]
    fn paging_blocks_fill_a_page_then_go_on_to_the_next_page_with_the_head_again() {
        let pages = paginate(
            &[
                block(20.0, &[30.0, 30.0], 0.0, &[]),
                block(20.0, &[30.0, 30.0, 30.0], 0.0, &[]),
            ],
            150.0,
            10.0,
        );
        assert_eq!(
            pages,
            [
                vec![part(0, 0, 2, false), part(1, 0, 1, false)],
                vec![part(1, 1, 3, true)],
            ]
        );
    }

    #[test]
    fn paging_the_mini_map_height_counts_and_a_talk_n_label_stays_with_its_line() {
        let pages = paginate(
            &[
                block(20.0, &[10.0], 60.0, &[]),
                block(20.0, &[10.0, 30.0, 30.0], 60.0, &[0]),
            ],
            120.0,
            10.0,
        );
        assert_eq!(
            pages,
            [vec![part(0, 0, 1, false)], vec![part(1, 0, 3, false)]]
        );
    }

    #[test]
    fn paging_an_item_that_is_too_tall_goes_alone_on_its_page() {
        let pages = paginate(&[block(20.0, &[500.0, 10.0], 0.0, &[])], 100.0, 0.0);
        assert_eq!(
            pages,
            [vec![part(0, 0, 1, false)], vec![part(0, 1, 2, true)]]
        );
        assert_eq!(paginate(&[], 100.0, 0.0), Vec::<Vec<Part>>::new());
    }

    #[test]
    fn the_page_of_an_entry() {
        let entries = people_entries(&[line(0, 0, BONIFACIO, "a"), line(1, 1, Speaker::Hero, "b")]);
        let pages = [vec![part(0, 0, 1, false)], vec![part(1, 0, 1, false)]];
        assert_eq!(page_of_entry(&pages, &entries, BONIFACIO), Some(1));
        assert_eq!(page_of_entry(&pages, &entries, Speaker::Unknown), None);
    }

    /// Each letter is half the font size wide, twice that in bold.
    struct FixedWidth;

    impl TextMeasure for FixedWidth {
        fn width(&self, text: &str, style: &TextStyle) -> f32 {
            #[expect(
                clippy::cast_precision_loss,
                reason = "test strings are short, so the count is exact in f32"
            )]
            let letters = text.chars().count() as f32;
            let bold = if style.weight >= 700 { 2.0 } else { 1.0 };
            letters * style.size_px * 0.5 * bold * (1.0 + style.letter_spacing_em)
        }
    }

    fn style(weight: u16) -> TextStyle {
        TextStyle {
            family: FontFamily::Alegreya,
            weight,
            size_px: 10.0,
            letter_spacing_em: 0.0,
        }
    }

    /// A measure that collects texts (as `Ui::prepare_step`): the widths of the texts in
    /// `shaped` are real, the rest 0. Its wraps share the cache of the id 7.
    struct Collecting {
        shaped: std::cell::RefCell<Vec<String>>,
    }

    impl TextMeasure for Collecting {
        fn width(&self, text: &str, style: &TextStyle) -> f32 {
            self.shaped_width(text, style).unwrap_or(0.0)
        }

        fn shaped_width(&self, text: &str, style: &TextStyle) -> Option<f32> {
            self.shaped
                .borrow()
                .iter()
                .any(|shaped| shaped == text)
                .then(|| FixedWidth.width(text, style))
        }

        fn shaped_widths(
            &self,
            text: &str,
            ranges: &[Range<usize>],
            style: &TextStyle,
        ) -> Option<Vec<f32>> {
            self.shaped_width(text, style)?;
            Some(FixedWidth.widths(text, ranges, style))
        }

        fn real_widths(&self) -> bool {
            false
        }

        fn cache_id(&self) -> Option<u64> {
            Some(u64::MAX - 7)
        }
    }

    /// A measure that collects texts keeps a wrap only when each width was real: a wrap
    /// with widths of 0 would put all words on one line.
    #[test]
    fn a_wrap_with_widths_of_0_is_not_kept() {
        let text = "aaa bbb ccc";
        let measure = Collecting {
            shaped: std::cell::RefCell::new(vec![text.to_owned()]),
        };
        let wrap = || wrap_text(text, 50.0, &style(400), &style(400), &measure).len();
        assert_eq!(wrap(), 1, "no shape of the space: its width is 0");
        measure.shaped.borrow_mut().push(" ".to_owned());
        assert_eq!(wrap(), 2, "the wrap with widths of 0 was not kept");
        measure.shaped.borrow_mut().clear();
        assert_eq!(wrap(), 2, "the wrap with real widths was kept");
    }

    #[test]
    fn lines_break_at_spaces_by_the_measured_width() {
        let text = "aaa bbb  ccc";
        let lines: Vec<&str> = wrap_text(text, 40.0, &style(400), &style(700), &FixedWidth)
            .into_iter()
            .map(|range| &text[range])
            .collect();
        assert_eq!(lines, ["aaa bbb", "ccc"]);
        assert_eq!(
            wrap_text("  ", 40.0, &style(400), &style(700), &FixedWidth),
            Vec::new()
        );
        let long: Vec<&str> =
            wrap_text("abcdefghij k", 20.0, &style(400), &style(700), &FixedWidth)
                .into_iter()
                .map(|range| &"abcdefghij k"[range])
                .collect();
        assert_eq!(
            long,
            ["abcdefghij", "k"],
            "a long word goes alone on its line"
        );
    }

    #[test]
    fn a_line_end_of_the_text_starts_a_new_line() {
        let text = "aaa\r\n\r\nbbb ccc\nddd";
        let lines: Vec<&str> = wrap_text(text, 400.0, &style(400), &style(700), &FixedWidth)
            .into_iter()
            .map(|range| &text[range])
            .collect();
        assert_eq!(lines, ["aaa", "bbb ccc", "ddd"]);
    }

    #[test]
    fn words_of_capitals_are_measured_in_bold() {
        let regular = style(400);
        let wrap =
            |text: &str, caps: &TextStyle| wrap_text(text, 30.0, &regular, caps, &FixedWidth).len();
        assert_eq!(wrap("ab ABC", &regular), 1);
        assert_eq!(wrap("ab ABC", &style(700)), 2);
    }

    #[test]
    fn people_pages_are_measured_and_a_talk_label_stays_with_its_line() {
        let lines = [
            line(0, 0, BONIFACIO, "uno"),
            line(1, 1, Speaker::Hero, "yo"),
            line(2, 2, BONIFACIO, "dos tres cuatro cinco seis siete ocho"),
        ];
        let entries = people_entries(&lines);
        let metrics = PeopleMetrics::new(&PeopleSizes::paper(Form::Book), 84.0 + 18.0 + 100.0);
        assert!((metrics.body_width - 100.0).abs() < 1e-4);
        let blocks = people_blocks(&entries, &metrics, &FixedWidth);

        // Newest first: Bonifacio with "Talk 2" and one line that wraps to 4 lines in
        // 100 px: "dos tres", "cuatro", "cinco seis", "siete ocho" (9.5 px a letter).
        let first = &blocks[0];
        assert!(first.items[0].keep_with_next);
        let label = metrics.talk_padding_top + metrics.talk_line_height + 1.0;
        assert!((first.items[0].height - label).abs() < 1e-3);
        // The line is 4 rows: the pages can break between them.
        let four_lines = 4.0 * metrics.line_height + metrics.line_padding_bottom + 1.0;
        let rows: f32 = first.items[1..5].iter().map(|item| item.height).sum();
        assert_eq!(first.items.len(), 5);
        assert!((rows - four_lines).abs() < 1e-3);
        // "continued" at 6.5 px a letter: 1 line in 100 px.
        let head = metrics.name_line_height
            + metrics.head_gap
            + metrics.subtitle_line_height
            + metrics.head_padding_bottom;
        assert!((first.head - head).abs() < 1e-3);
        assert!((first.min_height - 101.0).abs() < 1e-4);

        // A page with room for the head and the label but not one row: the label goes
        // with the first 2 rows to the next part, never alone.
        let pages = page_people(&entries, &metrics, &FixedWidth, first.head + label + 20.0);
        assert_eq!(pages[0], [part(0, 0, 3, false)]);
        // A page with room for the head, the label, 2 rows and the "continues" line: the
        // line breaks after 2 rows, and the rest goes on the next page.
        let room = first.head + label + 2.0 * metrics.line_height + tail_height(&metrics);
        let pages = page_people(&entries, &metrics, &FixedWidth, room + 3.0);
        assert_eq!(pages[0], [part(0, 0, 3, false)]);
        assert_eq!(pages[1][0], part(0, 3, 5, true));
        for page in &pages {
            for part in page {
                let items = &blocks[part.block].items;
                assert!(
                    !items[part.to - 1].keep_with_next,
                    "{part:?} ends at a label"
                );
            }
        }
        assert_eq!(head_subtitle(true), Some("continued"));
        assert_eq!(head_subtitle(false), None);
    }
}
