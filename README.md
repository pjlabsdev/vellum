# Vellum

Local dictation for macOS (Apple Silicon), written in Rust. Hold the shortcut, speak, and the text appears in whatever app has the keyboard focus. Speech recognition runs on the Mac; audio and transcripts are not uploaded.

Text shows up while you speak and is then replaced by the more accurate version:

| Step | Model | License |
| --- | --- | --- |
| Live | Parakeet Ultra by NVIDIA, converted by FluidInference | CC BY 4.0 |
| Final | Transcribe 2: Built by Cohere, quantized by FluidVoice, [repacked to 6 bits by PJ Labs](https://huggingface.co/PJlabs/cohere-transcribe-2.0-coreml-6bit) | Apache 2.0 |
| Correction (on request) | [Vellum Deutsch Lokal](https://huggingface.co/PJlabs/vellum-de-local) by PJ Labs | see model page |

Models and test data are not part of this repository. The app downloads its models and checks them against the SHA-256 lists in `daten/`.

## Build

```sh
cargo test --lib
scripts/buendel.sh        # builds and signs target.nosync/Vellum 2.app
```

`scripts/hole_daten.sh` fetches the models and the FLEURS German test set into `daten.nosync/` for development. Create that folder first.

## Layout

- `src/`: recognition, streaming, correction and matrix kernels; `src/mac/` microphone, keyboard and text insertion; `src/ui/` interface.
- `src/bin/validate/`: `vellum-validate`, which measures word error rate, speed and memory.
- `validation/vergleich/`: reference programs used only for comparison.
- `scripts/`: bundling, data, timing (`tempo.sh`) and typing tests (`schreibprobe.sh`).

Vellum needs microphone access and permission to type into other apps. macOS asks for both on first use.
