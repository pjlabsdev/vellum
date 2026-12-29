# Vellum

Local dictation for macOS (Apple Silicon), written in Rust. Hold the shortcut, speak, and the text appears in whatever app has the keyboard focus. Speech recognition runs on the Mac; audio and transcripts are not uploaded.

Pick the language you dictate in on the "Diktat" page: German (default), English, French, Italian, Spanish, Portuguese, Dutch, Polish or Greek, or let the models guess it. With a fixed language, words appear while you speak only once they fit that language; foreign words and names still work. The number, command and filler rules below apply to German only.

Spoken numbers become digits: "null Komma eins neun null" is written as 0,190, while "ein Haus" stays words.

Text appears while you speak. In Microsoft Word, Vellum uses Word's own scripting interface to read and replace only the passage it wrote itself; macOS asks once whether Vellum may control Word (later under Privacy & Security, Automation). In apps that reveal nothing about their text, such as remote desktops, Vellum only appends and never deletes.

Spoken commands work when you pause briefly before and after them: "neue Zeile" and "neuer Absatz" break the line, "lösch das" removes the last sentence of the same dictation. German punctuation can be spoken by name, as in Apple's dictation: "Komma", "Punkt", "Fragezeichen", "Doppelpunkt", "Klammer auf", "Anführungszeichen unten" and more. "Der wichtigste Punkt" stays a word. In terminals and single-line fields a break becomes a space, so nothing is ever sent. Fillers ("äh", "ähm") are left out. Both can be switched off.

The dictionary page takes names and technical terms. Where the accurate model writes something that sounds like one of them, Vellum asks the model how well the entry fits the audio and uses it if it is likely enough. Add what Vellum hears instead, and that text is always replaced. Capitalized words already in the text field are treated the same way, with a stricter limit; they stay in memory and are only used for that dictation. The dictionary exports to a CSV table (UTF-8, semicolons) that Numbers and Excel can edit, and imports one with two columns: what Vellum hears and how it should be written. Importing only adds entries; existing ones stay as they are.

Text shows up while you speak and is then replaced by the more accurate version:

| Step | Model | License |
| --- | --- | --- |
| Live | Parakeet Ultra by NVIDIA, converted by FluidInference | CC BY 4.0 |
| Live, optional | [TinyASR](https://github.com/dkaraush/tinyasr) by Telegram, German and French | Apache 2.0 |
| Final | Transcribe 2: Built by Cohere, quantized by FluidVoice, [repacked to 6 bits by PJ Labs](https://huggingface.co/PJlabs/cohere-transcribe-2.0-coreml-6bit) | Apache 2.0 |

The "Modelle" page chooses which model writes live. Parakeet Ultra is the default. TinyASR is a 34 MB download instead of 632 MB and runs on the processor, but on German recordings (FLEURS, 797 clips) it got 7.1 to 7.7 % of the words wrong where Parakeet Ultra got 4.6 to 4.9 %. It knows German and French only; for any other language, or when the language is guessed, Parakeet Ultra writes. The final model works with either.

Models and test data are not part of this repository. The app downloads its models and checks them against the SHA-256 lists in `daten/`.

## Install

Requirements: a Mac with Apple Silicon (M1 or later) and macOS 15 or later. Intel Macs are not supported. Vellum has been tested on one Mac so far, an M5 with macOS 27.3. The interface is in German and the models are chosen and measured for German; the other languages have only been tried with synthetic voices.

1. Download [Vellum.dmg](https://github.com/pjlabsdev/vellum/releases/latest/download/Vellum.dmg) and drag Vellum 2 to Applications.
2. The app is not notarized by Apple, so macOS blocks the first start. Open it once, then go to System Settings, Privacy & Security, scroll down and click **Open Anyway**.
3. Vellum opens its window: allow the microphone and typing into other apps, and load the models: 632 MB for live text (or 34 MB for TinyASR) and 1.7 GB for the accurate text.

After the accurate model is loaded, macOS prepares it once for the Mac it runs on. That took about four minutes on the M5. Live text works in the meantime.

## Updates

Once a day Vellum asks GitHub for the latest release. If there is a newer one, the "Updates" window opens and shows what is new, without taking the keyboard away from the app you are typing in and never during a dictation. Nothing is downloaded or restarted until you click: "Jetzt aktualisieren" downloads the new version and checks it (SHA-256, the fixed signature in `mac/Signatur.txt`, version, required macOS), "Jetzt neu starten" swaps it in. If the new version does not start, the previous one comes back. The request contains nothing about you or your dictations. "Nach Updates suchen …" in the menus checks by hand; the daily check can be switched off in the same window or under "Allgemein".

## Build

```sh
cargo test --lib
scripts/buendel.sh        # builds and signs target.nosync/Vellum 2.app
scripts/paket.sh NAME     # the same as a .dmg, signed with the certificate NAME ("-" for none)
```

`scripts/hole_daten.sh` fetches the models and the FLEURS German test set into `daten.nosync/` for development. Create that folder first.

GitHub Actions tests every change and builds the app (`.github/workflows/paket.yml`). A tag `v1.2.3`, or a release published with one, builds that version and attaches `Vellum.dmg` and `SHA256SUMS.txt` to the release. Releases are signed with a fixed self-signed certificate, so macOS keeps the permissions across updates.

## Layout

- `src/`: recognition, streaming and matrix kernels; `src/mac/` microphone, keyboard and text insertion; `src/ui/` interface.
- `src/bin/validate/`: `vellum-validate`, which measures word error rate, speed and memory.
- `fremd/tinyasr/`: the TinyASR library by Telegram, unchanged source, see `HERKUNFT.md` there.
- `scripts/`: bundling, data, timing (`tempo.sh`) and typing tests (`schreibprobe.sh`).

Vellum needs microphone access and permission to type into other apps. macOS asks for both on first use.

## License

MIT, see [LICENSE](LICENSE). Libraries inside the app: [mac/Lizenzen.txt](mac/Lizenzen.txt). The models have their own licenses, listed above.
