<p align="center">
  <img src="docs/banner.png" alt="AeTint — full themes for After Effects on Windows" width="100%">
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-7A80C2?style=for-the-badge&labelColor=1E1E2E" alt="Windows 10 | 11">
  <img src="https://img.shields.io/badge/After%20Effects-2020%E2%80%932027-7A80C2?style=for-the-badge&labelColor=1E1E2E" alt="After Effects 2020–2027">
  <img src="https://img.shields.io/badge/Rust-Slint-7A80C2?style=for-the-badge&labelColor=1E1E2E" alt="Rust + Slint">
  <img src="https://img.shields.io/badge/License-GPL--3.0-7A80C2?style=for-the-badge&labelColor=1E1E2E" alt="GPL-3.0">
</p>

<p align="center">
  <b>Recolour After Effects with your own palette — including the parts other theming tools can't reach:</b><br>
  the timeline's time navigator, the Home screen, the File / Edit… menus and the title bar.
</p>

<p align="center">
  <a href="https://xjuanfxx.github.io/AeTint/"><b>Website</b></a> ·
  <a href="https://github.com/xjuanfxx/AeTint/releases/latest"><b>Download</b></a>
</p>

---

<p align="center">
  <img src="docs/app-dark.png" alt="AeTint with Catppuccin Mocha" width="49%">
  <img src="docs/app-light.png" alt="AeTint editing the light palette" width="49%">
</p>

## What it themes

| Area of After Effects | Where the colour lives | How AeTint changes it | Lasts |
|---|---|---|---|
| Panels, buttons, fields, lists | `dvaui.dll` — colour tables per brightness | Rewrites the numbers in place (same file size) | Until you restore |
| Timeline: time navigator, ruler, work area, playhead, layer bars, graph editor | `AfterFXLib.dll` — the `AE-SPECTRUM-COLORTHEMES` table (~120 colours) and, up to 2024, the XML colour themes | Rewrites them in place (same file size) | Until you restore |
| Home screen | UXP plugin `com.adobe.ccx.start` — Spectrum stylesheets | Recolours only the rules for each brightness | Until you restore |
| File / Edit… menus, dropdowns, title bar | Windows (Win32 menus + DWM) | `aetint_menu.dll`, loaded by the `AeTint.aex` plugin | While AE is open |

## Features

- **One palette, everywhere.** Six colours — background, panels, frames, fields, text and accent — drive hundreds of Adobe greys. Each grey lands between your colours by lightness, so every in-between shade follows the palette.
- **Dark and light.** Every theme has a **Dark** palette (AE's *Darkest* and *Dark*) and a **Light** palette (AE's *Light*). Switch brightness in AE and the menus and title bar follow live. The light palette is for AE 2025 and newer; AE 2024 and older (which have a brightness slider instead) always get the dark one.
- **Presets** with both versions: Catppuccin Mocha / Latte, Tokyo Night / Day, Rosé Pine / Dawn, Nord / Snow Storm, Gruvbox, Dracula, One Dark / One Light, Monokai, Solarized, GitHub, Everforest, Kanagawa, Ayu, Graphite, and AE's own colours. Scroll the strip with the mouse wheel or the ‹ › arrows.
- **Colour picker with HSL**: a saturation/brightness square plus hue, saturation and lightness sliders, each with a box to type the exact value, and the hex code.
- **My themes** — save your palettes (including hand-picked timeline colours) and switch with one click. **Export** one as a `.aetint` file to share it; whoever gets it double-clicks the file (or uses **Import…**) and it opens in AeTint.
- **Your own splash screen** — in the **Splash** tab, pick a PNG or JPG (any resolution) or one of three backgrounds drawn from your palette (**Aurora**, **Waves**, **Contour**), and see the result live before applying. **12 designs**: Fade, Frame, Full, Slant, Curve, Liquid glass, Echo, Slats, Pixels, Halftone, Photos and Neon, plus a **Duotone** option that repaints the image in your palette. AeTint frames the most detailed part of the image on its own, or click the image to choose what shows. The panel and logo follow your palette. It's written into the three splash sizes in place, so **Restore** undoes it like everything else.
- **Timeline overrides** for the navigator and work area. The playhead and keyframes follow the accent colour, and the selected layer uses AE's label colours.
- **Live preview** of After Effects inside the app, with smooth transitions when you switch between Dark and Light, presets or themes. The **Tint menu & title** switch sits on the preview's menu bar (on by default).
- **Menus that actually match**: menu bar, dropdowns, multi-column menus like *Effect*, borders, separators, hover and the title bar.
- **Safe by design**: originals are backed up and **Restore** puts them back. Nothing is written if a file doesn't look the way AeTint expects.
- **Clear feedback**: the status line says what happened; if something fails, click the message to open the full log (`aetint.log`) or press **Retry**. A short sound plays when it's done or fails (you can turn it off).
- **Light on your PC**: about 35 MB of RAM, no GPU use, ~0 % CPU in the background, and sharp text at 100 %, 125 %, 150 %… display scaling.
- **English and Spanish** UI, custom title bar with rounded corners.

<p align="center">
  <img src="docs/app-splash.png" alt="The Splash tab with a live preview" width="49%">
  <img src="docs/splash-designs.webp" alt="The 12 splash designs" width="49%">
</p>

<p align="center">
  <img src="docs/app-picker.png" alt="HSL colour picker" width="49%">
  <img src="docs/app-themes.png" alt="My themes library" width="49%">
</p>

<p align="center">
  <img src="docs/menus.png" alt="Themed Effect menu" width="30%">
</p>

## Getting started

### Install

Download **`AeTint-Setup.exe`** from the [latest release](https://github.com/xjuanfxx/AeTint/releases/latest) and run it. It installs AeTint for your user in `%LOCALAPPDATA%\Programs\AeTint` (no administrator rights needed), adds Start menu / desktop shortcuts and an entry in **Settings → Apps** to uninstall it. Running a newer setup updates AeTint in place.

The uninstaller can restore After Effects to its original colours (removing the `AeTint.aex` plugin) and optionally delete your settings and saved themes.

AeTint checks GitHub for new releases when it opens; when there is one, an **Update** badge appears next to the logo.

Prefer a portable copy? `AeTint-windows-x64.zip` has the same three files.

### Requirements

- Windows 10 or 11
- After Effects 2020–2027 (2024, 2026 and 2027 tested; 2020–2023 and 2025 checked against their files)
- [Rust](https://rustup.rs) to build it yourself

### Build

```bash
git clone https://github.com/xjuanfxx/AeTint.git
cd AeTint
cargo build --release --workspace --exclude aetint_setup
cargo build --release -p aetint_setup   # the installer embeds the files built above
```

Everything ends up in `target\release`. Keep these three files together:

| File | What it is |
|---|---|
| `AeTint.exe` | The app |
| `aetint_menu.dll` | Paints the menus and title bar inside After Effects |
| `aetint_loader.dll` | Installed into AE as `AeTint.aex` — loads the DLL above when AE starts |

### Use

1. **Close After Effects.**
2. Open `AeTint.exe`, pick a preset from the strip under the preview (or set your own colours in the panel on the right) and check both **Dark** and **Light**.
3. Under **Install to**, tick the versions to theme and press **Apply theme**. The first time, Windows asks for administrator permission to write to `Program Files`.
4. Keep the **Tint menu & title** switch (on the preview's menu bar) on to theme the File / Edit… menus and the title bar.
5. Open After Effects.

To undo everything, press **Restore**.

> **After Effects updates** replace Adobe's files with new, unthemed ones. Press **Apply theme** again after updating.

## How it works

<details>
<summary><b>Panels — <code>dvaui.dll</code></b></summary>

AeTint finds the table of Spectrum colour token names (`gray-50` … `gray-900`, `background-layer-2-color`, …) and the float RGBA tables for each brightness. Every opaque grey is mapped through a lightness curve anchored on your palette; accent blues are rotated to your accent in OKLCh. The dark tables use the dark palette and the light tables use the light one, where the curve is inverted (light panels, dark text). The file keeps its exact size and its PE checksum is recomputed.

Older versions keep these colours as text instead: 2022–2024 in the `DROVER`, `DNA-VARS-REDUCED` and `VARIABLES` JSON resources, and 2020–2021 in `DNA-VARS` / `DNA-VARS-LINKED`, where accent colours aren't named, so blues with Adobe's accent hue follow your accent. AeTint rewrites those values with the same rules.
</details>

<details>
<summary><b>Timeline — <code>AfterFXLib.dll</code></b></summary>

The `AE-SPECTRUM-COLORTHEMES` JSON resource holds the timeline's `ae-color-*` values in `light`, `dark` and `darkest` blocks. AeTint rewrites them through the same mapping, compacts the JSON and pads it with spaces so the resource keeps its length.

Up to 2024, most of the interface also reads the XML colour themes in the same file (`AECOLORTHEMES`, `DVACOLORTHEMESV1`–`V6`…), which AeTint recolours too; 2020 and 2021 only have those XML themes.
</details>

<details>
<summary><b>Home screen — UXP plugin</b></summary>

The Home screen is Adobe's `com.adobe.ccx.start` UXP plugin. Its stylesheets come both as CSS and as pre-parsed JSON. Each rule declares its brightness (`.spectrum--darkest …`, `.spectrum--light …`), so only the colours of each brightness change, plus the global grey scales defined in `:root`.
</details>

<details>
<summary><b>Menus and title bar — <code>aetint_menu.dll</code> + <code>AeTint.aex</code></b></summary>

`AeTint.aex` is a minimal After Effects plugin (a general AEGP with its own PiPL resource). AE loads it at startup and it loads `aetint_menu.dll`, so nothing is injected and nothing runs in the background. Inside AE, the DLL:

- paints the menu bar (`WM_UAHDRAWMENU` / `WM_UAHDRAWMENUITEM`);
- turns dropdown items owner-drawn when each menu opens — including multi-column menus, which Windows draws without visual styles;
- hooks uxtheme for backgrounds, borders and separators, and sets the title bar colours through DWM;
- reads AE's *User Interface Brightness* preference to pick the dark or light colours, and reloads `%LOCALAPPDATA%\AeTint\menu.json` live.

If an installed AE version doesn't have the plugin, you can turn on the optional fallback watchdog in AeTint's settings (off by default). It runs as `AeTintWatchdog.exe`, sleeps until Windows reports a new window and only acts on After Effects. While it runs it shows the AeTint icon in the system tray (double-click opens AeTint; right-click lets you stop it).
</details>

<details>
<summary><b>Originals and safety</b></summary>

AeTint always themes **from the original file**, never on top of a theme:

- a clean file is used as-is and backed up to `%LOCALAPPDATA%\AeTint\originals`;
- a file AeTint wrote is rebuilt from that backup;
- a file themed by another tool is rebuilt from its saved original, or left alone with a clear error.

Everything is located by name, not by fixed offsets, so different builds work as long as Adobe keeps the format. Every written file is verified byte for byte.
</details>

## Compatibility

| Version | Panels & timeline | Home screen | Menus & title bar |
|---|:---:|:---:|:---:|
| After Effects 2027 | ✅ tested | ✅ tested | ✅ |
| After Effects 2026 | ✅ tested (26.5) | ✅ tested | ✅ tested |
| After Effects 2025 | 🟡 files checked (25.6) | 🟡 very likely | ✅ |
| After Effects 2024 | ✅ tested (24.6) | ✅ tested | ✅ tested |
| After Effects 2023 | 🟡 files checked (23.6) | ➖ | ✅ |
| After Effects 2022 | 🟡 files checked (22.6) | ➖ | ✅ |
| After Effects 2021 | 🟡 files checked (18.4) | ➖ | ✅ |
| After Effects 2020 | 🟡 files checked (17.7) | ➖ | ✅ |
| 2019 and earlier | ❔ | ➖ | ✅ |

*Files checked* means AeTint reads and themes that version's `dvaui.dll` and `AfterFXLib.dll` correctly, but it hasn't been tried inside a running copy yet.

After Effects 2024 and earlier still use Adobe's older interface: most of its colours live in XML themes inside `AfterFXLib.dll` (with a brightness slider instead of three modes), and its Home screen is the copy shared with other Adobe apps in `Common Files` (Photoshop, Illustrator or Premiere use it too when it's newer than their own, so it would follow your After Effects palette). AeTint handles both interfaces.

Menus and the title bar belong to Windows, so they work with any version.

## Development

```text
src/                 the app: colour engine, PE parsing, dvaui / AfterFXLib / UXP rewriters, installer
ui/app.slint         the interface
crates/menuhook      aetint_menu.dll — menus and title bar inside After Effects
crates/loader        aetint_loader.dll → AeTint.aex — the startup plugin
crates/menutest      a Win32 test window with AE-like menus
crates/setup         AeTint-Setup.exe — installer and uninstaller with the app's look
```

```bash
cargo test --workspace
target\release\AeTint.exe --dry-run out-folder        # build themed files into a folder, install nothing
target\release\menutest.exe --open --menu 4 --dll target\release\aetint_menu.dll
```

Create `%LOCALAPPDATA%\AeTint\debug.flag` to make the DLL log to `%LOCALAPPDATA%\AeTint\menu.log`; the plugin logs to `loader.log`.

## FAQ

<details>
<summary><b>Why is there an AeTint icon in the system tray / an <code>AeTintWatchdog.exe</code> in Task Manager?</b></summary>

That's the **menu watchdog**. It's optional and **off by default**:

- Normally the menus and title bar are painted by the **`AeTint.aex` plugin**, which After Effects loads by itself at startup. Nothing runs in the background in that case.
- If you turn on **Watchdog for AE without the plugin** in AeTint's settings (the gear), versions that don't have the plugin yet (one you haven't applied a theme to, or a newly installed one) still get their menus painted. You can also make it start with Windows.
- The tray icon is there so it's clear what that process is. Double-click it to open AeTint; right-click → **Stop** to close it.

To make it go away for good, turn the option off, or select every After Effects version and press **Apply theme** once so they all have the plugin.
</details>

<details>
<summary><b>Does the watcher slow my PC down?</b></summary>

No. It doesn't poll: it sleeps until Windows reports that a window appeared, checks in microseconds whether it belongs to After Effects, and goes back to sleep. Measured over 25 minutes it used **0.22 s of CPU in total** and ~13 MB of RAM. Windows delivers those notifications asynchronously, so it can't hold up other programs.
</details>

<details>
<summary><b>What is <code>AeTint.aex</code> in my After Effects <code>Plug-ins</code> folder?</b></summary>

A tiny general plugin (AEGP) whose only job is to load `aetint_menu.dll` from AeTint's install folder when After Effects starts, so the menus are themed from the very first frame without injection or a background process. It reads the DLL's location from `%LOCALAPPDATA%\AeTint\dll_path.txt`, which AeTint updates every time it opens. **Restore** and the uninstaller remove it. It doesn't show up in *Manage Effects* because it isn't an effect.
</details>

<details>
<summary><b>Why does it ask for administrator permission?</b></summary>

After Effects lives in `C:\Program Files`, which only administrators can write to. The first **Apply theme** asks once, writes the themed files and gives your user permission to update **those specific files** later, so it doesn't ask again. Installing AeTint itself never needs admin: it goes to `%LOCALAPPDATA%\Programs\AeTint`.
</details>

<details>
<summary><b>Where does AeTint keep my data?</b></summary>

| Path | What |
|---|---|
| `%LOCALAPPDATA%\Programs\AeTint` | The app (installer) |
| `%LOCALAPPDATA%\AeTint\config.json` | Your palettes, language and options |
| `%LOCALAPPDATA%\AeTint	hemes.json` | **My themes** |
| `%LOCALAPPDATA%\AeTint\originals` | Backups of Adobe's original files — needed by **Restore** |
| `%LOCALAPPDATA%\AeTint\splash.png` / `.jpg` | A copy of the image you picked for the splash screen |
| `%LOCALAPPDATA%\AeTintetint.log` | What AeTint did each time you applied or restored, with full error messages |
| `%LOCALAPPDATA%\AeTint\menu.json` | Menu and title bar colours read live by the DLL |
</details>

<details>
<summary><b>After Effects updated and the theme is gone</b></summary>

Updates replace Adobe's files with new, unthemed ones. Open AeTint and press **Apply theme** again; it detects the new files as originals and backs them up first.
</details>

<details>
<summary><b>My antivirus flagged AeTint</b></summary>

The fallback watcher loads a DLL into After Effects, which some antivirus heuristics dislike. The plugin path (`AeTint.aex`) avoids that. All of AeTint is open source and built by GitHub Actions from this repository.
</details>

<details>
<summary><b>How do I undo everything?</b></summary>

Press **Restore** in AeTint, or uninstall it from **Settings → Apps** with *Restore After Effects to its original colours* enabled. Both put Adobe's files back and remove the plugin.
</details>

## Known limitations

- On Windows 11, the light menu outline can take a moment to pick up the theme colour.
- Light/dark switching for menus follows AE's saved preference, so it may lag a few seconds behind the change.
- Hand-picked timeline colours apply to the dark brightnesses only.
- After Effects 2020: some context-menu submenus (like *Import ▸* in the Project panel) keep a dark greenish background instead of the theme.

## Roadmap

**Next up**

- [ ] **Re-apply after After Effects updates** — notice when an update replaced the themed files and offer a one-click *Reapply* (with a heads-up inside AE).
- [ ] **Label colours** — match AE's 16 label colours to the theme, or pick them by hand.
- [ ] **A different theme per version** — e.g. one palette for 2026 and another for 2027.
- [ ] **Older menus** — theme the context-menu submenus that After Effects 2020 still leaves grey/green.

**Later**

- [ ] **Premiere Pro and Media Encoder** — they share `dvaui.dll` and Win32 menus with After Effects.
- [ ] **Theme import from editors** — turn a VS Code or terminal colour scheme into an AeTint theme.
- [ ] **Verify every version in a running copy** — 2020–2023 and 2025 are checked against their files; 2019 and earlier aren't supported yet.

**Done**

- [x] **Light and sharp** — CPU renderer (~35 MB of RAM, no GPU), crisp at any display scaling *(v0.4.0)*.
- [x] **After Effects 2020–2022** *(v0.4.0)*.
- [x] **HSL colour picker, more presets and an optional watchdog** *(v0.4.0)*.
- [x] **Export / import themes** — share a theme as a `.aetint` file and open it with a double-click *(v0.3.1)*.
- [x] **Custom splash screen** *(v0.3.1)*; Splash tab and smart framing *(v0.4.3)*; 12 designs, palette backgrounds and a live preview *(v0.4.5)*.

Ideas and requests are welcome in [Issues](https://github.com/xjuanfxx/AeTint/issues).

## Credits

- Built with [Slint](https://slint.dev) (software renderer) and Rust.
- Fonts: [Inter](https://rsms.me/inter/), [Archivo](https://github.com/Omnibus-Type/Archivo) and [JetBrains Mono](https://www.jetbrains.com/lp/mono/) — SIL Open Font License (`ui/fonts`).
- Palettes from [Catppuccin](https://catppuccin.com), [Tokyo Night](https://github.com/enkia/tokyo-night-vscode-theme), [Rosé Pine](https://rosepinetheme.com), [Nord](https://www.nordtheme.com), [Gruvbox](https://github.com/morhetz/gruvbox), [Dracula](https://draculatheme.com), [One Dark](https://github.com/atom/atom/tree/master/packages/one-dark-ui), [Monokai](https://monokai.pro), [Solarized](https://ethanschoonover.com/solarized/), [GitHub Primer](https://primer.style), [Everforest](https://github.com/sainnhe/everforest), [Kanagawa](https://github.com/rebelot/kanagawa.nvim) and [Ayu](https://github.com/ayu-theme/ayu-colors).
- The `dvaui.dll` colour-table approach was inspired by Nothi Theme; AeTint is an independent implementation.
- Colour maths in [OKLab / OKLCh](https://bottosson.github.io/posts/oklab/) by Björn Ottosson.
- Thanks to everyone who reported bugs and suggested features (the HSL picker and the Tint menu & title switch came from users).

AeTint is not affiliated with or endorsed by Adobe. After Effects is a trademark of Adobe Inc.

## License

[GPL-3.0](LICENSE)
