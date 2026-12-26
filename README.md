# Mortyr port (PS Vita and PC)

An engine written in Rust that runs the 1999 first-person shooter *Mortyr 2093-1944* on the
PlayStation Vita and on Windows, using the data files from your own copy of the game.

> **Unofficial fan project, not affiliated with the rights holders. No game data is included: you
> need your own original CD.** *Mortyr* and its artwork, sounds and levels belong to their owners.
> Please do not ask for or post game files here.

## Status

- All 42 levels load, and the single-player campaign rules are in: weapons, items, enemies, doors,
  lifts, triggers, menus, saves and the CD videos.
- **PC:** Windows 10/11, 64-bit.
- **PS Vita:** installs and runs on a real console. Performance and the whole campaign have not
  been tested there yet.
- Not included: multiplayer and loading saves made by the original game.

## Install on PS Vita

### What you need (one time)

- A Vita that runs homebrew (HENkaku / h-encore / Ensō) with **VitaShell**.
- **Enable Unsafe Homebrew** turned on in *Settings > HENkaku Settings*.
- `libshacccg.suprx`, the shader compiler, in `ur0:data/`. The ShaRKBR33D homebrew installs it.
  Many ports need it, so you may have it already.
- Your original *Mortyr* CD.

### Steps

1. **On your PC:** download `mortyr.vpk` from the [Releases](../../releases) page, and take `MAIN.HAL`
   from the `Data` folder of your CD.
2. **Connect the Vita:** open VitaShell and press **Select** to start USB or FTP mode.
3. **Copy the game data:** create the folder `ux0:data/mortyr/` and put `MAIN.HAL` in it, so the
   file is at `ux0:data/mortyr/MAIN.HAL`. The `.AVI` files from the same CD folder are optional
   (intro and ending videos) and go in the same place.
4. **Copy the installer:** put `mortyr.vpk` anywhere on the memory card, for example `ux0:VPK/`.
5. **Install:** in VitaShell, select `mortyr.vpk`, press **Cross**, choose *Install* and accept the
   extended permissions warning.
6. **Play:** go back to the home screen and tap the **MORTYR port** bubble.

The VPK is only the installer: after step 5 you can delete it. If the game does not start, or
says it cannot find its data, check that the file is exactly `ux0:data/mortyr/MAIN.HAL` and look at
`ux0:data/mortyr/log.txt`.

## Install on PC

1. Download `mortyr-pc-v1.1.zip` from the [Releases](../../releases) page and extract it to a folder.
2. Copy `MAIN.HAL` (and, if you like, the `.AVI` files) from the `Data` folder of your CD into the
   same folder as `mortyr.exe`.
3. Double-click `mortyr.exe`. If Windows reports a missing `VCRUNTIME140.dll`, install the
   Microsoft Visual C++ Redistributable (x64).

## Controls

| action | PS Vita | PC keyboard and mouse | PC gamepad |
|---|---|---|---|
| move / look | left stick / right stick | WASD or arrows / mouse | left stick / right stick |
| fire | R | left button | RT |
| kick | Triangle | right button or X | LT |
| jump | Cross | Space | A |
| crouch | Circle | C | B |
| use item | Square | Enter | X |
| change weapon | D-pad up / down | 1 to 9, mouse wheel | Y |
| choose item | D-pad left / right | [ and ] | LB / RB |
| zoom | L | Tab | D-pad up |
| walk slowly | tilt the stick a little | Shift | click left stick |
| flashlight | Select | L | |
| night vision, infrared, jetpack | choose the item, then Square | N, I, J | choose the item, then X |
| menu | Start | Esc | Start |

With the jetpack on, hold jump on the Vita, or V on the PC, to rise. PC keys can be changed in
*options > customize controls*.

## Build from source

The code comments, scripts and [docs](docs) are in Portuguese.

**PC** (Windows, Rust stable with the MSVC toolchain):

1. Download `SDL2-devel-2.32.10-VC.zip` from the [SDL releases](https://github.com/libsdl-org/SDL/releases/tag/release-2.32.10) and extract it to `third_party/`, giving `third_party/SDL2-2.32.10/`.
2. Run `cargo build --release -p mortyr-pc`, or `powershell -ExecutionPolicy Bypass -File empacotar.ps1` to make the zip in `release/`.

**PS Vita** (on Windows, Rust nightly with `rust-src`, and `cargo install cargo-vita`):

1. Run `python baixar-vitasdk.py` (Python 3.12 or newer) to get VitaSDK, vitaGL and the other libraries in `vitasdk/`.
2. Build SDL2 with the vitaGL backend, as shown in [docs/12-vita.md](docs/12-vita.md).
3. Run `powershell -ExecutionPolicy Bypass -File empacotar-vita.ps1` to make `release/mortyr.vpk`.

**Tests:** `cargo test --release`. Tests that need the game read `MAIN.HAL` from the repository
root, or from the path in `MORTYR_MAIN_HAL`, and are skipped when it is missing.

| crate | contents |
|---|---|
| `mortyr-formats` | readers for the game's file formats, and the video decoders |
| `mortyr-engine` | game rules, physics, AI, sound mixer and the OpenGL ES 2.0 renderer |
| `mortyr-pc` | the program itself (SDL2), for both PC and Vita |
| `mortyr-tools` | command-line tools to inspect your own `MAIN.HAL` |

## How it was made

The file formats and game rules were worked out by studying the data files and the behaviour of the
original program, including analysis of its executable. Comments and docs cite addresses in
`Mortyr.exe` 1.10 as references. The code is a new implementation in Rust, and no code from the
original was copied into it.

This project was made with the help of AI: [Claude Code](https://claude.com/claude-code), by Anthropic.

## Licence

GPL-3.0-or-later: see [LICENSE](LICENSE). Third-party components and their notices are in
[THIRD-PARTY-LICENSES.md](THIRD-PARTY-LICENSES.md).
