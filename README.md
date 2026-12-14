<div align="center">

<img src="assets/icon.png" width="96" alt="LightMouse icon">

# LightMouse

**Ein leichter Ersatz für Logitech G HUB und Razer Synapse, für die G502 X PLUS und die Razer Viper V3. In Rust geschrieben, eine Datei mit gut 1 MB.**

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
| Download                         | ~500 MB         | **~1,2 MB** (eine `.exe`)       |
| Im Hintergrund                   | ~800 MB RAM     | **0 MB** oder ~2 MB mit Tray    |
| Installation                     | Installer + Dienste | **Setup ohne Admin oder Portable** |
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
- 🌙 **Ruhezustand**: LEDs aus, gedimmt oder weiter leuchten, sobald die Maus eine einstellbare Zeit (10 s bis 5 min) nicht berührt wird
- 🗂️ **5 Onboard-Profile**: ein- und ausschalten, umbenennen, auf Werkseinstellung zurücksetzen
- 🔁 **Automatischer Profilwechsel**: Programm im Vordergrund → passendes Profil (z. B. `valorant.exe` → Profil 2)
- 🔋 **Mini-Tray** (optional): Akkustand im Windows-Stil, ohne Zahlen, mit kleinem Maus- bzw. Headset-Abzeichen, Profilmenü, Warnung bei 15 % und 5 %, Autostart
- 🎧 **Headset-Akku**: eigenes Tray-Symbol für 2,4-GHz-Headsets am Megawin-Dongle `0E6A:0110` (Attack Shark L90; der Dongle steckt auch in AULA G7, ABKO MR600 u. a.). Nur gelesen, nie geschrieben.
- 🐍 **Razer Viper V3** (Pro, Pro SE, HyperSpeed): DPI-Stufen bis 35 000, Abfragerate bis 8000 Hz, Akku, Schlafzeit
- 🎨 Hell, Dunkel oder System, mit Kreis-Übergang · 🌍 Deutsch, English, Türkçe

<div align="center"><img src="docs/screenshot-dpi.png" width="820" alt="LightMouse, Seite Empfindlichkeit im hellen Design"></div>

## Loslegen

1. **[Herunterladen](https://github.com/Emre1001/LightMouse/releases/latest)**, eine der beiden Dateien:
   - `LightMouse-x.y.z-Setup.exe`: installiert für dein Benutzerkonto (ohne Admin), mit Startmenü-Eintrag. Deinstallieren über *Einstellungen › Apps*.
   - `LightMouse-x.y.z-Portable.exe`: läuft von überall, z. B. vom USB-Stick. Einstellungen landen im Ordner `LightMouse-data` daneben.
2. G HUB bzw. Synapse beenden oder deinstallieren, sonst übernimmt es die Maus wieder.
3. Starten und einstellen. Fertig.

> Windows SmartScreen warnt eventuell, weil die Datei nicht signiert ist: **Weitere Informationen → Trotzdem ausführen**.
> Benötigt die WebView2-Runtime, die in Windows 11 schon enthalten ist.

## So funktioniert es

LightMouse spricht über **HID++ 2.0** direkt mit der Logitech-Maus, per LIGHTSPEED-Empfänger oder USB-Kabel, und schreibt die Onboard-Profile (Feature `0x8100`).
Razer-Mäuse bekommen 90-Byte-Feature-Reports nach dem Protokoll von [OpenRazer](https://github.com/openrazer/openrazer).
Jeder Schreibvorgang folgt demselben Ablauf: **lesen → Prüfsumme prüfen → ändern → schreiben → zurücklesen**. Schlägt etwas fehl, wird der alte Stand wiederhergestellt.

```
lightmouse.exe              Fenster (WebView2), beendet sich beim Schließen
lightmouse.exe --tray       winziges Tray-Symbol (reines Win32, keine WebView)
lightmouse.exe --uninstall  entfernt eine installierte Kopie
...-Setup.exe               dieselbe exe: heißt sie „Setup“, installiert sie sich selbst
```

| Datei            | Inhalt                                                     |
|------------------|------------------------------------------------------------|
| `src/hidpp.rs`   | HID++-Transport, Empfänger- und Kabel-Erkennung            |
| `src/profile.rs` | Codec für Onboard-Profile (Format 5), Makros, CRC          |
| `src/device.rs`  | sichere Lese- und Schreibvorgänge mit Rollback, Geräteauswahl |
| `src/razer.rs`   | Razer-Protokoll (Viper V3)                                 |
| `src/headset.rs` | Headset-Akku über den 2,4-GHz-Dongle                       |
| `src/setup.rs`   | Installer, Deinstallation, Portable-Modus                  |
| `src/tray.rs`    | Tray, Akku-Symbol, Profilwechsel pro Programm              |
| `ui/`            | Oberfläche (HTML/CSS/JS, in die exe eingebettet)           |

## Selbst bauen

```powershell
cargo build --release      # -> target\release\lightmouse.exe
cargo test                 # Codec-Tests gegen ein echtes Werksprofil
.\tools\package.ps1        # -> dist\LightMouse-x.y.z-Setup.exe und -Portable.exe
```

UI-Vorschau ohne Maus: `python -m http.server 5617 --directory ui` (mit Beispieldaten, `?razer` zeigt die Razer-Ansicht).

## Grenzen

- Gebaut und getestet für die **G502 X PLUS**. Andere Logitech-Mäuse werden erkannt, aber abgelehnt.
- **Razer Viper V3**: nach OpenRazer umgesetzt, aber noch nicht an echter Hardware getestet. Die Viper V3 hat keine LEDs, und Razer hat die Tastenbelegung nicht offengelegt; deshalb gibt es dort nur DPI, Abfragerate, Akku und Schlafzeit. Rückmeldungen sind willkommen.
- Animationen, die G HUB live am PC berechnet (z. B. „Pulsar Point“), und Farben pro einzelner LED kann die Maus nicht selbst. Es gibt sie deshalb nicht.
- Keine Firmware-Updates.
- Makros auf Tasten sind noch nicht auf echter Hardware bestätigt. Rückmeldungen sind willkommen.

## Danke

Das Protokollwissen stammt aus [OpenMouse](https://github.com/OpenMouse-Project/openmouse) (AGPL-3.0), [libratbag](https://github.com/libratbag/libratbag) und [OpenRazer](https://github.com/openrazer/openrazer) (GPL-2.0).

## Lizenz

[GNU AGPL 3.0](LICENSE). Logitech, G502 und LIGHTSYNC sind Marken von Logitech; Razer und Viper sind Marken von Razer. LightMouse ist kein Produkt dieser Firmen und nicht mit ihnen verbunden.
