---
layout: home

hero:
  name: ElectronicWerk
  text: Open-source ECAD for makers and hobbyists
  tagline: Schematic, PCB layout, live 3D and manufacturing outputs in one project, on Windows, macOS and Linux.
  image:
    src: /icon.svg
    alt: ElectronicWerk icon
  actions:
    - theme: brand
      text: Get started
      link: /guide/introduction
    - theme: alt
      text: Download
      link: https://github.com/Ujap1994/ElectronicWerk/releases/latest
    - theme: alt
      text: View on GitHub
      link: https://github.com/Ujap1994/ElectronicWerk

features:
  - icon: 📁
    title: One project for everything
    details: Like Altium Designer and KiCad, a project holds schematics, boards, libraries, rules, output jobs and systems of several boards, organised in a project tree.
  - icon: ✏️
    title: Schematic and layout
    details: Hierarchical schematics with an electrical rules check; a layout editor with interactive routing that walks around or pushes aside, differential pairs, length matching, zones and a built-in autorouter.
  - icon: 🛡️
    title: Checks that catch mistakes
    details: The design rules check covers clearances, widths, creepage, current capacity (IPC-2152) and every unrouted connection, online while you edit.
  - icon: 📚
    title: A part catalog
    details: About 45,000 KiCad symbols, footprints and 3D models in categories, each part with its package; parts from SnapEDA and Ultra Librarian, and parts made from a datasheet PDF.
  - icon: 🏭
    title: Ready for the board maker
    details: Gerber X2, drill, ODB++, IPC-D-356, BOM, pick and place, a fabrication drawing, panels and a ZIP in one click; a Gerber viewer shows what the board maker will see.
  - icon: 🧊
    title: Live 3D and enclosures
    details: The board in 3D with the models of its parts, following every edit; STEP export and a check of the board in its enclosure.
  - icon: 📥
    title: KiCad and Eagle in, KiCad out
    details: KiCad 6 to 10 and Eagle projects come over with a detailed report; every project goes back out as a KiCad project; Gerber files become an editable board.
  - icon: 🛟
    title: Never lose work
    details: Unlimited undo, an autosave journal for every change, crash recovery and atomic saves. The engine runs in its own process and restarts on its own.
  - icon: 🔁
    title: Open, git-friendly files
    details: Readable JSON with one object per line, so changes diff cleanly; a version comparison shows what changed between saves or Git revisions.
  - icon: 🤖
    title: Scriptable
    details: The ewerk command-line tool and an MCP server use the same engine as the app, so scripts, CI checks and AI agents can design and check boards.
---

::: tip New here?
[Your first board](./guide/tutorial) takes you from an empty project to the
files for the board maker in fifteen minutes, with videos of every step.
:::
