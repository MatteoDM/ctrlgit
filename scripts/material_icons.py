#!/usr/bin/env python3
"""Copies the file and folder icons CtrlGit uses from Material Icon Theme and writes their lookup table.

Usage: python3 -I scripts/material_icons.py <unpacked npm package>

The package is `material-icon-theme` from npm (MIT, github.com/material-extensions/vscode-material-icon-theme):

    curl -sSLO https://registry.npmjs.org/material-icon-theme/-/material-icon-theme-<version>.tgz
    mkdir pkg && tar -xzf material-icon-theme-<version>.tgz -C pkg      # then pass pkg/package

Only the icons listed below are copied, to crates/ctrlgit-ui/assets/material-icons/ (with the license),
and only the theme's own mappings to those icons go into crates/ctrlgit-ui/src/file_icons/table.rs:
file names, file extensions (without the dot, longest first when matched) and folder names, all in
lower case. An icon with a `_light` variant gets it in the light themes, as the theme's `light` section
says. Run it again after changing the lists or the version, and commit what it writes.
"""

import json
import os
import re
import shutil
import sys

# Icons for files: languages, data and documents, then the tools whose files most repositories have.
FILE_ICONS = """
file document
rust python javascript typescript typescript-def react react_ts json markdown toml yaml xml html css sass
less c h cpp hpp csharp go go-mod java javaclass jar kotlin swift ruby php lua dart scala haskell elixir
erlang clojure r julia perl powershell console vue svelte angular angular-component objective-c
objective-cpp fsharp ocaml zig nim groovy gradle assembly cuda lisp elm coffee crystal d fortran matlab
solidity vlang webassembly graphql proto database shader latex tex jupyter razor visualstudio vim nix
terraform hcl docker kubernetes helm nginx prisma cucumber astro
pdf word powerpoint table image svg font audio video zip lock log key certificate settings tune diff http
email 3d exe dll lib
git github-actions-workflow gitlab editorconfig eslint prettier babel webpack vite vitest jest tsconfig
nodejs npm yarn pnpm bun deno makefile cmake maven readme license changelog contributing conduct authors
todo codeowners renovate travis jenkins vercel netlify tailwindcss heroku vagrant gulp grunt robots favicon
pre-commit poetry uv python-misc gemfile just taskfile meson bazel scons husky commitlint stylelint postcss
browserlist dependabot codecov azure-pipelines firebase swc rollup esbuild turborepo nx lerna storybook
cypress playwright mocha nodemon biome android xaml vscode next nuxt tauri unity godot blender instructions
claude copilot
""".split()

# Folder types: each comes closed and open (`<name>-open`), plus the generic folder.
FOLDER_ICONS = """
folder
folder-src folder-lib folder-test folder-docs folder-github folder-gitlab folder-node folder-target
folder-dist folder-resource folder-images folder-public folder-scripts folder-config folder-vscode
folder-intellij folder-examples folder-tools folder-packages folder-app folder-components folder-css
folder-font folder-i18n folder-api folder-server folder-client folder-include folder-benchmark folder-mock
folder-rust folder-container folder-docker folder-ci folder-template folder-views folder-utils
folder-helper folder-hook folder-migrations folder-database folder-class folder-controller folder-routes
folder-store folder-typescript folder-git folder-husky folder-claude folder-android folder-ios folder-log
folder-temp folder-coverage folder-plugin folder-core folder-ui folder-theme folder-audio folder-video
folder-private folder-secure folder-keys folder-debug folder-environment folder-python folder-go
folder-java folder-javascript folder-kubernetes folder-terraform folder-markdown folder-content
folder-layout folder-shared folder-interface folder-tasks folder-admin folder-download folder-upload
folder-sass folder-json folder-svg folder-archive folder-backup folder-proto folder-generator
folder-sandbox folder-command folder-src-tauri folder-next folder-storybook
""".split()

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ASSETS = os.path.join(ROOT, "crates", "ctrlgit-ui", "assets", "material-icons")
TABLE = os.path.join(ROOT, "crates", "ctrlgit-ui", "src", "file_icons", "table.rs")


def usable_key(key):
    # Names are matched without the folders and in ASCII lower case, so a key with a `/` or a
    # non-ASCII letter could never match.
    return key.isascii() and "/" not in key and key != ""


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    pkg = sys.argv[1]
    manifest = json.load(open(os.path.join(pkg, "dist", "material-icons.json"), encoding="utf-8"))
    version = json.load(open(os.path.join(pkg, "package.json"), encoding="utf-8"))["version"]
    defs = manifest["iconDefinitions"]

    names = list(FILE_ICONS)
    for folder in FOLDER_ICONS:
        names += [folder, folder + "-open"]
    # The light variants the theme uses (`light` section), for the icons chosen.
    for name in list(names):
        if name + "_light" in defs:
            names.append(name + "_light")
    missing = [n for n in names if n not in defs]
    if missing:
        sys.exit(f"not in the theme: {missing}")
    if len(set(names)) != len(names):
        sys.exit("an icon is listed twice")
    index = {name: i for i, name in enumerate(names)}

    # The light section must be "the same icon, `_light`": that is the rule the table encodes.
    for section, entries in manifest["light"].items():
        dark = manifest.get(section, {})
        for key, icon in entries.items():
            if key in dark and dark[key] in index and icon != dark[key] + "_light":
                sys.exit(f"light {section}[{key}] = {icon}, not {dark[key]}_light")

    def mapping(section, closed_only=False):
        out = {}
        for key, icon in manifest[section].items():
            if not usable_key(key) or icon not in index:
                continue
            out.setdefault(key.lower(), icon)
        return out

    file_names = mapping("fileNames")
    file_exts = mapping("fileExtensions")
    folders = mapping("folderNames")
    folders_open = mapping("folderNamesExpanded")
    for name, icon in folders.items():
        if folders_open.get(name) != icon + "-open":
            sys.exit(f"folder {name}: open icon {folders_open.get(name)} is not {icon}-open")

    shutil.rmtree(ASSETS, ignore_errors=True)
    os.makedirs(ASSETS)
    total = 0
    for name in names:
        src = os.path.normpath(os.path.join(pkg, "dist", defs[name]["iconPath"]))
        data = open(src, "rb").read()
        # Shapes only: no picture, script or reference outside the file (`href="#id"` is fine).
        if b"<image" in data or b"<script" in data or re.search(rb'href="[^#]', data):
            sys.exit(f"{name}: an SVG with an image, a script or an outside reference")
        total += len(data)
        open(os.path.join(ASSETS, name + ".svg"), "wb").write(data)
    shutil.copy(os.path.join(pkg, "LICENSE"), os.path.join(ASSETS, "LICENSE"))

    def rust_str(s):
        return json.dumps(s)

    lines = [
        f"// Written by scripts/material_icons.py from material-icon-theme {version} (MIT). Do not edit.",
        "",
        "/// The icons, in the order of their ids: name and SVG.",
        "pub(super) static ICONS: &[(&str, &[u8])] = &[",
    ]
    for name in names:
        lines.append(f'    ({rust_str(name)}, include_bytes!("../../assets/material-icons/{name}.svg")),')
    lines += ["];", ""]
    light = [index.get(n + "_light", i) for i, n in enumerate(names)]
    lines += [
        "/// For each icon, the one to draw in a light theme (itself when it has no light variant).",
        f"pub(super) static LIGHT: [u16; {len(names)}] = {light};",
        "",
    ]
    for const, value in [
        ("FILE", "file"),
        ("FOLDER", "folder"),
        ("FOLDER_OPEN", "folder-open"),
    ]:
        lines.append(f"pub(super) const {const}: u16 = {index[value]};")
    lines.append("")

    def table(const, doc, entries):
        lines.append(f"/// {doc} Sorted, lower case.")
        lines.append(f"pub(super) static {const}: &[(&str, u16)] = &[")
        for key in sorted(entries, key=lambda k: k.encode()):
            lines.append(f"    ({rust_str(key)}, {index[entries[key]]}),")
        lines.extend(["];", ""])

    table("FILE_NAMES", "Exact file names.", file_names)
    table("FILE_EXTENSIONS", "File extensions without the leading dot (`d.ts`, `rs`).", file_exts)
    table("FOLDER_NAMES", "Folder names, to their closed icon (the open one is the next id).", folders)
    for name, icon in folders.items():
        assert index[icon] + 1 == index[icon + "-open"]

    os.makedirs(os.path.dirname(TABLE), exist_ok=True)
    open(TABLE, "w", encoding="utf-8", newline="\n").write("\n".join(lines).rstrip("\n") + "\n")
    print(
        f"material-icon-theme {version}: {len(FILE_ICONS)} file icons, {len(FOLDER_ICONS) - 1} folder types, "
        f"{len(names)} SVGs ({total} bytes); {len(file_names)} file names, {len(file_exts)} extensions, "
        f"{len(folders)} folder names"
    )


if __name__ == "__main__":
    main()
