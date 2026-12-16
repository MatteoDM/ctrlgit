#!/usr/bin/env python3
"""Checks the documents for the user against the specification and the code (rule R2.9).

The README, the user guide and the release notes are derived documents: they promise only what a card or
`docs/spec/quality.md` says. Four checks:

- NUMBER: a number with a unit (KB, MB, GB, ms, milliseconds, s, seconds, minutes, hours, FPS, frames per second,
  %) in `README.md`, `docs/USER_GUIDE.md` or `packaging/release-notes.md`, code spans included, is either given by
  a measured row of `quality.md` that its paragraph, list item or table row cites (`QA16`: the row writes the same
  quantity, and its check is a test, a benchmark, a script or the Performance Report, not "no test" or "by hand"
  alone), or it is a behavior a card owns (a limit, a timeout, an interval, a zoom step the code sets): a card of
  `docs/spec/features/` writes the same quantity, and the sentence says nothing of speed or memory (QUALITY_WORDS).
  A number in ms, µs or FPS is always a measure, and always cites its row.
- CONFIG: every key of a ```json example of `config.json` in the README and the guide is a key of `AppConfig`
  (`crates/ctrlgit-core/src/config.rs`), and a plain value (a number, a boolean, a string) is the key's default
  where the default is a literal the script can read.
- SHORTCUT: every key combination with a modifier, in code or in prose (`Ctrl + P`, Alt+↑, `⇧⌘P`, `Shift + ↑ / ↓`),
  in the README and the guide is one
  the window has: a shortcut of `crates/ctrlgit-ui/src/keys.rs`, or a key of the *Keyboard Shortcuts* page
  (`crates/ctrlgit-ui/src/settings/shortcuts.rs`); and the README's table names every shortcut of `keys.rs`.
- COMMAND: every palette command cited by its title (`*Git: Push To…*`, `*Preferences: Keyboard Shortcuts*`) in
  the README, the guide and the release notes is a title of the command palette.

`--self-test` runs every check on the cases of SELF_TEST, each of which must be found; `check.sh` runs it first.
Prints each problem as `KIND: file:line: …`, then `no problems` or how many; exits 1 when there is one.
"""

import json
import os
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

NUMBER_DOCS = ["README.md", "docs/USER_GUIDE.md", "packaging/release-notes.md"]
KEY_DOCS = ["README.md", "docs/USER_GUIDE.md"]
COMMAND_DOCS = ["README.md", "docs/USER_GUIDE.md", "packaging/release-notes.md"]
QUALITY = Path("docs/spec/quality.md")
CONFIG = Path("crates/ctrlgit-core/src/config.rs")
KEYS = Path("crates/ctrlgit-ui/src/keys.rs")
SHORTCUTS_PAGE = Path("crates/ctrlgit-ui/src/settings/shortcuts.rs")
PALETTE_SOURCES = [Path("crates/ctrlgit-ui/src/modals/command_palette.rs"), Path("crates/ctrlgit-ui/src/labels.rs")]
SHORTCUT_TABLE = ("README.md", "## ⌨️ Interaction & Shortcuts Matrix")

# Key combinations the documents may write that are not in keys.rs nor on the Keyboard Shortcuts page, and why.
KEY_EXCEPTIONS = {
    # The guide's terminal drawer: ToggleTerminal is the key left of 1, which an Italian keyboard writes `\`.
    "Ctrl+\\": "ToggleTerminal on an Italian keyboard",
    # Keys of a text field, not of the window: the file editor outdents (`inspector/code_editor.rs`), the terminal
    # drawer pastes into its shell (`terminal/`).
    "Shift+Tab": "outdent in the file editor",
    "Ctrl+V": "paste in the terminal drawer",
}

CARDS = Path("docs/spec/features")
# Units that only a measure uses: a number in them always cites its QA row, even when a card writes it.
MEASURE_UNITS = {"ms", "µs", "FPS"}
UNIT_NAMES = {
    "kb": "KB", "mb": "MB", "gb": "GB", "tb": "TB", "kib": "KiB", "mib": "MiB", "gib": "GiB",
    "ms": "ms", "millisecond": "ms", "milliseconds": "ms", "µs": "µs", "microsecond": "µs", "microseconds": "µs",
    "fps": "FPS", "frames per second": "FPS", "s": "s", "sec": "s", "secs": "s", "second": "s", "seconds": "s",
    "minute": "min", "minutes": "min", "min": "min", "mins": "min", "hour": "h", "hours": "h", "%": "%",
}
# A number, then its unit: a word unit after an optional space; `s` alone only after a space ("3 s", never "1990s").
NUMBER = re.compile(
    r"(?<![\w.,])(\d+(?:[.,]\d+)*(?:[ \u00a0\u202f]\d{3})*)"
    r"(?:\s?(KB|MB|GB|TB|KiB|MiB|GiB|ms|µs|FPS|fps|frames per second|milliseconds?|microseconds?|secs?|seconds?"
    r"|minutes?|mins?|hours?)(?!\w)|[ \u00a0\u202f](s)(?!\w)|\s?(%))"
)
# Words that make a sentence about speed or memory: there a size or a time is a measure, whatever a card says.
QUALITY_WORDS = re.compile(
    r"\b(?:RAM|memory|heap|footprint|startup|start-up|starts? (?:up|in)|launch(?:es)?|boots?|fast(?:er|est)?|"
    r"quick(?:ly|er)?|instant(?:ly)?|smooth(?:ly)?|latency|lag|lightweight|performance|opens? (?:\w+ ){0,6}in|"
    r"loads? (?:\w+ ){0,6}in)\b",
    re.I,
)
QA_CITE = re.compile(r"\bQA(\d+)\b")
BLOCK_START = re.compile(r"^\s*(?:[-*+]\s|\d+\.\s|\|)")
COMBO = re.compile(r"^(?:(?:Ctrl|Alt|Shift|Cmd)\+)+[^+\s]+$|^(?:(?:Ctrl|Alt|Shift|Cmd)\+)+\+$", re.I)
# A key combination written in prose: a modifier, `+`, and a key (a word, an arrow, a sign).
PROSE_COMBO = re.compile(
    r"(?<![\w`])((?:(?:Ctrl|Alt|Shift|Cmd)\s*\+\s*)+(?:[A-Za-z0-9]+\b|[↑↓←→,=+\-`\\])"
    r"(?:\s*/\s*(?:[A-Za-z0-9]+\b|[↑↓←→]))?)",
    re.I,
)
MAC_SYMBOLS = "⌃⌥⇧⌘"
ARROWS = {"↑": "Up", "↓": "Down", "←": "Left", "→": "Right"}
CATEGORIES = ["Git LFS", "Git", "Bisect", "File", "Repository", "Edit", "View", "Tabs", "Preferences", "Help", "AI"]
COMMAND_CITE = re.compile(r"(?<![*\w])\*{1,2}((?:" + "|".join(re.escape(c) for c in CATEGORIES) + r"): [^*]+?)\*{1,2}(?![*\w])")


# --- documents -----------------------------------------------------------------------------------------------


def prose_lines(text: str) -> list[tuple[int, str]]:
    """The lines outside fenced code blocks, with their numbers (from 1)."""
    lines, fenced = [], False
    for number, line in enumerate(text.split("\n"), 1):
        if line.lstrip().startswith("```"):
            fenced = not fenced
            continue
        if not fenced:
            lines.append((number, line))
    return lines


def blocks(text: str) -> list[tuple[int, str]]:
    """Paragraphs, list items and table rows, each with the number of its first line, joined by spaces."""
    found: list[tuple[int, list[str]]] = []
    previous = None
    for number, line in prose_lines(text):
        if not line.strip():
            previous = None
            continue
        if previous is None or BLOCK_START.match(line) or previous != number - 1:
            found.append((number, [line.strip()]))
        else:
            found[-1][1].append(line.strip())
        previous = number
    return [(number, " ".join(parts)) for number, parts in found]


def without_code(text: str) -> str:
    """The text with its inline code spans blanked, keeping the positions."""
    return re.sub(r"(`+)(.+?)\1", lambda m: " " * len(m.group(0)), text)


def code_spans(text: str) -> list[str]:
    return [m.group(2).strip() for m in re.finditer(r"(`+)(.+?)\1", text)]


# --- NUMBER ----------------------------------------------------------------------------------------------------


def measured_rows(quality: str) -> dict[int, tuple[bool, set[tuple[str, str]]]]:
    """Every QA row of quality.md: whether its check measures it, and the quantities the row writes.

    A row is measured when its check names a test, a benchmark, a script or the Performance Report; "no test" and
    "by hand" alone are not ("Performance Report; no test" is measured, by the report)."""
    rows = {}
    for line in quality.split("\n"):
        match = re.match(r"\|\s*QA(\d+)\s*\|", line)
        if match:
            check = line.rstrip().rstrip("|").split("|")[-1].strip().lower()
            check = re.sub(r"no test[^;,]*", "", check)
            measured = bool(re.search(r"\btests?\b|benchmark|performance report|scripts/|`", check))
            rows[int(match.group(1))] = (measured, {quantity(hit) for hit in NUMBER.finditer(line)})
    return rows


def quantity(hit: re.Match) -> tuple[str, str]:
    """A number with its unit, written one way: `120 seconds` and `120 s` are ("120", "s"); `1,5` is 1.5 and
    `50,000` is 50000."""
    value = re.sub(r"[\s\u00a0\u202f]", "", hit.group(1))
    value = re.sub(r",(?=\d{3}(?:\D|$))", "", value).replace(",", ".")
    unit = next(group for group in hit.groups()[1:] if group)
    return value, UNIT_NAMES.get(unit.lower(), unit)


def without_links(text: str) -> str:
    """The text with the targets of its links blanked: `](…%20…)` is a URL, not a number."""
    return re.sub(r"\]\([^)]*\)", lambda m: " " * len(m.group(0)), text)


def sentence(text: str, at: int) -> str:
    """The sentence of `text` around position `at`: from the last full stop, semicolon or colon before it."""
    start = max(text.rfind(mark, 0, at) for mark in (". ", "; ", ": ", "? ", "! "))
    ends = [text.find(mark, at) for mark in (". ", "; ", "? ", "! ")]
    end = min([e for e in ends if e >= 0], default=len(text))
    return text[start + 1 : end]


def check_numbers(documents: dict[str, str], quality: str, cards: str) -> list[str]:
    rows = measured_rows(quality)
    owned = {quantity(hit) for hit in NUMBER.finditer(cards)}
    problems = []
    for name, text in documents.items():
        for number, block in blocks(text):
            cited = [int(n) for n in QA_CITE.findall(block)]
            given = set()
            for qa in cited:
                if qa not in rows:
                    problems.append(f"NUMBER: {name}:{number}: QA{qa} is not a row of quality.md")
                elif not rows[qa][0]:
                    problems.append(f"NUMBER: {name}:{number}: QA{qa} is not measured (no test, benchmark or report)")
                else:
                    given |= rows[qa][1]
            prose = without_links(block)
            for hit in NUMBER.finditer(prose):
                # The names of settings and choices are in italics (*Quick*, *Scroll Speed*): not claims.
                about_quality = QUALITY_WORDS.search(re.sub(r"(?<!\*)\*[^*]+\*(?!\*)", "", sentence(prose, hit.start())))
                value, unit = quantity(hit)
                if (value, unit) in given:
                    continue
                if cited:
                    why = f"not given by {', '.join(f'QA{qa}' for qa in cited)}"
                elif unit in MEASURE_UNITS:
                    why = "a measure cites its QA row"
                elif about_quality:
                    why = f"about {about_quality.group(0)!r}: a measure cites its QA row"
                elif (value, unit) in owned:
                    continue
                else:
                    why = "no QA row cited, no card writes it"
                problems.append(
                    f"NUMBER: {name}:{number}: {hit.group(0)!r} ({why}): "
                    f"{block[max(0, hit.start() - 50):hit.end() + 20]!r}"
                )
    return problems


# --- CONFIG ----------------------------------------------------------------------------------------------------


def config_keys(config: str) -> dict[str, list[object]]:
    """Each `ctrlgit.*` key of AppConfig and the defaults the script can read: the serde default (a key missing
    from the file) and the value of `impl Default for AppConfig` (a new installation), when they are literals."""
    functions = {}
    for match in re.finditer(r"fn (\w+)\(\) -> [\w:<>]+ \{\s*(.+?)\s*\}\n", config, re.S):
        functions[match.group(1)] = match.group(2)
    start = config.find("impl Default for AppConfig")
    new_installation = dict(re.findall(r"^\s+(\w+): (\w+)\(\),$", config[start:config.find("\n}\n", start)], re.M))
    keys: dict[str, list[object]] = {}
    field = re.compile(
        r"#\[serde\(([^\]]*?rename = \"(ctrlgit\.[^\"]+)\"[^\]]*?)\)\]\s*(?:///[^\n]*\n\s*|#\[[^\n]*\n\s*)*"
        r"pub (\w+): ([^,\n]+),"
    )
    for match in field.finditer(config):
        attributes, key, name, kind = match.group(1), match.group(2), match.group(3), match.group(4).strip()
        default = re.search(r'default = "(\w+)"', attributes)
        if default:
            values = [literal(functions.get(default.group(1), ""))]
        elif re.search(r"\bdefault\b", attributes):
            values = [{"bool": False, "String": ""}.get(kind, 0.0 if re.fullmatch(r"[uif](8|16|32|64|size)", kind) else ...)]
        else:
            values = [...]
        if name in new_installation:
            values.append(literal(functions.get(new_installation[name], "")))
        keys[key] = values
    return keys


def literal(body: str) -> object:
    body = body.strip()
    if body in ("true", "false"):
        return body == "true"
    if re.fullmatch(r"-?\d[\d_]*(\.\d+)?", body):
        return float(body.replace("_", ""))
    match = re.fullmatch(r'"([^"\\]*)"\.(?:into|to_string|to_owned)\(\)|String::from\("([^"\\]*)"\)', body)
    if match:
        return match.group(1) if match.group(1) is not None else match.group(2)
    return ...


def same(value: object, default: object) -> bool:
    """A value of the example against a default: a number against a number, a boolean against a boolean."""
    if isinstance(value, bool) or isinstance(default, bool):
        return isinstance(value, bool) and isinstance(default, bool) and value == default
    if isinstance(value, (int, float)) and isinstance(default, float):
        return float(value) == default
    return type(value) is type(default) and value == default


def check_config(documents: dict[str, str], config: str) -> list[str]:
    keys = config_keys(config)
    problems = []
    for name, text in documents.items():
        for match in re.finditer(r"```json\n(.*?)```", text, re.S):
            line = text[: match.start()].count("\n") + 2
            try:
                example = json.loads(match.group(1))
            except json.JSONDecodeError as error:
                problems.append(f"CONFIG: {name}:{line}: the example is not JSON: {error}")
                continue
            if not isinstance(example, dict):
                continue
            for key, value in example.items():
                if not key.startswith("ctrlgit."):
                    continue
                if key not in keys:
                    problems.append(f"CONFIG: {name}:{line}: {key} is not a key of AppConfig")
                    continue
                defaults = keys[key]
                if ... in defaults or isinstance(value, (dict, list)) or value is None:
                    continue
                if not any(same(value, default) for default in defaults):
                    shown = " or ".join(repr(default) for default in defaults)
                    problems.append(f"CONFIG: {name}:{line}: {key} is {value!r} in the example, its default is {shown}")
    return problems


# --- SHORTCUT --------------------------------------------------------------------------------------------------


def window_shortcuts(keys: str) -> dict[str, tuple[str, str]]:
    """Each shortcut of keys.rs: its name on Windows and Linux, and on macOS."""
    body = keys[keys.index("fn parts(self)"):]
    body = body[: body.index("\n    }\n")]
    found = {}
    for name, modifiers, key in re.findall(r"Shortcut::(\w+) => \(&\[([^\]]*)\], \"([^\"]+)\"\)", body):
        mods = [m.strip() for m in modifiers.split(",") if m.strip()]
        parts = []
        for modifier, label in [("Control", "Ctrl"), ("Command", "Ctrl"), ("Shift", "Shift"), ("Alt", "Alt")]:
            if modifier in mods and label not in parts:
                parts.append(label)
        mac = "".join(s for m, s in [("Control", "⌃"), ("Alt", "⌥"), ("Shift", "⇧"), ("Command", "⌘")] if m in mods)
        mac += {"Left": "←", "Up": "↑", "Down": "↓", "Enter": "↩", "Tab": "⇥", "Delete": "⌫"}.get(key, key)
        found[name] = ("+".join(parts + [key]), mac)
    return found


def page_combos(page: str) -> set[str]:
    """The key combinations the Keyboard Shortcuts page writes as free text (`Shift + ↑ / ↓`, `Ctrl + Click`)."""
    combos = set()
    for text in re.findall(r'Keys::Text\("([^"]+)"\)', page):
        for part in text.split("·"):
            match = re.match(r"\s*((?:(?:Ctrl|Alt|Shift)\s*\+\s*)+)(.+)", part)
            if match:
                prefix = re.sub(r"\s", "", match.group(1))
                for key in match.group(2).split("/"):
                    combos.add(normalize(prefix + key.strip())[0])
    return combos


def normalize(span: str) -> list[str]:
    """The key combinations a span names, one way: `Ctrl + ↑ / ↓` is ["Ctrl+Up", "Ctrl+Down"], `⌘ + K` is "⌘K"."""
    text = span.strip()
    if any(symbol in text for symbol in MAC_SYMBOLS):
        return [re.sub(r"[\s+]", "", text[:-1]) + text[-1] if text.endswith("+") else re.sub(r"[\s+]", "", text)]
    text = re.sub(r"\s*\+\s*", "+", text)
    for arrow, name in ARROWS.items():
        text = text.replace(arrow, name)
    match = re.fullmatch(r"((?:(?:Ctrl|Alt|Shift|Cmd)\+)+)(\S+?)(?:\s*/\s*(\S+))?", text, re.I)
    if match and match.group(3) and match.group(2) != "+":
        return [match.group(1) + match.group(2), match.group(1) + match.group(3)]
    return [text]


def check_shortcuts(documents: dict[str, str], keys: str, page: str, table=SHORTCUT_TABLE) -> list[str]:
    shortcuts = window_shortcuts(keys)
    known = {combo for label, _ in shortcuts.values() for combo in normalize(label)}
    known |= page_combos(page) | set(KEY_EXCEPTIONS)
    known = {combo.casefold() for combo in known}
    mac = {m for _, m in shortcuts.values()}
    problems = []
    for name, text in documents.items():
        for number, line in prose_lines(text):
            spans = code_spans(line) + [m.group(1) for m in PROSE_COMBO.finditer(without_code(line))]
            for span in spans:
                if any(s in span for s in MAC_SYMBOLS) and len(re.sub(r"[\s+]", "", span)) <= 5:
                    combo = normalize(span)[0]
                    if all(s in MAC_SYMBOLS for s in combo):
                        continue  # a modifier named alone: "on macOS `Ctrl` is `⌘`"
                    if combo not in mac:
                        problems.append(f"SHORTCUT: {name}:{number}: `{span}` is not a shortcut of keys.rs (macOS)")
                    continue
                for combo in normalize(span):
                    if COMBO.match(combo) and combo.casefold() not in known:
                        problems.append(f"SHORTCUT: {name}:{number}: `{span}` is not a shortcut of the window")
    doc, heading = table
    if doc in documents:
        text = documents[doc]
        if heading not in text:
            problems.append(f"SHORTCUT: {doc}: the shortcut table {heading!r} is gone")
        else:
            section = text[text.index(heading):]
            section = section[: section.find("\n## ", 1) if "\n## " in section[1:] else len(section)]
            written = {combo.casefold() for span in code_spans(section) for combo in normalize(span)}
            for shortcut, (label, _) in shortcuts.items():
                if normalize(label)[0].casefold() not in written:
                    problems.append(f"SHORTCUT: {doc}: the table does not list {shortcut} (`{label}`)")
    return problems


# --- COMMAND ---------------------------------------------------------------------------------------------------


def palette_titles(sources: list[str]) -> set[str]:
    prefix = "|".join(re.escape(c) for c in CATEGORIES)
    titles = set()
    for source in sources:
        titles.update(re.findall(r'"((?:' + prefix + r'): [^"\\]+)"', source))
        # The titles of an operation in progress, `format!("Git: Continue {operation}")`, with each operation of
        # `title_in` (`Some("rebase") => "Rebase"`).
        start = source.find("let operation = match")
        operations = re.findall(r'=> "([^"]+)",', source[start:source.find("};", start)]) if start >= 0 else []
        for title in re.findall(r'format!\("((?:' + prefix + r'): [^"\\]*\{operation\}[^"\\]*)"', source):
            titles.update(title.replace("{operation}", operation) for operation in operations)
    # A title may end with what the command runs or does, in brackets: the documents cite it without them.
    titles |= {re.sub(r" \([^()]*\)$", "", title) for title in titles}
    return {title.replace("...", "…") for title in titles}


def check_commands(documents: dict[str, str], sources: list[str]) -> list[str]:
    titles = palette_titles(sources)
    problems = []
    for name, text in documents.items():
        for number, line in prose_lines(text):
            for match in COMMAND_CITE.finditer(without_code(line)):
                title = match.group(1).strip().replace("...", "…")
                if title not in titles:
                    problems.append(f"COMMAND: {name}:{number}: *{title}* is not a title of the command palette")
    return problems


# --- running ---------------------------------------------------------------------------------------------------


MISSING: list[str] = []


def read(path) -> str:
    """A file of the repository; one that is gone is a problem, not an empty document."""
    path = Path(path)
    if not path.exists():
        MISSING.append(f"MISSING: {path} is gone: move its name in user_docs.py")
        return ""
    return path.read_text(encoding="utf-8")


def run_all() -> list[str]:
    os.chdir(ROOT)
    MISSING.clear()
    numbers = {name: read(name) for name in NUMBER_DOCS}
    cards = "\n".join(read(card) for card in sorted(CARDS.glob("*.md")))
    problems = check_numbers(numbers, read(QUALITY), cards)
    problems += check_config({name: read(name) for name in KEY_DOCS}, read(CONFIG))
    problems += check_shortcuts({name: read(name) for name in KEY_DOCS}, read(KEYS), read(SHORTCUTS_PAGE))
    problems += check_commands({name: read(name) for name in COMMAND_DOCS}, [read(p) for p in PALETTE_SOURCES])
    return sorted(set(MISSING)) + problems


# Each case is a document that breaks one check, and the words its problem must contain.
SELF_TEST_QUALITY = (
    "| QA16 | open | drawn | ≤ 3 s; measured 0.3 s | Performance Report; no test |\n"
    "| QA60 | suite | fast | 1–2 min | no test |\n"
    "| QA65 | scale | fits | live checks | by hand; no test |\n"
)
SELF_TEST_CONFIG = (
    '    #[serde(rename = "ctrlgit.ui.zoomFactor", default = "default_zoom")]\n    pub zoom: f32,\n'
    '    #[serde(rename = "ctrlgit.graph.timeFormat", default = "default_time")]\n    pub time_format: String,\n'
    '    #[serde(rename = "ctrlgit.blame.enabled", default = "default_true")]\n    pub blame: bool,\n'
    "fn default_zoom() -> f32 {\n    1.0\n}\n"
    'fn default_time() -> String {\n    "none".to_string()\n}\n'
    "fn new_time() -> String {\n    \"24h\".to_string()\n}\n"
    "fn default_true() -> bool {\n    true\n}\n"
    "impl Default for AppConfig {\n    fn default() -> Self {\n        Self {\n            time_format: new_time(),\n"
    "        }\n    }\n}\n"
)
SELF_TEST_KEYS = (
    "    fn parts(self) -> (&'static [Modifier], &'static str) {\n        match self {\n"
    '            Shortcut::CommandPalette => (&[Shift, Command], "P"),\n'
    '            Shortcut::PreviousFile => (&[Alt], "Up"),\n        }\n    }\n'
)
SELF_TEST_PAGE = 'keys: Keys::Text("Ctrl + Click"),\nkeys: Keys::Text("Shift + ↑ / ↓  ·  Enter"),'
SELF_TEST_PALETTE = [
    '"Git: Push To…" "Git: Prune Worktrees (forget worktrees whose folder was deleted)" "Preferences: Keyboard Shortcuts"',
    'let operation = match x { Some("rebase") => "Rebase", Some("merge") => "Merge", };\n'
    'format!("Git: Continue {operation}")',
]


def self_test() -> list[str]:
    cards = "A CLI has 120 s to answer. Lists of 60 FPS. Up to 64 MB a file, 1 MB in all, every 5 seconds. Zoom 10%."

    def numbers(doc):
        return check_numbers({"README.md": doc}, SELF_TEST_QUALITY, cards)

    def config(example):
        return check_config({"README.md": "```json\n" + example + "\n```\n"}, SELF_TEST_CONFIG)

    def shortcuts(doc):
        table = "## T\n\n| a | `Ctrl + Shift + P` | `Alt + ↑` |\n"
        return check_shortcuts({"README.md": table + doc}, SELF_TEST_KEYS, SELF_TEST_PAGE, ("README.md", "## T"))

    def commands(doc):
        return check_commands({"README.md": doc}, SELF_TEST_PALETTE)

    cases = [
        ("a number with no QA row", numbers("Starts instantly, < 60 MB RAM."), "'60 MB' ("),
        ("a number a card writes, about memory", numbers("Uses < 64 MB RAM."), "about 'RAM'"),
        ("a time a card writes, about starting", numbers("Starts in 5 seconds."), "about 'Starts in'"),
        ("a time a card writes, about opening", numbers("Opens a repository of a million commits in 5 seconds."), "about 'Opens a"),
        ("a number a cited row does not give", numbers("Under 60 MB (QA16)."), "not given by QA16"),
        ("a QA row that does not exist", numbers("Opens in 0.3 s (QA99)."), "QA99 is not a row"),
        ("a QA row with no measure", numbers("The suite takes 2 min (QA60)."), "QA60 is not measured"),
        ("a QA row checked by hand", numbers("It fits at 125 % (QA65)."), "QA65 is not measured"),
        ("a limit no card writes", numbers("It has 90 seconds to answer."), "'90 seconds' (no QA row cited"),
        ("a measure a card writes", numbers("Lists draw at 60 FPS."), "'60 FPS' (a measure cites its QA row"),
        ("a measure in words", numbers("A click answers in 300 milliseconds."), "'300 milliseconds' (a measure"),
        ("a measure in frames per second", numbers("It scrolls at 60 frames per second."), "(a measure"),
        ("a measure in code", numbers("It uses `< 60 MB`."), "'60 MB' ("),
        ("a decimal comma", numbers("It waits 1,5 s."), "'1,5 s' (no QA row cited"),
        ("a percentage no card writes", numbers("Stashing costs 15% more."), "'15%' (no QA row cited"),
        ("a key AppConfig lacks", config('{"ctrlgit.ui.zoom": 1.0}'), "ctrlgit.ui.zoom is not a key"),
        ("a default that differs", config('{"ctrlgit.ui.zoomFactor": 1.5}'), "its default is 1.0"),
        ("a default of another type", config('{"ctrlgit.blame.enabled": 1}'), "its default is True"),
        ("a shortcut the window lacks", shortcuts("Press `Ctrl + K`."), "`Ctrl + K` is not a shortcut"),
        ("a shortcut in prose", shortcuts("Press Ctrl+K to go."), "`Ctrl+K` is not a shortcut"),
        ("a shortcut in lowercase", shortcuts("Press `ctrl+k`."), "`ctrl+k` is not a shortcut"),
        ("a shortcut and its alternative", shortcuts("Press `Alt + ↑ / ←`."), "`Alt + ↑ / ←` is not a shortcut"),
        ("a macOS shortcut the window lacks", shortcuts("Press `⇧⌘K`."), "`⇧⌘K` is not a shortcut"),
        ("a spaced macOS shortcut", shortcuts("Press `⌘ + K`."), "`⌘ + K` is not a shortcut"),
        ("a shortcut the README table leaves out", check_shortcuts({"README.md": "## T\n\n| a | `Alt + ↑` |\n"}, SELF_TEST_KEYS, SELF_TEST_PAGE, ("README.md", "## T")), "does not list CommandPalette"),
        ("a command the palette lacks", commands("Run *Git: Push Everywhere* now."), "*Git: Push Everywhere* is not a title"),
        ("an operation the palette lacks", commands("Run *Git: Continue Bisect*."), "*Git: Continue Bisect* is not a title"),
    ]
    clean = [
        ("a number its QA row gives", numbers("Opens in 0.3 s ([QA16](docs/spec/quality.md)).")),
        ("a limit a card writes", numbers("It has 120 seconds to answer.")),
        ("a limit a card writes, beside a setting's name", numbers("Every 5 seconds (*Scroll Speed*, *Quick*).")),
        ("a decade, a plural, a URL", numbers("In the 1990s, 100s of branches; ![b](https://x/rust-2024%20edition).")),
        ("a known key and default", config('{"ctrlgit.ui.zoomFactor": 1.0, "ctrlgit.blame.enabled": true}')),
        ("a new installation's default", config('{"ctrlgit.graph.timeFormat": "24h"}')),
        ("known shortcuts", shortcuts("Press `Ctrl+Shift+P`, `⇧⌘P`, `Ctrl + Click`, `Alt+↑`, Ctrl+Shift+P or `Shift + ↓`.")),
        ("a key exception", shortcuts("On an Italian keyboard, `Ctrl + \\`.")),
        ("known commands", commands("Run *Git: Push To...*, *Git: Prune Worktrees*, *Git: Continue Merge* or **Preferences: Keyboard Shortcuts**.")),
    ]
    failures = []
    for label, problems, expected in cases:
        if not any(expected in problem for problem in problems):
            failures.append(f"SELF-TEST: {label} is not found (expected {expected!r}, got {problems})")
    for label, problems in clean:
        if problems:
            failures.append(f"SELF-TEST: {label} is reported: {problems}")
    return failures


def main() -> int:
    problems = self_test()
    if "--self-test" not in sys.argv:
        problems += run_all()
    for problem in problems:
        print(problem)
    print("no problems" if not problems else f"{len(problems)} problems")
    return 0 if not problems else 1


if __name__ == "__main__":
    sys.exit(main())
