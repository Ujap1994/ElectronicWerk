# Comparing versions

What changed on a sheet or a board since the last save, since last week's
commit or against a colleague's copy? **Compare versions** shows two
versions of a document in one drawing: what was **added**, **changed** and
**removed**, marked in colour and listed next to it.

![Two versions of a board compared](/screenshots/compare-board.png)

## Opening the comparison

- Select a sheet or a board in the project tree and choose **Compare
  versions** in its details, or
- choose **Compare versions of the open document** in the
  [command palette](./command-palette): it compares the sheet or board of
  the open tab (or the first board).

![The button in the details of a board](/screenshots/compare-button.png)

The comparison opens in its own tab, **Compare: name**. It follows the
document: change it in its editor and the comparison is updated.

## Choosing the two versions

**Older version** and **Newer version** each take one of:

| Version                        | Meaning                                                                                                                                                                |
| ------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Now (with unsaved changes)** | The document as it is in the editor (newer version only)                                                                                                               |
| **Last save**                  | The document's file on disk                                                                                                                                            |
| **Other file…**                | Any file of the same kind: a copy, the same sheet from another project, a file a colleague sent                                                                        |
| **Git revisions**              | Every commit that changed the file, newest first, with its date and message. The history is read from the project's Git repository on this computer; no account needed |

The default compares the last save with now — the changes you have not
saved yet. To see what a commit changed, choose it as the older version and
**Last save** as the newer one; to see two commits side by side, choose
both.

## Reading the result

The drawing shows the **newer version**. Every difference has a box:

| Box         | Meaning                                                                        |
| ----------- | ------------------------------------------------------------------------------ |
| Green       | Added in the newer version                                                     |
| Orange      | Changed; a dashed orange box shows where it was when it moved                  |
| Red, dashed | Removed: where it was in the older version (it is not in the drawing any more) |

The panel sums up the differences (for example _15 added, 0 removed,
1 changed_) and lists them: what each one is (part, track, via, zone,
symbol, wire, label …), its designator, name, text or net, and for changed
objects the fields that changed (`at` for a move, `value`, `width`,
`layer` …). Click an entry to bring it into view. **Show** hides added,
changed or removed objects. Changes to the document itself — its name,
page, stack-up or title block — are listed under the summary.

![The list of differences](/screenshots/compare-panel.png)

Objects are matched by their identity, not by their position: a part that
moved is one changed part, not one removed and one added. Two copies of a
file compare the same even when their objects are stored in another order.

## On the command line

`ewerk diff <older> <newer>` compares two files and prints the differences,
with exit code 1 if there are any. A Git revision is compared with the
shell's process substitution:

```console
$ ewerk diff <(git show HEAD~1:pcb/sensor-board.ewpcb) pcb/sensor-board.ewpcb
~ footprint C3 (at)
+ track N00041
+ via N00041
14 added, 0 removed, 1 changed
```

See the [command-line reference](../reference/cli#ewerk-diff).
