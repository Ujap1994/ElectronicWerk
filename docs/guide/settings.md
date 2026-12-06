# Settings

The settings dialog holds the options that apply to the whole application.
Every change takes effect immediately and is saved automatically; there is no
**Save** button.

![The settings dialog](/screenshots/settings-dialog.png)

## Opening the settings

Any of these opens the dialog:

- the **gear** icon at the bottom right of the status bar,
- **ElectronicWerk → Settings…** (macOS) or **File → Settings…** (Windows,
  Linux),
- the shortcut <kbd>⌘</kbd>+<kbd>,</kbd> / <kbd>Ctrl</kbd>+<kbd>,</kbd>,
- the [command palette](./command-palette) entry **Open settings**.

Close the dialog with **×**, the <kbd>Esc</kbd> key or by pressing
<kbd>Enter</kbd> on the close button.

## Language

| Option             | Effect                                                                               |
| ------------------ | ------------------------------------------------------------------------------------ |
| **System default** | Uses your operating system's language if it is German or English, otherwise English. |
| **Deutsch**        | German user interface.                                                               |
| **English**        | English user interface.                                                              |

The language changes instantly, including the menus. The documentation,
changelog and release notes are always in English.

![A project in the German user interface](/screenshots/workspace-german.png)

## Appearance

| Option             | Effect                                                   |
| ------------------ | -------------------------------------------------------- |
| **System default** | Follows the light or dark mode of your operating system. |
| **Light**          | Always light.                                            |
| **Dark**           | Always dark.                                             |

The appearance also applies to native elements such as menus and dialogs.

![A project in the dark appearance](/screenshots/workspace-dark.png)

## Working mode

How much ElectronicWerk decides for you where a task needs engineering
values:

| Option                 | Effect                                                                                                                               |
| ---------------------- | ------------------------------------------------------------------------------------------------------------------------------------ |
| **Beginner** (default) | You make a few choices (for example the interface a net class carries) and ElectronicWerk computes and applies the values.           |
| **Advanced**           | You see and set every value yourself (for example target impedance, tolerance, widths and gaps per layer); the app shows the result. |

The working mode changes what the [controlled impedance](./impedance#two-working-modes)
tab of the design rules shows. Both modes edit the same design rules, so you
can switch at any time.

## Mouse wheel zoom

How far one notch of the mouse wheel zooms schematics, boards, the library
previews and the other 2D views:

| Option               | Zoom per notch |
| -------------------- | -------------- |
| **Fine**             | 8 %            |
| **Normal** (default) | 15 %           |
| **Coarse**           | 30 %           |

A notch zooms one step however the wheel reports it: high-resolution wheels
that send a notch in several small parts zoom one step in total, and a fast
turn never runs far ahead of the picture. Trackpads are not affected: two
fingers pan, a pinch zooms (see [Navigating](./viewer#navigating)).

## Keyboard shortcuts

**Keyboard shortcuts** lists every command of the layout and schematic
editors with its key; click a key and press the new one. See
[your own keys](./keyboard-shortcuts#your-own-keys) for the rules.

## Prices and stock

**Prices and stock (Mouser, DigiKey)** takes your own API keys, so the
[parts table](./parts-table#prices-and-stock) can show the prices and stock
of the two distributors:

| Field                                       | Where you get it                                                                                                           |
| ------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------- |
| **Mouser Search API key**                   | Free, in your Mouser account under _My Mouser → APIs_ (Search API)                                                         |
| **DigiKey client ID** and **client secret** | Create an app on [developer.digikey.com](https://developer.digikey.com) with the _Product Information v4_ API (production) |
| **Currency**                                | EUR, USD, GBP or CHF; DigiKey answers for its German, US or UK site accordingly                                            |

The keys are not part of `settings.json`: they are kept in `suppliers.json`
next to it, encrypted with your system's key store (Keychain, Windows
Credential protection, the Linux secret service), and only the main process
reads them — the window shows only whether a key is set. Each key is sent
only to its own distributor, and only when you ask for prices. **Forget all
keys** removes them.

![The keys of Mouser and DigiKey in the settings](/screenshots/settings-suppliers.png)

## Updates

| Option                               | Effect                                                                           |
| ------------------------------------ | -------------------------------------------------------------------------------- |
| **Check for updates at startup**     | Looks for a newer release a few seconds after start (on by default).             |
| **Check now**                        | Checks immediately and always shows the result.                                  |
| **Skipped version** / **Show again** | Appears when you chose to skip a version. **Show again** brings its notice back. |

![The update section with a skipped version](/screenshots/settings-dialog-skipped.png)

The [Updates](./updates) page explains the update notice in detail.

## GitHub

This section appears only when the [GitHub integration](./github) is
switched on (it is switched off in this version).

Your GitHub account for [GitHub and source control](./github): **Sign in to
GitHub…** opens the sign-in (browser or personal access token), **Sign out**
deletes the token from this computer. The lines below tell how you are
signed in, with **Choose repositories…** for the ElectronicWerk app, and how
the token is protected (system keychain, or a warning when no keyring is
available).

![The GitHub section of the settings](/screenshots/github-settings.png)

## Online part libraries

The accounts of the [online part libraries](./online-parts) SnapEDA and Ultra
Librarian: **Sign in** opens the provider's sign-in page in its provider
window, **Sign out** deletes the provider window's sign-in and stored data,
**Terms of use** opens the provider's terms. The sign-in itself is kept by
the provider window, never by ElectronicWerk.

![The online part libraries in the settings](/screenshots/parts-settings.png)

## AI agents and scripts

How AI agents and scripts use ElectronicWerk through the command-line tool
`ewerk`: the MCP configuration to copy into your agent (**Copy**), the
download of `ewerk` and the [guide](./automation).

![AI agents and scripts in the settings](/screenshots/automation-settings.png)

## Where the settings are stored

The settings are saved as `settings.json` in your user folder:

| System  | Folder                                         |
| ------- | ---------------------------------------------- |
| Windows | `%APPDATA%\ElectronicWerk`                     |
| macOS   | `~/Library/Application Support/ElectronicWerk` |
| Linux   | `~/.config/ElectronicWerk`                     |

Example content:

```json
{
  "schemaVersion": 1,
  "language": "system",
  "theme": "dark",
  "workMode": "beginner",
  "wheelZoom": "normal",
  "shortcuts": { "board.route": "w" },
  "updates": {
    "checkOnStartup": true,
    "skippedVersion": null
  }
}
```

`shortcuts` holds only the keys you changed (command id → key).

ElectronicWerk validates the file every time it loads it. Unknown or invalid
values are replaced with the defaults, so a damaged file never prevents the
app from starting. To reset everything, quit ElectronicWerk and delete the file.
