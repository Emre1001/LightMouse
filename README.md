<div align="center">

<img src="assets/icon.png" width="96" alt="LightMouse icon">

# LightMouse

**Ein leichter Ersatz für Logitech G HUB für die G502 X PLUS. In Rust geschrieben, eine Datei mit 1,1 MB.**

[![Release](https://img.shields.io/github/v/release/Emre1001/LightMouse?color=38cdd8&label=Download)](https://github.com/Emre1001/LightMouse/releases/latest)
[![License: AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-blue)](LICENSE)
![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4?logo=windows)
![Rust](https://img.shields.io/badge/Rust-🦀-orange?logo=rust)

<img src="docs/screenshot-lighting.png" width="820" alt="LightMouse, Seite Beleuchtung">

</div>

---

## Warum?

G HUB läuft mit einem halben Dutzend Prozessen und braucht dabei **rund 800 MB RAM**, nur damit eine Maus ihre DPI behält.
LightMouse speichert alles **direkt im Speicher der Maus**. Das Fenster öffnest du nur zum Einstellen, danach ist es zu.

|                                  | Logitech G HUB  | **LightMouse**                  |
|----------------------------------|-----------------|---------------------------------|
| Download                         | ~500 MB         | **1,1 MB** (eine `.exe`)        |
| Im Hintergrund                   | ~800 MB RAM     | **0 MB** oder ~2 MB mit Tray    |
| Installation                     | Installer + Dienste | **keine**                   |
| Einstellungen ohne laufendes Programm | nur im Onboard-Modus | **immer**             |
| Konto, Telemetrie, Werbung       | ja              | **nein**                        |

## Funktionen

- 🎯 **Empfindlichkeit**: bis zu 5 DPI-Stufen (100–25 600), Standardstufe, DPI-Shift (Sniper-Taste), Abfragerate 125 bis 1000 Hz
- 🖱️ **Tasten**: alle 13 Belegungen und eine zweite **G-Shift-Ebene**
  - Maustasten, DPI- und Profilfunktionen, Medientasten
  - Tastenkombinationen aufnehmen, auch F13–F24 und Win-Kombis
  - fertige Befehle (Kopieren, Neuer Tab, Desktop anzeigen …)
  - **Makros**, die auf der Maus selbst laufen
- 🌈 **LIGHTSYNC**: Aus, Statisch, Atmen, Farbwechsel, Welle, mit Farbe, Tempo und Helligkeit. Die Vorschau zeigt alle 8 LEDs.
- 🗂️ **5 Onboard-Profile**: ein- und ausschalten, umbenennen, auf Werkseinstellung zurücksetzen
- 🔁 **Automatischer Profilwechsel**: Programm im Vordergrund → passendes Profil (z. B. `valorant.exe` → Profil 2)
- 🔋 **Mini-Tray** (optional): Akkustand direkt im Symbol, Profilmenü, Warnung bei 15 % und 5 %, Autostart
- 🎨 Hell, Dunkel oder System, mit Kreis-Übergang · 🌍 Deutsch, English, Türkçe

<div align="center"><img src="docs/screenshot-dpi.png" width="820" alt="LightMouse, Seite Empfindlichkeit im hellen Design"></div>

## Loslegen

1. **[LightMouse-1.0.0.exe herunterladen](https://github.com/Emre1001/LightMouse/releases/latest)**
2. G HUB beenden oder deinstallieren, sonst übernimmt es die Maus wieder.
3. Starten und einstellen. Fertig.

> Windows SmartScreen warnt eventuell, weil die Datei nicht signiert ist: **Weitere Informationen → Trotzdem ausführen**.
> Benötigt die WebView2-Runtime, die in Windows 11 schon enthalten ist.

## So funktioniert es

LightMouse spricht über **HID++ 2.0** direkt mit der Maus, per LIGHTSPEED-Empfänger oder USB-Kabel, und schreibt die Onboard-Profile (Feature `0x8100`).
Jeder Schreibvorgang folgt demselben Ablauf: **lesen → Prüfsumme prüfen → ändern → schreiben → zurücklesen**. Schlägt etwas fehl, wird der alte Stand wiederhergestellt.

```
lightmouse.exe          Fenster (WebView2), beendet sich beim Schließen
lightmouse.exe --tray   winziges Tray-Symbol (reines Win32, keine WebView)
```

| Datei            | Inhalt                                                     |
|------------------|------------------------------------------------------------|
| `src/hidpp.rs`   | HID++-Transport, Empfänger- und Kabel-Erkennung            |
| `src/profile.rs` | Codec für Onboard-Profile (Format 5), Makros, CRC          |
| `src/device.rs`  | sichere Lese- und Schreibvorgänge mit Rollback             |
| `src/tray.rs`    | Tray, Akku-Symbol, Profilwechsel pro Programm              |
| `ui/`            | Oberfläche (HTML/CSS/JS, in die exe eingebettet)           |

## Selbst bauen

```powershell
cargo build --release      # -> target\release\lightmouse.exe
cargo test                 # Codec-Tests gegen ein echtes Werksprofil
```

UI-Vorschau ohne Maus: `python -m http.server 5617 --directory ui` (mit Beispieldaten).

## Grenzen

- Gebaut und getestet für die **G502 X PLUS**. Andere Mäuse werden erkannt, aber abgelehnt.
- Animationen, die G HUB live am PC berechnet (z. B. „Pulsar Point“), und Farben pro einzelner LED kann die Maus nicht selbst. Es gibt sie deshalb nicht.
- Keine Firmware-Updates.
- Makros auf Tasten sind noch nicht auf echter Hardware bestätigt. Rückmeldungen sind willkommen.

## Danke

Das Protokollwissen stammt aus [OpenMouse](https://github.com/OpenMouse-Project/openmouse) (AGPL-3.0) und [libratbag](https://github.com/libratbag/libratbag).

## Lizenz

[GNU AGPL 3.0](LICENSE). Logitech, G502 und LIGHTSYNC sind Marken von Logitech. LightMouse ist kein Logitech-Produkt und nicht mit Logitech verbunden.
