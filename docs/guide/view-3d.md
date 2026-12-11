# The 3D view

The 3D view shows a board as it will come back from the board maker and the
assembly house: the laminate with its holes and cut-outs, copper with its
surface finish, the solder mask, the silkscreen and every part with its 3D
model. It follows the layout editor live: move or turn a part and it moves
in 3D at once.

![The 3D view of the Blinky example](/screenshots/view3d.png)

## Opening the 3D view

- **Show the board in 3D** (the cube) in the toolbar of the layout editor.
- **3D view** in the details of a board in the [project tree](./project-tree).
- **Show the 3D view** in the [command palette](./command-palette) (the
  first board of the project).

The 3D view opens in a tab next to the board, named after the board with
**(3D)**. Close it like every other tab.

### In its own window

**Show the 3D view in its own window** (the window symbol, at the right end
of the toolbar) opens the 3D view in a separate window. Put it on a second
monitor and keep the layout editor on the first one: every edit shows up in
3D while you work. The window closes when the project closes or the main
window closes; opening it again for the same board brings the open window to
the front.

![The 3D view in its own window](/screenshots/view3d-window.png)

## Moving around

| Action              | Mouse and keys                                                |
| ------------------- | ------------------------------------------------------------- |
| Turn the view       | Drag with the left mouse button                               |
| Pan                 | Drag with the right mouse button (or Shift + left button)     |
| Zoom                | Mouse wheel (zooms towards the pointer)                       |
| Fit the board       | **Fit the board** in the toolbar, or **Home** in the view     |
| Select a part       | Click it; Shift-click (Ctrl/⌘-click) adds it to the selection |
| Clear the selection | Click the background                                          |
| Stop measuring      | **Esc**                                                       |

### Views and projection

**View from the isometric side** (the cube) turns the board back to the view
it opens with. **Views** opens the other directions: **Top**, **Bottom**,
**Front**, **Back**, **Left** and **Right**. Each one fits the board.

![The views menu](/screenshots/view3d-views.png)

**Perspective** switches between a perspective view (things further away
look smaller) and an orthographic view without perspective, which is better
for comparing heights and for checking alignments from the top or the side.

| Top, orthographic                                      | Bottom, orthographic                                         |
| ------------------------------------------------------ | ------------------------------------------------------------ |
| ![The board from the top](/screenshots/view3d-top.png) | ![The board from the bottom](/screenshots/view3d-bottom.png) |

The bottom view shows the board as you see it when you turn it over: the
bottom silkscreen reads correctly and the parts on the bottom face you.

## What is shown

**Show** (the layers symbol) switches each part of the model on and off:

| Switch                           | Shows                                                                                                     |
| -------------------------------- | --------------------------------------------------------------------------------------------------------- |
| Parts on the top / on the bottom | The 3D models of the parts on each side                                                                   |
| Parts marked “do not populate”   | Parts with the DNP attribute (off by default, like on the assembled board)                                |
| Silkscreen                       | The legend of both sides, cut at the mask openings and the board edge                                     |
| Solder mask                      | The mask of both sides, in the colour of the [stack-up](./board-setup), open over the pads                |
| Copper                           | The outer copper (tracks, pads, zones) and the plated walls of holes, in the colour of the surface finish |
| Solder paste                     | The paste on the pads (off by default)                                                                    |
| Board                            | The laminate                                                                                              |
| Inner copper layers              | The copper of inner layers, for [section views](#sections)                                                |

The switches are remembered for all boards. Without mask and silkscreen the
copper underneath becomes visible:

![The board without solder mask and silkscreen](/screenshots/view3d-show.png)

Blind and buried vias end inside the board: their holes and copper sleeves
reach only the layers they connect (see [vias](./vias)).

### Colours and heights

The 3D view takes everything from the board:

- the **mask and silkscreen colours** from the [stack-up](./board-setup)
  (green, red, blue, black, white, … or a hex colour such as `#1a3c6e`),
- the **surface finish** colour of exposed copper: gold for ENIG and ENEPIG,
  bright copper for OSP and bare copper, silver for HASL and the others,
- the **thicknesses** of the stack-up: the laminate spans the dielectrics and
  the inner copper layers, the outer copper lies on its faces, the mask on
  the copper, the silkscreen on the mask.

Parts stand on the outer copper of their side: a model's z = 0 is the copper
surface, as in KiCad's 3D library.

## Parts and their 3D models

Footprints name their 3D models like KiCad does, for example
`${KICAD10_3DMODEL_DIR}/Package_SO.3dshapes/SOIC-8_3.9x4.9mm_P1.27mm.step`
or `${KIPRJMOD}/3d/relay.step`, with an offset, a rotation and a scale. Edit
them in the [footprint editor](./footprint-editor#_3d-models). The 3D view
looks for each model in this order:

1. **A file on this computer.** `${KIPRJMOD}` and relative paths point into
   the project folder, other variables are read from the environment, and
   KiCad's model variables (`KICAD10_3DMODEL_DIR`, `KICAD9_3DMODEL_DIR`, …)
   also look in the 3D model folder of a KiCad installation (on macOS in
   `/Applications/KiCad`, on Windows in `C:\Program Files\KiCad\<version>`,
   on Linux in `/usr/share/kicad` and the KiCad Flatpak). A `.wrl` path also
   finds a `.step` file of the same name, as in KiCad. The environment
   variable `EW_KICAD_3DMODEL_DIRS` (a list of folders, like `PATH`)
   replaces the search for KiCad installations; set it empty to use none.
2. **The [base library](./library).** A model of the library is shown from
   the mesh cache; if it is not downloaded yet, its mesh pack is downloaded
   the first time.

STEP files are turned into triangle meshes once with OpenCASCADE and kept in
the mesh cache (named by the file's content, so a changed file is converted
again). A large model can take a few seconds the first time; after that the
board opens at once.

The status line at the bottom left counts the models: **Loading models 3 of
8…** while they load, then **8 of 8 models**. Models that were not found are
listed under **… not found**, with hints where to put them.

### Parts without a 3D model

A part whose footprint names no 3D model gets a **body made from its
footprint**, so the board looks complete and heights can be judged:

| Footprint                                         | Body                                                  |
| ------------------------------------------------- | ----------------------------------------------------- |
| Two surface-mount pads (resistor, capacitor, LED) | A chip with metal end caps, its height from its width |
| Pads outside a body (SOIC, SSOP, QFP, SOT)        | A black body with gull-wing leads                     |
| Pads under the body edge (QFN, DFN)               | A flat body with terminals and the exposed pad        |
| A grid of round pads (BGA)                        | A body on solder balls                                |
| Two rows of through-hole pins (DIP)               | A DIP body with its pins through the board            |
| One row of three pins (TO-92, TO-220)             | A standing body (TO-220 with its tab)                 |
| Connectors and everything else                    | A plain block over the outline, with the pins         |

The body follows the fabrication outline of the footprint (else its
courtyard, else its pads). The part's status says _No 3D model: a body made
from the footprint_. Parts with a single pad — mounting holes, fiducials,
test points — get none. The bodies are for looking only: the
[enclosure check](./enclosure) and the STEP export use the real models.

![Starter parts on a new board, with bodies made from their footprints](/screenshots/view3d-generated.png)

::: tip Models of an imported KiCad project
A KiCad project that keeps its own models in its folder (`${KIPRJMOD}/…`)
needs them in the ElectronicWerk project folder too: copy the model folder
next to the `.ewproj` file, keeping the same relative path.
:::

## Selection

The selection is shared with the layout editor and the schematic, in every
window: a part selected in the layout editor is framed in the 3D view, and a
part clicked in 3D is selected in the layout editor (and, with
[cross-probing](./schematic-to-board#cross-probing) on, its symbol in the
schematic). The status line names the selected part with its value and
footprint.

![U1 selected in the layout editor and in 3D](/screenshots/view3d-selection.png)

## Live updates

The 3D view follows every change of its board without a reload. A moved,
turned or flipped part is placed again at once: the parts come from a quick
update of their placements, about 7 ms for a board with 5,000 parts. The
copper, mask, silkscreen and holes follow about 40 ms after the last edit, so
that a drag is one update and not dozens. Undo and redo work the same way.

The layers stay fast on large boards because only what changed travels to
the view:

- The board is cut into square tiles, about an eighth of its longer side,
  and every layer is sent tile by tile. Each tile carries a fingerprint of
  its content. After an edit the view gets only the tiles whose fingerprint
  changed, usually the few around the edited part.
- Large copper pours have tiles of their own, so a part moved next to a pour
  does not send the pour again unless the part's holes cut into it.
- Tiles the engine built before are kept and reused, so it only builds the
  changed ones again.
- The layers come without normals (their faces are flat, so the view shades
  them from their positions), and the walls of the copper share the corners
  of its faces. That halves the data of the first load.

On a through-hole board with 600 parts, about 2.9 million triangles in all,
turning a part sends about 1 MB instead of 145 MB. The layers are back
within about 0.2 to 0.3 s instead of 0.8 s. A small board follows in well
under 0.1 s.

The layers of the board lie only micrometres apart: the solder mask 10 µm
over the copper and the silkscreen 5 µm over the mask. The view fits the
range of its depth buffer to the board before every frame, from just in
front of the nearest part to just behind the farthest corner, and it draws
the mask, silkscreen and paste a little ahead of the layers under them. So
the layers keep their order at every angle and distance, and no copper
shows through the mask while the board turns.

## Sections

**Section** cuts the board open along a plane: **Along x**, **Along y** or
**Horizontal**, with the **Position** slider across the board. **Keep the
other side** shows the other half. Use it to look at the pins of a
through-hole part in its holes, at the stand-off of a part over the board, or
(with **Inner copper layers** switched on) at the planes inside the board.

![A section through the SOIC and the pin header](/screenshots/view3d-section.png)

## Measuring

**Measure** (the ruler) measures between two points on any surface: click
the first point, then the second. The label shows the distance and its x, y
and z parts. A third click starts a new measurement; **Esc** or **Measure**
again stops. Measure in the orthographic top or side view for clean
distances in one plane.

![A measurement in the top view](/screenshots/view3d-measure.png)

## Screenshots and export

**Screenshot** (the camera) saves the view as a PNG image, exactly as shown.

### Rendered pictures

**Render** (the picture next to the camera) makes a picture of the view
like a product photo — for a product page, a presentation, a crowdfunding
campaign or the documentation of your board. The view on the screen stays
as it is.

![The render dialog: size, background, quality and the shadow](/screenshots/view3d-render-dialog.png)

| Setting        | Choices                                                                                                       |
| -------------- | ------------------------------------------------------------------------------------------------------------- |
| **Size**       | Twice the view, Full HD (1920 × 1080), QHD (2560 × 1440), 4K (3840 × 2160) or square (2048 × 2048)            |
| **Background** | **Transparent** (the board alone, to place on any background), light grey, dark or white                      |
| **Quality**    | Draft (8 passes), good (32) or best (128): more passes give smoother edges and softer shadows and take longer |
| **Shadow**     | A soft shadow under the board; with a transparent background the shadow stays half transparent                |

The picture is made from many passes. In each, the camera moves by a
fraction of a pixel (smooth edges) and the sun by a few degrees (soft
shadows); the board, its parts and enclosure cast shadows on each other and
on a floor under the board. The light is kept in high dynamic range and
mapped to the picture like a photograph (ACES filmic). **Render…** asks
where to save the PNG file; a 4K picture of the best quality takes a few
seconds. The largest size depends on the graphics card (usually 8192
pixels per side).

![A rendered picture of the Blinky board in Full HD with a soft shadow](/screenshots/view3d-render.png)

### Export

**Export** saves the board as a 3D model for other programs: **STEP model…**
for mechanical CAD (enclosures, mounting), **GLB model…** for viewers,
renderers and web pages, **VRML model…** for older tools. The export uses
the drill and placement origin of the board. See
[3D models: STEP, GLB and VRML](./export-3d) for what each file contains;
the same files can be generated by an [output job](./outputs) or on the
command line. When the board has an enclosure, **With the enclosure (shown
bodies)** puts it into the file too.

![The export menu of the 3D view](/screenshots/view3d-export.png)

## Enclosure

The **enclosure** button (the box with a lifted lid) opens the enclosure
panel: STEP files of enclosure parts, panels and screws placed around the
board, a simple box made to fit, and a check that finds collisions and too
small clearances while you work. See
[Enclosure and mechanical check](./enclosure).

## Several boards

A system of several boards — a shield stacked on a carrier, boards joined
by cables — is shown in 3D in its system editor, with the same tools, and
exported as one STEP file. See [Systems of several boards](./systems).
