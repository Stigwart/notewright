# Notice

Notewright is a personal, modified fork of **Meetily** (Community Edition) by Zackriya Solutions:
<https://github.com/Zackriya-Solutions/meetily>

Meetily is released under the MIT licence. Its licence and copyright notice are kept in full in [LICENSE.md](LICENSE.md) and apply to the original code, which makes up most of this repository.

The changes made in this fork are listed in [docs/fork/CHANGELOG.md](docs/fork/CHANGELOG.md) and are offered under the same MIT licence. Code added by the fork lives mainly in `frontend/src-tauri/src/fork/` and in files whose names start with `Fork` or `fork`; edits to Meetily's own files are marked with `// FORK`.

Notewright is not affiliated with, endorsed by or supported by Zackriya Solutions. Please do not send Notewright problems to the Meetily project.

## Transcription helper

The `notewright-transcribe` helper bundled with the app is built on [transcribe.cpp](https://github.com/handy-computer/transcribe.cpp) (MIT licence). The Cohere Transcribe models it runs are downloaded by the app from Hugging Face on request and are published by Cohere under the Apache 2.0 licence; they are not part of this repository.

For speaker separation the same helper uses [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) (Apache 2.0 licence), whose build links its prebuilt library, including ONNX Runtime (MIT licence). The two models it runs are downloaded by the app on request and are not part of this repository: pyannote segmentation 3.0 (MIT licence, © CNRS), as converted to ONNX by the sherpa-onnx project, and the WeSpeaker CAM++ speaker model trained on VoxCeleb (Apache 2.0 licence), also from the sherpa-onnx project's release files.
