# Attribution

Everything in HyperSpace that comes from someone else is listed here, with where it lives, so it
can be replaced cleanly once the prototype has proven itself. HyperSpace's own code is
MIT: see [LICENSE](LICENSE). A finished build carries THIRD-PARTY.txt, the full list with every licence's text, made
by `cargo xtask licences`.

## ArtCraft / Storytold (prototype borrowings, to be swapped)

| What | Where it is used | Source | Licence | Swap-out plan |
|---|---|---|---|---|
| (Replaced 2026-12-17) The `craft.artcraft` suite theme, which coloured the editor chrome during the prototype | - | storytold/craft-libs `crates/theme` | MIT OR Apache-2.0 | Done: `crates/ui-egui/src/theme.rs` now holds HyperSpace's own chrome tokens from the Visual Design & Style Guide, and the craft-theme dependency is gone |
| UI shell patterns: toolbar, left/right panels, status bar, command-driven menus | `crates/ui-egui/src/app.rs` (re-implemented, no code copied) | figcraft and deckcraft `crates/ui-egui` | MIT OR Apache-2.0 | Patterns only; nothing to remove |
| The `spec!(id, label, params, history, run)` command registry pattern | `crates/engine/src/cmd.rs` (re-implemented) | [storytold/figcraft](https://github.com/storytold/figcraft) `crates/engine/src/cmd.rs` | MIT OR Apache-2.0 | Pattern only |
| Auto Layout model names (`Sizing` Fixed/Hug/Fill, `MainAlign`, `CrossAlign`, padding order) | `crates/doc/src/widget.rs` | figcraft `crates/doc/src/props.rs` | MIT OR Apache-2.0 | Pattern only |
| How installed fonts are found and matched: which tables to read, other names of a family, slant told by the style's name, looking again when a folder changed; a list with the document's and the last used fonts first, and another font for a missing one | `crates/format/src/font.rs`, `crates/engine/src/fonts.rs`, `crates/ui-egui/src/fonts.rs` (written anew) | [storytold/craft-libs](https://github.com/storytold/craft-libs) `crates/font-catalog`, `crates/font-manager` | MIT OR Apache-2.0 | Patterns only. The catalogue itself needs a second, newer copy of skrifa beside egui's |
| How tables are found in a PDF from where letters and lines stand: drawn cells first, then left edges that several short pieces share | `crates/pdf/src/tables.rs` (written anew, for data that is to be taken in) | [storytold/pdfcraft](https://github.com/storytold/pdfcraft) | MIT OR Apache-2.0 | Idea only |
| Master/layout, section and transition concepts | `crates/doc/src/stack.rs` | [storytold/deckcraft](https://github.com/storytold/deckcraft) `crates/model` | MIT OR Apache-2.0 | Pattern only |

No ArtCraft icons, fonts, images or brand assets are bundled. The interface uses egui's default
fonts (below) and text glyphs for its few symbols.

## Used when it is on the computer, and not included

| What | Use | Licence |
|---|---|---|
| [AutoHotkey](https://www.autohotkey.com) and [AutoHotkey_H](https://github.com/HotKeyIt/ahkdll-v1-release) | started as a program beside HyperSpace, to ask about other programs and their windows, to move those, to hear shortcuts, and for a stack's own calls. The scripts it is given (`crates/host-desktop/src/ahk`) are HyperSpace's own | GPL-2.0 |

## Libraries (linked, not vendored)

| Crate | Use | Licence |
|---|---|---|
| craft-geom, craft-zip, craft-mcp-server, craft-png, craft-xml, craft-xls, craft-xlsx (storytold/craft-libs) | geometry, ZIP safety checks, the MCP server, PNG pictures, XML, Excel's files | MIT OR Apache-2.0 |
| kurbo 0.13 (craft-libs' vendored copy) | geometry types | MIT OR Apache-2.0 |
| craft-pdf (storytold/craft-libs) with Krilla 0.8 and Hayro 0.7 (its vendored copies) | PDFs: written with letters as letters, and read for their tables; the editor and `stack-cli` only. Hayro brings the Foxit fonts and Adobe's character maps along, which it needs to know what letters mean | MIT OR Apache-2.0; the fonts and maps BSD-3-Clause |
| harfrust 0.12 | which sign of a font each letter is, for a page of a PDF (egui's own shaper) | MIT |
| egui, eframe 0.37 | the desktop UI | MIT OR Apache-2.0 |
| serde, serde_json, thiserror, log, clap | data, errors, CLI | MIT OR Apache-2.0 |
| zip 9.8.2 | the `.stack` container | MIT |
| skrifa 0.44 | whether a font can be read, before egui is given it (egui's own reader) | MIT OR Apache-2.0 |
| rfd 0.17 | native open/save dialogs (editor only) | MIT |
| rusqlite 0.41 with libsqlite3-sys (bundled) | the stack's `data.sqlite`. SQLite itself is C, compiled in; its code is in the public domain. The one C component | MIT; SQLite: public domain |
| ureq 3, rustls 0.23, ring 0.17, webpki-roots 1 | HTTP requests over TLS | MIT OR Apache-2.0; rustls Apache-2.0 OR ISC OR MIT; ring Apache-2.0 AND ISC; webpki-roots CDLA-Permissive-2.0 (Mozilla's root certificates) |
| chrono 0.4 | versions' times by the person's clock | MIT OR Apache-2.0 |
| trash 5.2 | the Recycle Bin, for versions thrown away | MIT |
| keyring 3.6 | keys and passwords in Windows Credential Manager | MIT OR Apache-2.0 |
| rodio 0.23, cpal 0.18 | sound output | rodio MIT OR Apache-2.0; cpal Apache-2.0 |
| hound 3.5, lewton 0.10, claxon 0.4 | WAV, Ogg Vorbis and FLAC decoding, chosen over rodio's default Symphonia decoders to keep those permissive | hound Apache-2.0; lewton MIT OR Apache-2.0; claxon Apache-2.0 |
| symphonia 0.5 (core, metadata, bundle-mp3 only) | MP3 decoding (chosen on 2026-12-14). MPL-2.0 is file-level copyleft: HyperSpace may link it freely; changes to Symphonia's own files would have to be published. None are changed | MPL-2.0 |

egui's default fonts (compiled into `epaint`) keep their own licences (OFL / Apache-2.0 / Ubuntu
Font Licence); see that crate.

## Inspiration (no code or assets used)

Apple HyperCard; LiveCode Community (the Message Box, the message path); Decker (John Earnest);
WyldCard (Matt DeFano); Breadboard; Scrappy (Pontus Granström, John Chang); BrowserCard (Andreas
Rozek, MCP for stacks); Godot. HyperSpace re-implements ideas from these; it contains none of
their code, artwork, sounds or names.
