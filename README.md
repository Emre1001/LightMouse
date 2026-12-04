# LightMouse

Leichtes Kontrollzentrum für die **Logitech G502 X PLUS**, in Rust. Ersetzt Logitech G HUB.

- **DPI**: bis zu 5 Stufen (100–25 600 in 50er-Schritten), Standardstufe, DPI-Shift, Abfragerate 125–1000 Hz
- **Tasten**: alle 13 Belegungen plus G-Shift-Ebene: Maustasten, DPI/Profil-Funktionen, Medientasten, Tastenkombinationen, fertige Befehle, Makros
- **Beleuchtung**: Aus, Statisch, Atmen, Farbwechsel, LIGHTSYNC-Welle (läuft auf der Maus)
- **Profile**: 5 Speicherplätze, ein-/ausschalten, umbenennen, zurücksetzen, automatischer Wechsel pro Programm
- **Tray** (optional, ~2 MB privater Speicher): Akku im Symbol, Profilmenü, Warnung bei schwachem Akku, Autostart

Alles wird im Onboard-Speicher der Maus abgelegt. Das Fenster beendet sich beim Schließen komplett.

## Bauen

```powershell
cargo build --release
```

Ergebnis: `target\release\lightmouse.exe` (eine Datei, ~1,1 MB)

Download: siehe [Releases](https://github.com/Emre1001/LightMouse/releases).. Benötigt die WebView2-Runtime (in Windows 11 enthalten).

- `lightmouse.exe` öffnet das Fenster
- `lightmouse.exe --tray` startet nur das Tray-Symbol

## Entwicklung

- `cargo test`: Profil-Codec gegen ein echtes Werksprofil der G502 X PLUS (`tests/fixtures`)
- `cargo run --example probe -- <ordner>`: listet HID++-Features und sichert den Onboard-Speicher (nur lesen)
- `cargo run --example readback`: zeigt die gespeicherten Profile 1 und 2
- UI-Vorschau im Browser ohne Maus: `python -m http.server 5617 --directory ui` (Mock-Daten)

## Lizenz

GNU AGPL 3.0 oder neuer. Das HID++-Protokollwissen (Onboard-Profile, Byte-Layouts) ist aus
[OpenMouse](https://github.com/OpenMouse-Project/openmouse) (AGPL-3.0) nach Rust portiert und
mit [libratbag](https://github.com/libratbag/libratbag) abgeglichen.

Logitech, G502 und LIGHTSYNC sind Marken von Logitech. LightMouse ist kein Logitech-Produkt.
