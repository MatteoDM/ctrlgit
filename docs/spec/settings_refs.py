#!/usr/bin/env python3
"""Checks that every reference to a page of Settings in the documents names a page that exists.

A reference is `Settings → <page>` (or `Settings > <page>`); the pages are the titles of
`SettingsCategory::title` in `crates/ctrlgit-ui/src/settings/mod.rs`. A reference split over two lines is read
joined, the next line without its indentation and list mark: `Settings → Diff &` then `Blame` on the next line is
the old name all the same (the targeted review of 0.33, minor 20). `CHANGELOG.md` is history and is not read.

Prints each wrong reference as `file:line`, then `no problems` or how many; exits 1 when there is one.
"""

import re
import sys
from pathlib import Path

DOCUMENTS = ["docs/spec", "docs/USER_GUIDE.md", "README.md", "docs/ARCHITECTURE.md", "docs/DEVELOPMENT.md"]
SETTINGS = Path("crates/ctrlgit-ui/src/settings/mod.rs")
REFERENCE = re.compile(r"Settings\s*(?:→|>)\s+")
NEXT_LINE_START = re.compile(r"^\s*(?:[-*>]\s+|\|\s*)?")


def page_titles() -> list[str]:
    source = SETTINGS.read_text(encoding="utf-8")
    body = source[source.index("pub fn title(&self)"):]
    body = body[: body.index("\n    }\n")]
    return re.findall(r'=> "([^"]+)"', body)


def documents() -> list[Path]:
    found: list[Path] = []
    for name in DOCUMENTS:
        path = Path(name)
        found.extend(sorted(path.rglob("*.md")) if path.is_dir() else [path])
    return [path for path in found if path.exists()]


def main() -> int:
    titles = page_titles()
    pages = [re.compile(re.escape(title) + r"(?!\w)") for title in titles]
    problems = 0
    for path in documents():
        lines = path.read_text(encoding="utf-8").split("\n")
        for number, line in enumerate(lines):
            following = lines[number + 1] if number + 1 < len(lines) else ""
            joined = line + " " + NEXT_LINE_START.sub("", following)
            for match in REFERENCE.finditer(line + " "):
                rest = joined[match.end():].lstrip("*_`")
                if not any(page.match(rest) for page in pages):
                    print(f"SETTINGS PAGE not found: {path}:{number + 1}: Settings → {rest[:40]!r}")
                    problems += 1
    print("no problems" if problems == 0 else f"{problems} problems")
    return 0 if problems == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
