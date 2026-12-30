<p align="center">
  <a href="https://xjuanfxx.github.io/AeTint/">
    <img src="docs/og-card.png" alt="AeTint: theme every corner of After Effects. Panels, timeline, menus, title bar and splash screen, recoloured from one palette." width="100%">
  </a>
</p>

<p align="center">
  <a href="https://github.com/xjuanfxx/AeTint/releases/latest"><img src="https://img.shields.io/github/v/release/xjuanfxx/AeTint?style=for-the-badge&label=Download&labelColor=7A80C2&color=1E1E2E" alt="Download the latest release"></a>
  <a href="https://xjuanfxx.github.io/AeTint/"><img src="https://img.shields.io/badge/Website-1E1E2E?style=for-the-badge" alt="Website"></a>
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-7A80C2?style=for-the-badge&labelColor=1E1E2E" alt="Windows 10 and 11">
  <img src="https://img.shields.io/badge/After%20Effects-2020%E2%80%932027-7A80C2?style=for-the-badge&labelColor=1E1E2E" alt="After Effects 2020 to 2027">
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-GPL--3.0-7A80C2?style=for-the-badge&labelColor=1E1E2E" alt="GPL-3.0 license"></a>
</p>

<h3 align="center">Pick six colours. After Effects wears them everywhere.</h3>

<p align="center">
  Even where other theming tools can't reach: the time navigator, the Home screen,<br>
  the File / Edit… menus, the title bar and the splash screen.
</p>

<p align="center">
  <b>New in 0.5:</b> experimental themes for <a href="#premiere-pro-media-encoder-and-photoshop">Premiere Pro, Media Encoder and Photoshop 2026</a>.
</p>

<p align="center">
  <a href="#quick-start">Quick start</a> ·
  <a href="#features">Features</a> ·
  <a href="#included-themes">Themes</a> ·
  <a href="#splash-screens">Splash screens</a> ·
  <a href="#compatibility">Compatibility</a> ·
  <a href="#how-it-works">How it works</a> ·
  <a href="#faq">FAQ</a>
</p>

<br>

<p align="center">
  <img src="docs/app-dark.png" alt="AeTint with the Catppuccin Mocha palette" width="49%">
  <img src="docs/app-light.png" alt="AeTint editing the light palette" width="49%">
</p>

## Quick start

1. **Download** `AeTint-Setup.exe` from the [latest release](https://github.com/xjuanfxx/AeTint/releases/latest) and run it. No administrator rights needed.
2. **Close After Effects**, open AeTint and pick a theme, or set your own colours.
3. Tick your versions under **Install to** and press **Apply theme**. Windows asks for permission the first time, because After Effects lives in `Program Files`.

Open After Effects and that's it. Changed your mind? **Restore** brings back Adobe's look.

> [!IMPORTANT]
> After Effects updates replace Adobe's files with new, unthemed ones. AeTint notices it and offers **Reapply**, which puts back the theme each version had.

<details>
<summary><b>More about installing, updating and uninstalling</b></summary>
<br>

- AeTint installs for your user in `%LOCALAPPDATA%\Programs\AeTint`, with Start menu and desktop shortcuts.
- It checks GitHub for new releases when it opens. When there is one, an **Update** badge appears next to the logo. Running a newer setup updates it in place.
- Uninstall it from **Settings → Apps**. The uninstaller can restore your Adobe apps to their original colours and, if you want, delete your settings and saved themes.
- Prefer a portable copy? `AeTint-windows-x64.zip` has the same four files. Keep them together.
</details>

## Features

<table>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/app-picker.png" alt="The HSL colour picker open over the preview">
      <h3>One palette, everywhere</h3>
      Background, panels, frames, fields, text and accent drive hundreds of Adobe greys, so every in-between shade follows your palette. Choose with an HSL picker or type the hex code, and watch it live on a preview of After Effects.
    </td>
    <td width="50%" valign="top">
      <img src="docs/app-splash.png" alt="The Splash tab with a live preview of the Prism design">
      <h3>Your own splash screen</h3>
      Use any PNG or JPG, or one of three backgrounds drawn from your palette. There are 26 designs, and <b>Duotone</b> repaints the image in your colours. AeTint frames the most interesting part on its own, or click the image to choose.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/app-themes.png" alt="My themes with four saved palettes">
      <h3>Save and share themes</h3>
      Keep your palettes in <b>My themes</b> and switch with one click. Export one as an <code>.aetint</code> file: whoever gets it double-clicks it and it opens in AeTint. You can also import a colour scheme from VS Code, Windows Terminal or iTerm2.
    </td>
    <td width="50%" valign="top">
      <p align="center"><img src="docs/menus.png" alt="The Effect menu with the theme applied" width="56%"></p>
      <h3>Menus that actually match</h3>
      Menu bar, dropdowns, long multi-column menus like <i>Effect</i>, borders, separators, hover and the title bar. All of them follow your palette.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/ae-style.webp" alt="Glass Layer menu with icons and a glass title bar, in AeTint's test window">
      <h3>AE style: glass menus and title bar <sup>new, experimental</sup></h3>
      <b>Glass menus</b> let through a soft blur of what's behind them. <b>Menu icons</b> put one next to each option. The <b>title bar</b> comes in flat or glass, with buttons in your theme's colours.
    </td>
    <td width="50%" valign="top">
      <img src="docs/app-style.png" alt="The AE Style tab with its three switches and the live preview">
      <h3>Only if you want it</h3>
      Each style has its own switch in the <b>AE STYLE</b> tab, all off by default, and the preview shows it first. They only change After Effects and need <b>Tint menu &amp; title</b> on. The title bar changes right away; for the menus, restart After Effects.
    </td>
  </tr>
</table>

- **A theme per version.** Tick only the versions you want and each one keeps its own theme, menus included. The list shows which one it has, and one click loads it back.
- **Survives updates.** When Adobe replaces the themed files, AeTint tells you, even from inside the program, and **Reapply** puts every theme back.
- **Dark and light.** Every theme has both palettes. Switch brightness in After Effects and the menus and title bar follow. The light one is for AE 2025 and newer.
- **Safe by design.** Originals are backed up before anything changes, and nothing is written if a file doesn't look the way AeTint expects.
- **Light on your PC.** About 35 MB of RAM, no GPU use and ~0 % CPU in the background.
- **Clear feedback.** The status line says what happened. If something fails, click the message for the full log or press **Retry**.
- **Timeline touches.** The playhead and keyframes follow your accent, and you can set the navigator and work area by hand.
- **English and Spanish**, with sharp text at any display scaling.

## Included themes

Fifteen to start from, each with a dark and a light palette.

<p align="center">
  <img src="docs/themes.webp" alt="The 15 included themes, each shown half dark and half light: Catppuccin Mocha, Tokyo Night, Rosé Pine, Nord, Gruvbox, Dracula, One Dark, Monokai, Solarized, GitHub, Everforest, Kanagawa, Ayu, Graphite and AE original" width="100%">
</p>

## Splash screens

One image, 26 ways to show it, sorted into four groups. The panel and the logo follow your palette in all of them.

<p align="center">
  <img src="docs/splash-designs.webp" alt="The 26 splash designs. Simple: Fade, Full, Slant, Curve, Wave, Torn paper. Frames: Frame, Photos, Neon, Arch, Fold, Film strip, CRT. Shapes: Echo, Slats, Louvers, Capsules, Pixels, Halftone, Hexagons. Effects: Liquid glass, Frosted, Prism, Speed, Glitch, Dither." width="100%">
</p>

## Compatibility

| Version | Panels & timeline | Home screen | Menus & title bar |
|---|:---:|:---:|:---:|
| After Effects 2027 | ✅ tested | ✅ tested | ✅ |
| After Effects 2026 | ✅ tested (26.5) | ✅ tested | ✅ tested |
| After Effects 2025 | ✅ tested (25.6) | ✅ tested | ✅ tested |
| After Effects 2024 | ✅ tested (24.6) | ✅ tested | ✅ tested |
| After Effects 2023 | ✅ tested (23.6) | ➖ | ✅ tested |
| After Effects 2022 | 🟡 files checked (22.6) | ➖ | ✅ |
| After Effects 2021 | 🟡 files checked (18.4) | ➖ | ✅ |
| After Effects 2020 | ✅ tested (17.7) | ➖ | ✅ tested |
| 2019 and earlier | ❔ | ➖ | ✅ |

*Files checked* means AeTint reads and themes that version's `dvaui.dll` and `AfterFXLib.dll` correctly, but it hasn't been tried inside a running copy yet.

After Effects 2024 and earlier still use Adobe's older interface: most of its colours live in XML themes inside `AfterFXLib.dll` (with a brightness slider instead of three modes), and its Home screen is the copy shared with other Adobe apps in `Common Files` (Photoshop, Illustrator or Premiere use it too when it's newer than their own, so it would follow your After Effects palette). AeTint handles both interfaces.

Menus and the title bar belong to Windows, so they work with any version.

### Premiere Pro, Media Encoder and Photoshop

Experimental. They appear under **Install to** when you have them, and AeTint only touches the ones you tick.

| Program | Panels | Home screen | Menus & title bar | Splash screen |
|---|:---:|:---:|:---:|:---:|
| Premiere Pro 2026 | ✅ tested (26.5) | ✅ tested | ✅ dark only | ✅ tested |
| Media Encoder 2026 | ✅ tested (26.5) | ➖ | ✅ tested | ✅ tested |
| Photoshop 2026 | ✅ tested (27.11) | ✅ tested | ✅ tested | ✅ tested |

<p align="center">
  <img src="docs/app-photoshop.png" alt="The Photoshop preview in AeTint, with the Neutral canvas switch" width="80%">
</p>

Newer versions are listed too, but nobody has tried them yet. Good to know before you apply:

- **Premiere Pro** keeps its colours inside its own `.exe`, so AeTint has to change that file. The backup takes about 750 MB of disk.
- **Media Encoder**'s `.exe` only changes if you choose a splash screen, and it loses Adobe's digital signature until you restore.
- **Photoshop**: `Photoshop.exe` is never changed. If you edit colour, **Neutral canvas** keeps the area around your image a plain grey.

## How it works

Each part of After Effects keeps its colours somewhere different, so AeTint has a way in for each one.

| Area of After Effects | Where the colour lives | How AeTint changes it | Lasts |
|---|---|---|---|
| Panels, buttons, fields, lists | `dvaui.dll` — colour tables per brightness | Rewrites the numbers in place (same file size) | Until you restore |
| Timeline: time navigator, ruler, work area, playhead, layer bars, graph editor | `AfterFXLib.dll` — the `AE-SPECTRUM-COLORTHEMES` table (~120 colours) and, up to 2024, the XML colour themes | Rewrites them in place (same file size) | Until you restore |
| Home screen | UXP plugin `com.adobe.ccx.start` — Spectrum stylesheets | Recolours only the rules for each brightness | Until you restore |
| Splash screen | PNG images inside Adobe's files | Replaces them with yours | Until you restore |
| File / Edit… menus, dropdowns, title bar | Windows (Win32 menus + DWM) | `aetint_menu.dll`, loaded by the `AeTint.aex` plugin | While AE is open |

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
- with **AE style** on, draws the glass (a blurred capture of what's behind each menu), the icons and the custom title bar;
- reads AE's *User Interface Brightness* preference to pick the dark or light colours, and reloads `%LOCALAPPDATA%\AeTint\menu.json` live.

If an installed AE version doesn't have the plugin, you can turn on the optional fallback watchdog in AeTint's settings (off by default). It runs as `AeTintWatchdog.exe`, sleeps until Windows reports a new window and only acts on After Effects. While it runs it shows the AeTint icon in the system tray (double-click opens AeTint; right-click lets you stop it).
</details>

<details>
<summary><b>Premiere Pro, Media Encoder and Photoshop</b></summary>

- **Premiere Pro** and **Media Encoder** share After Effects' interface framework. Media Encoder has its own `dvaui.dll`; Premiere carries the same tables inside `Adobe Premiere Pro.exe`.
- **Photoshop** also has `dvaui.dll`, but most of its colours are in `Required/UIColors.txt` (about 280 named colours in four brightnesses), `AdobeOwl.dll` (frame, tabs and title bar) and `Required/UXP/host-theme.css` (UXP panels).
- The menus are painted by the same `aetint_menu.dll`, loaded at startup by `AeTint.prm` (Premiere, Media Encoder) or `AeTint.8li` (Photoshop). It asks Media Encoder and Photoshop whether they are in a light theme, so the menus follow the change right away.
</details>

<details>
<summary><b>Originals and safety</b></summary>

AeTint always themes **from the original file**, never on top of a theme:

- a clean file is used as-is and backed up to `%LOCALAPPDATA%\AeTint\originals`;
- a file AeTint wrote is rebuilt from that backup;
- a file themed by another tool is rebuilt from its saved original, or left alone with a clear error;
- a file Adobe has updated is treated as a new original.

Everything is located by name, not by fixed offsets, so different builds work as long as Adobe keeps the format. Every written file is verified byte for byte.
</details>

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

A tiny general plugin (AEGP) whose only job is to load `aetint_menu.dll` from AeTint's install folder when After Effects starts, so the menus are themed from the very first frame without injection or a background process. It reads the DLL's location from `%LOCALAPPDATA%\AeTint\dll_path.txt`, which AeTint updates every time it opens. **Restore** and the uninstaller remove it. It doesn't show up in *Manage Effects* because it isn't an effect. Premiere Pro and Media Encoder get the same thing as `AeTint.prm`, and Photoshop as `AeTint.8li`.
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
| `%LOCALAPPDATA%\AeTint\themes.json` | **My themes** |
| `%LOCALAPPDATA%\AeTint\originals` | Backups of Adobe's original files — needed by **Restore** |
| `%LOCALAPPDATA%\AeTint\splash.png` / `.jpg` | A copy of the image you picked for the splash screen |
| `%LOCALAPPDATA%\AeTint\aetint.log` | What AeTint did each time you applied or restored, with full error messages |
| `%LOCALAPPDATA%\AeTint\menu.json` | Menu and title bar colours read live by the DLL |
</details>

<details>
<summary><b>After Effects updated and the theme is gone</b></summary>

Updates replace Adobe's files with new, unthemed ones. A message inside After Effects tells you when that happens. Close it, open AeTint and press **Reapply**: it backs up the new files and puts back the theme that version had.
</details>

<details>
<summary><b>My antivirus flagged AeTint</b></summary>

The fallback watcher loads a DLL into After Effects, which some antivirus heuristics dislike. The plugin path (`AeTint.aex`) avoids that. All of AeTint is open source and built by GitHub Actions from this repository.
</details>

<details>
<summary><b>How do I undo everything?</b></summary>

Press **Restore** in AeTint, or uninstall it from **Settings → Apps** with *Restore Adobe apps to their original colours* enabled. Both put Adobe's files back and remove the plugin.
</details>

## Known limitations

- On Windows 11, the light menu outline can take a moment to pick up the theme colour.
- Light/dark switching for menus follows AE's saved preference, so it may lag a few seconds behind the change.
- Hand-picked timeline colours apply to the dark brightnesses only.
- After Effects 2020: some context-menu submenus (like *Import ▸* in the Project panel) keep a dark greenish background instead of the theme.
- AE style: tested in After Effects 2026 on Windows 11. It hasn't been tried yet on a real Windows 10 PC or in older versions of After Effects.
- Premiere Pro: the menus and title bar always use the dark palette, because Premiere doesn't say when it's in light mode.
- Photoshop: the Libraries panel stays grey, the menus open slightly slower than without AeTint, and the splash screen keeps Adobe's artist credit and names.

## Roadmap

**Next up**

- [ ] **Label colours** — match AE's 16 label colours to the theme, or pick them by hand.
- [ ] **Older menus** — theme the context-menu submenus that After Effects 2020 still leaves grey/green.

**Later**

- [ ] **Take Premiere Pro, Media Encoder and Photoshop out of experimental** — more versions, and the parts that still stay grey.
- [ ] **Verify every version in a running copy** — 2021 and 2022 are checked against their files; 2019 and earlier aren't supported yet.

<details>
<summary><b>Done</b></summary>
<br>

- [x] **AE style**: glass menus, menu icons and a custom title bar, experimental *(v0.5.1)*.
- [x] **Premiere Pro, Media Encoder and Photoshop 2026**, experimental *(v0.5.0)*.
- [x] **Reapply after an Adobe update**, with a notice inside the program *(v0.5.0)*.
- [x] **A different theme per version** *(v0.5.0)*.
- [x] **Theme import from VS Code, Windows Terminal and iTerm2** *(v0.5.0)*.
- [x] **Light and sharp** — CPU renderer (~35 MB of RAM, no GPU), crisp at any display scaling *(v0.4.0)*.
- [x] **After Effects 2020–2022** *(v0.4.0)*.
- [x] **HSL colour picker, more presets and an optional watchdog** *(v0.4.0)*.
- [x] **Export / import themes** — share a theme as a `.aetint` file and open it with a double-click *(v0.3.1)*.
- [x] **Custom splash screen** *(v0.3.1)*; Splash tab and smart framing *(v0.4.3)*; 12 designs, palette backgrounds and a live preview *(v0.4.5)*; see-through Liquid glass *(v0.4.7)*; 14 more designs, sorted into groups *(v0.4.8)*.
</details>

Ideas and requests are welcome in [Issues](https://github.com/xjuanfxx/AeTint/issues).

## Development

```text
src/                 the app: colour engine, PE parsing, dvaui / AfterFXLib / UXP / Photoshop rewriters, installer
ui/app.slint         the interface
crates/menuhook      aetint_menu.dll — menus and title bar inside After Effects
crates/loader        aetint_loader.dll → AeTint.aex — the startup plugin
crates/loader-pr     aetint_loader_pr.dll → AeTint.prm / AeTint.8li — the same for Premiere, Media Encoder and Photoshop
crates/menutest      a Win32 test window with AE-like menus
crates/setup         AeTint-Setup.exe — installer, updater and uninstaller (Direct2D)
```

```bash
cargo test --workspace
target\release\AeTint.exe --dry-run out-folder        # build themed files into a folder, install nothing
target\release\menutest.exe --open --menu 4 --dll target\release\aetint_menu.dll
```

Create `%LOCALAPPDATA%\AeTint\debug.flag` to make the DLL log to `%LOCALAPPDATA%\AeTint\menu.log`; the plugin logs to `loader.log`.

### Build it yourself

You need [Rust](https://rustup.rs).

```bash
git clone https://github.com/xjuanfxx/AeTint.git
cd AeTint
cargo build --release --workspace --exclude aetint_setup
cargo build --release -p aetint_setup   # the installer embeds the files built above
```

Everything ends up in `target\release`. Keep these four files together:

| File | What it is |
|---|---|
| `AeTint.exe` | The app |
| `aetint_menu.dll` | Paints the menus and title bar inside the Adobe apps |
| `aetint_loader.dll` | Installed into AE as `AeTint.aex` — loads the DLL above when AE starts |
| `aetint_loader_pr.dll` | The same for Premiere Pro and Media Encoder (`AeTint.prm`) and Photoshop (`AeTint.8li`) |

## Credits

- Built with [Slint](https://slint.dev) (software renderer) and Rust.
- Fonts: [Inter](https://rsms.me/inter/), [Archivo](https://github.com/Omnibus-Type/Archivo) and [JetBrains Mono](https://www.jetbrains.com/lp/mono/) — SIL Open Font License (`ui/fonts`).
- Palettes from [Catppuccin](https://catppuccin.com), [Tokyo Night](https://github.com/enkia/tokyo-night-vscode-theme), [Rosé Pine](https://rosepinetheme.com), [Nord](https://www.nordtheme.com), [Gruvbox](https://github.com/morhetz/gruvbox), [Dracula](https://draculatheme.com), [One Dark](https://github.com/atom/atom/tree/master/packages/one-dark-ui), [Monokai](https://monokai.pro), [Solarized](https://ethanschoonover.com/solarized/), [GitHub Primer](https://primer.style), [Everforest](https://github.com/sainnhe/everforest), [Kanagawa](https://github.com/rebelot/kanagawa.nvim) and [Ayu](https://github.com/ayu-theme/ayu-colors).
- The `dvaui.dll` colour-table approach was inspired by Nothi Theme; AeTint is an independent implementation.
- Colour maths in [OKLab / OKLCh](https://bottosson.github.io/posts/oklab/) by Björn Ottosson.
- Thanks to everyone who reported bugs and suggested features (the HSL picker and the Tint menu & title switch came from users).

AeTint is not affiliated with or endorsed by Adobe. After Effects, Premiere Pro, Media Encoder and Photoshop are trademarks of Adobe Inc.

## License

[GPL-3.0](LICENSE)
