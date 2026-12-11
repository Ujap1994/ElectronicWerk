# Introduction

ElectronicWerk is an open-source ECAD suite for beginners and advanced
hobbyists. It takes inspiration from the workflow of Altium Designer, KiCad,
DipTrace and Eagle, but it is written from scratch and released under the
[MIT License](https://github.com/Ujap1994/ElectronicWerk/blob/main/LICENSE).

![A project open in ElectronicWerk](/screenshots/workspace-light.png)

## What you can do today

Version 0.28 makes the **[library editor](./library-editor)** quicker to
use: symbols and footprints come straight from the base library through a
[library picker](./library-editor#the-library-picker), a new symbol can
start as a box around a pasted pin list, and the item list has a menu and
keys. The **[live 3D view](./view-3d#live-updates)** follows edits on large
boards in a fraction of the time and no longer shows copper flashing through
the mask while it turns.
Version 0.27 brings JavaScript **[plugins](./plugins)** in a sandbox of
their own, **[rigid-flex boards](./rigid-flex)**, **[net
ties](./footprint-editor#net-ties)**, keep-out areas that belong to a part,
**[manufacturability checks](./drc#manufacturability)** — acid traps,
copper slivers, solder mask webs, the aspect ratio of plated holes — with
the values of five **[board makers](./design-rules#board-makers)**, and a
[KiCad import](./import-kicad) that now brings over chamfered and custom
pads, padstacks per layer, text boxes, tables and dashed lines exactly.
Version 0.26 makes everyday work easier: a **tutorial** with screen
videos, a **context menu** and **basic parts typed by value or part number**
(`10k 0603`, `BC847`), **copy and paste** and **alignment guides** on the
board, a **split view**, a **parts table** with **prices and stock** from
Mouser and DigiKey, a **parametric part search**, 3D bodies for parts
without a model, **rendered pictures** of the 3D view, an **interactive
BOM** for assembling by hand and the **power distribution analysis** (the
voltage drop of supply nets).
Version 0.25 hardened ElectronicWerk on real designs on the way to 1.0: a
four-layer board of almost 700 parts comes over from KiCad one to one, the
design rules check knows the **current capacity of tracks**, tracks are
**widened** wherever there is room and hidden **designators find a place**
on the silkscreen; large boards check five times faster. Versions 0.16 to
0.24 added advanced layout, parts from datasheets, enclosures, systems of
several boards, the part catalog, everyday editing, layout construction and
routing, and exchange (ODB++, Gerber to board, version comparison).
Version 0.15 opens ElectronicWerk to other tools: **Eagle projects** come
in, every project goes out as a **KiCad project**, boards travel to
**external autorouters** such as Freerouting and back (Specctra), Gerber
files become a **reference drawing**, and the outline and mechanical layers
go to mechanical CAD as **DXF**.
Version 0.14 added the **assembly assistant**, which guides you through
soldering a board by hand step by step, **panels** for the board maker,
**design statistics** and the **project documentation** in one HTML file.
Version 0.13 added **scripts and AI agents**: design a board from the
terminal, in CI pipelines or by an AI agent (MCP), with designators, pin names
and millimetres, from the first part to the routed board and the Gerber
files. Version 0.12 added **GitHub**: create projects on GitHub, commit, push
and pull, switch branches, look at the history and open projects from GitHub
on another computer, without installing git. Since version 0.14.1 the GitHub
integration is switched off while its sign-in is reviewed; ElectronicWerk
offers projects on this computer only. Version 0.11 added the **online
part libraries**: parts downloaded from SnapEDA and Ultra Librarian are
imported into the project with their 3D models and checked against the base
library. Version 0.10 added the **live
3D view**: the board with its laminate, copper,
solder mask, silkscreen and the 3D models of its parts, following every edit
at once, in a tab or in its own window for a second monitor, with sections,
measuring and screenshots, and **3D exports** as STEP (exact solids for
mechanical CAD), GLB and VRML. It builds on the **manufacturing outputs**
with output jobs and the Gerber viewer (0.9), the **layout editor** with
routing, zones and the design rules check (0.8), the **schematic editor**
(0.6) and the **library editors** (0.7), the **base library** (0.5), the
**KiCad import** (0.4), the **2D view** (0.3) and **projects** (0.2). Together
they take a design from the first symbol to the files a board maker needs
and the model the enclosure is designed around.

| Feature                                          | Status    | Page                                                                                                     |
| ------------------------------------------------ | --------- | -------------------------------------------------------------------------------------------------------- |
| Installation on Windows, macOS and Linux         | Available | [Installation](./installation)                                                                           |
| Start screen and status bar                      | Available | [First start](./getting-started)                                                                         |
| Language (German/English) and appearance         | Available | [Settings](./settings)                                                                                   |
| Command palette                                  | Available | [Command palette](./command-palette)                                                                     |
| Update notice with release notes                 | Available | [Updates](./updates)                                                                                     |
| Command-line tool `ewerk`                        | Available | [Command-line tool](../reference/cli)                                                                    |
| Projects, project tree, properties               | Available | [Projects](./projects), [Project tree](./project-tree)                                                   |
| Undo, autosave and crash recovery                | Available | [Undo and recovery](./undo-and-recovery)                                                                 |
| Native, git-friendly file format                 | Available | [File format](../reference/file-format)                                                                  |
| 2D viewer for schematics and boards              | Available | [Viewing sheets and boards](./viewer)                                                                    |
| KiCad import (projects and libraries)            | Available | [Importing KiCad projects](./import-kicad)                                                               |
| Eagle import (projects and libraries)            | Available | [Importing Eagle projects](./import-eagle)                                                               |
| KiCad export                                     | Available | [Exporting to KiCad](./export-kicad)                                                                     |
| External autorouters (Specctra DSN/SES)          | Available | [External autorouters](./autorouter)                                                                     |
| Gerber files as a reference drawing              | Available | [Gerber files as a reference](./gerber-reference)                                                        |
| Gerber files to an editable board                | Available | [Gerber files to a board](./gerber-import)                                                               |
| ODB++ export                                     | Available | [ODB++](./gerber-drill#odb)                                                                              |
| Version comparison (files, Git revisions)        | Available | [Comparing versions](./compare)                                                                          |
| DXF export of outline and mechanical layers      | Available | [DXF drawings](./dxf-export)                                                                             |
| Netlist comparison and import                    | Available | [Netlists](./netlists)                                                                                   |
| Base library with search and 3D previews         | Available | [The base library](./library)                                                                            |
| Duplicate detection and review                   | Available | [Duplicates](./duplicates)                                                                               |
| Schematic editor and ERC                         | Available | [Drawing schematics](./schematic-editor), [ERC](./erc)                                                   |
| Symbol, footprint and component editors          | Available | [The library editor](./library-editor)                                                                   |
| Layout editor, routing, zones                    | Available | [The layout editor](./layout-editor)                                                                     |
| Design rules and DRC                             | Available | [Design rules](./design-rules), [DRC](./drc)                                                             |
| Current capacity of tracks (IPC-2152)            | Available | [Current capacity](./design-rules#current-capacity)                                                      |
| Widening tracks, placing designators             | Available | [Widening tracks](./routing#widening-tracks), [Placing designators](./layout-editor#placing-designators) |
| Schematic ↔ board updates, cross-probing         | Available | [Schematic and board](./schematic-to-board)                                                              |
| Output jobs: Gerber, drill, BOM, prints          | Available | [Output jobs](./outputs), [Ordering](./ordering)                                                         |
| Gerber viewer                                    | Available | [The Gerber viewer](./gerber-viewer)                                                                     |
| Live 3D view, STEP/GLB/VRML export               | Available | [The 3D view](./view-3d), [3D models](./export-3d)                                                       |
| Online part libraries (SnapEDA, Ultra Librarian) | Available | [Online part libraries](./online-parts)                                                                  |
| GitHub: commit, push, pull, branches, clone      | Off       | [GitHub and source control](./github)                                                                    |
| Scripts, CI checks and AI agents (MCP)           | Available | [Scripts and AI agents](./automation)                                                                    |
| Panels (mouse bites, V-score, rails, fiducials)  | Available | [Panels](./panels)                                                                                       |
| Project documentation (HTML)                     | Available | [Project documentation](./documentation)                                                                 |
| Assembly assistant                               | Available | [The assembly assistant](./assembly)                                                                     |
| Design statistics                                | Available | [Design statistics](./statistics)                                                                        |

The [roadmap](https://github.com/Ujap1994/ElectronicWerk/blob/main/ROADMAP.md)
lists every milestone with its scope and status. It is updated with every
feature.

## How this documentation is organized

- **Getting started:** installing ElectronicWerk, a tour of the first start
  and [your first board](./tutorial) from scratch, with videos.
- **Basics, Schematic, Parts and libraries, Board layout, Routing, Rules and
  checks, Manufacturing, 3D and mechanics, Exchange and automation:** one
  page per feature, with screenshots and step-by-step instructions.
- **Reference:** the command-line tool and the engine API, for scripting.
- **Development:** architecture, building from source and the release process.

## Conventions

- Keyboard shortcuts are written for macOS and Windows/Linux, for example
  <kbd>Cmd</kbd>+<kbd>K</kbd> / <kbd>Ctrl</kbd>+<kbd>K</kbd>.
- Screenshots show the English user interface in the light appearance unless
  noted otherwise. All screenshots and examples use synthetic demo data.
- Menu paths are written as **Menu → Entry**. On macOS, application-wide entries
  such as **Settings…** are in the **ElectronicWerk** menu. On Windows and
  Linux, they are in the **File** and **Help** menus.

## Getting help

- Use **Help → Report an Issue** in the app, or open an issue on
  [GitHub](https://github.com/Ujap1994/ElectronicWerk/issues).
- Please include the version shown in the status bar (bottom right) and your
  operating system.
