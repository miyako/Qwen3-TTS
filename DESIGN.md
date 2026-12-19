# **Developer Implementation Specification**

## **Qwen3-TTS 4D Component and CLI**

**Document status:** Implementation specification\
**Target:** 4D plug-in component with a Rust-based Qwen3-TTS inference backend\
**Primary interface:** Native 4D class API\
**Secondary interface:** Command-line executable\
**Backend:** `qwen3-tts-rs` integration, behind a component-owned adapter\
**Protocol:** Versioned JSONL control protocol with separate binary audio transport

## **1. Purpose**

This document specifies the implementation of a native 4D component that provides text-to-speech capabilities using the Qwen3-TTS model family.

The component must allow a 4D developer to:

- Generate speech from text.
- Select supported languages and preset speakers.
- Generate speech using an instruction describing a desired voice.
- Clone a voice from reference audio, where supported by the selected model.
- Save generated speech to audio files.
- Play generated speech through an available audio output device.
- Access asynchronous generation and job status.
- Manage models and inspect available capabilities.
- Use the same underlying functionality through a standalone CLI.

The design must preserve the simplicity and consistency of a native 4D API while isolating inference, model management and audio processing in a Rust worker.

The component must not require the 4D application to embed a machine-learning runtime, manage model tensors, or implement audio inference itself.

## **2. Scope and non-goals**

### **2.1 In scope**

- A native 4D plug-in exposing a class-based API.
- A Rust executable responsible for inference and audio processing.
- Model discovery, download, verification and caching.
- Text-to-speech generation using supported Qwen3-TTS models.
- Preset-speaker, voice-design and voice-cloning workflows.
- Audio file output and optional real-time playback.
- Synchronous and asynchronous 4D interfaces.
- A standalone CLI with stable argument contracts.
- A versioned IPC protocol.
- macOS and Windows support, with capability-dependent acceleration.
- Automated testing and reproducible packaging.

### **2.2 Out of scope**

Unless separately approved, the initial implementation does not include:

- Training or fine-tuning models.
- Creating new speaker identities through model training.
- Speech recognition or transcription.
- Automatic translation.
- Multi-speaker dialogue orchestration.
- Audio editing, mastering or mixing.
- A graphical model-management application.
- A cloud inference service.
- A general-purpose audio workstation.
- Guaranteed real-time streaming on every supported hardware configuration.

The component may expose lower-level facilities that make some of these possible in later releases, but they are not acceptance requirements for version 1.

## **3. Design principles**

The implementation must follow these principles:

1. **Native 4D experience.** 4D developers should interact with ordinary 4D classes and methods, not manage processes or exchange JSON manually.
2. **Process isolation.** Inference runs outside the 4D process.
3. **One inference implementation.** The CLI and 4D component use the same Rust backend and the same core command contracts.
4. **Explicit capabilities.** Unsupported model/mode combinations must be rejected clearly rather than silently approximated.
5. **Deterministic interfaces.** The CLI, IPC and 4D APIs must have documented and testable contracts.
6. **Lazy resource loading.** Models are loaded only when needed.
7. **Reusable model state.** A loaded model should be retained for subsequent requests where practical.
8. **Graceful cancellation.** Jobs must have defined cancellation and cleanup behaviour.
9. **No hidden output.** Diagnostic output must not corrupt machine-readable stdout.
10. **Backend independence.** The public 4D API must not expose implementation-specific Rust types or backend crate details.

## **4. System architecture**

**Logical architecture**

```
┌─────────────────────────────────────────────────────────────┐
│                         4D Application                      │
│                                                             │
│  ┌───────────────────────────────────────────────────────┐  │
│  │                  cs.Qwen3TTS                           │  │
│  │                                                       │  │
│  │  Public methods / settings / jobs / events            │  │
│  └──────────────────────────┬────────────────────────────┘  │
│                             │                               │
│  ┌──────────────────────────▼────────────────────────────┐  │
│  │                 Native 4D Plugin                      │  │
│  │                                                       │  │
│  │  Parameter conversion / lifecycle / callbacks         │  │
│  │  Process supervision / IPC / error translation        │  │
│  └──────────────────────────┬────────────────────────────┘  │
└─────────────────────────────┼───────────────────────────────┘
                              │
                 JSONL control + binary audio
                              │
┌─────────────────────────────▼───────────────────────────────┐
│                     qwen3-tts-4d                            │
│                      Rust worker                            │
│                                                             │
│  CLI / server / protocol / job management                   │
│                                                             │
│  ┌───────────────────────────────────────────────────────┐  │
│  │                Qwen3-TTS Adapter                      │  │
│  │                                                       │  │
│  │  Model selection / input normalization / output       │  │
│  │  normalization / backend capability mapping           │  │
│  └──────────────────────────┬────────────────────────────┘  │
│                             │                               │
│  ┌──────────────────────────▼────────────────────────────┐  │
│  │               Rust inference backend                  │  │
│  │                                                       │  │
│  │  Model loading / tokenization / inference / decoding  │  │
│  └───────────────────────────────────────────────────────┘  │
│                                                             │
│  ┌───────────────────────────────────────────────────────┐  │
│  │                Audio subsystem                        │  │
│  │                                                       │  │
│  │  PCM / WAV / resampling / playback / devices           │  │
│  └───────────────────────────────────────────────────────┘  │
│                                                             │
│  ┌───────────────────────────────────────────────────────┐  │
│  │                Model manager                          │  │
│  │                                                       │  │
│  │  Download / cache / verification / metadata           │  │
│  └───────────────────────────────────────────────────────┘  │
└─────────────────────────────────────────────────────────────┘
```

### **4.1 Process boundaries**

The 4D plug-in must not directly link against the inference backend.

The plug-in communicates with the Rust executable through IPC.

The Rust executable is responsible for:

- Initializing the inference backend.
- Loading and unloading models.
- Managing inference requests.
- Generating audio.
- Managing audio playback.
- Managing model files.
- Reporting status and errors.

The 4D plug-in is responsible for:

- Exposing the public 4D API.
- Validating and converting 4D values.
- Starting and supervising the worker process.
- Sending commands.
- Receiving events and audio data.
- Managing 4D-side job objects.
- Delivering completion and error notifications.
- Ensuring that 4D objects are not accessed from unsafe threads.

### **4.2 Executable naming**

The executable must be named:

```
qwen3-tts-4d
```

The executable must support both standalone CLI operation and persistent worker operation.

### **4.3 Backend adapter**

The inference backend must be accessed through an internal adapter.

The adapter must prevent upstream backend implementation details from leaking into:

- CLI argument contracts.
- JSONL protocol structures.
- Public 4D method signatures.
- Job status values.
- Model metadata returned to 4D.

The adapter is responsible for translating the component's stable internal request model into the exact API supported by the pinned backend revision.

The implementation must pin a specific backend revision in its dependency manifest and record it in build metadata. It must not depend on an unpinned moving branch.

## **5. Model family and compatibility**

The component must support the released Qwen3-TTS 12Hz model family.

The model family has three functional variants:

- **Base:** voice cloning from reference audio.
- **CustomVoice:** generation using one of the model's built-in speaker profiles, with optional instruction-based style control.
- **VoiceDesign:** generation using a natural-language description of the desired voice.

The official model family covers ten languages: Chinese, English, Japanese, Korean, German, French, Russian, Portuguese, Spanish and Italian. The actual availability of each operation must still be determined by the selected model and pinned backend.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://github.com\&sz=32)

GitHub+1



### **5.1 Supported model identifiers**

The component must recognize these Hugging Face repository identifiers:

| Component model ID | Hugging Face repository                | Variant     |
| ------------------ | -------------------------------------- | ----------- |
| `0.6B-Base`        | `Qwen/Qwen3-TTS-12Hz-0.6B-Base`        | Base        |
| `1.7B-Base`        | `Qwen/Qwen3-TTS-12Hz-1.7B-Base`        | Base        |
| `0.6B-CustomVoice` | `Qwen/Qwen3-TTS-12Hz-0.6B-CustomVoice` | CustomVoice |
| `1.7B-CustomVoice` | `Qwen/Qwen3-TTS-12Hz-1.7B-CustomVoice` | CustomVoice |
| `1.7B-VoiceDesign` | `Qwen/Qwen3-TTS-12Hz-1.7B-VoiceDesign` | VoiceDesign |

Shared tokenizer repository:

```
Qwen/Qwen3-TTS-Tokenizer-12Hz
```

The backend may also require the text tokenizer repository:

```
Qwen/Qwen2-0.5B
```

The model manager must obtain the actual file requirements from the pinned backend and model configuration. It must not assume that downloading the primary repository alone is sufficient.

### **5.2 Model compatibility matrix**

| Model            | Preset speaker | Voice design | Voice cloning ICL | X-vector cloning |
| ---------------- | -------------- | ------------ | ----------------- | ---------------- |
| 0.6B Base        | No             | No           | Yes               | Yes              |
| 1.7B Base        | No             | No           | Yes               | Yes              |
| 0.6B CustomVoice | Yes            | No           | No                | No               |
| 1.7B CustomVoice | Yes            | No           | No                | No               |
| 1.7B VoiceDesign | No             | Yes          | No                | No               |

This matrix is the public component contract. If a future backend revision adds a capability, it must not become available through the public API until the component's compatibility tests and documentation are updated.

The Rust backend documents the Base, CustomVoice and VoiceDesign distinctions, including the two cloning approaches.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://github.com\&sz=32)

GitHub+1



### **5.3 Preset speakers**

The CustomVoice model family provides these nine speaker identifiers:

```
Vivian
Serena
Uncle_Fu
Dylan
Eric
Ryan
Aiden
Ono_Anna
Sohee
```

The public API should accept these canonical names, case-insensitively, and normalize them to the backend's expected identifiers.

The API must not invent additional built-in speakers. The `voices` command must query the loaded model or its verified metadata rather than assuming that every backend build contains the same speaker set.

### **5.4 Language identifiers**

The public CLI and 4D API must use these canonical language names:

```
Chinese
English
Japanese
Korean
German
French
Russian
Portuguese
Spanish
Italian
```

Language input is case-insensitive. The CLI may accept common ISO language codes as aliases, but it must normalize them to the canonical names before sending the request to the backend.

The canonical language code mapping must be maintained in one shared module. Do not independently implement language normalization in the CLI and 4D plug-in.

### **5.5 Model capability discovery**

The component must expose actual model capabilities at runtime.

A model metadata response must include:

```
{
  "id": "1.7B-CustomVoice",
  "repository": "Qwen/Qwen3-TTS-12Hz-1.7B-CustomVoice",
  "variant": "custom_voice",
  "parameter_size": "1.7B",
  "capabilities": {
    "preset_voice": true,
    "voice_design": false,
    "voice_clone_icl": false,
    "voice_clone_x_vector": false,
    "streaming": true
  },
  "languages": [
    "Chinese",
    "English",
    "Japanese",
    "Korean",
    "German",
    "French",
    "Russian",
    "Portuguese",
    "Spanish",
    "Italian"
  ],
  "speakers": [
    "Vivian",
    "Serena",
    "Uncle_Fu",
    "Dylan",
    "Eric",
    "Ryan",
    "Aiden",
    "Ono_Anna",
    "Sohee"
  ]
}
```

The above is an illustrative response. The implementation must populate values from verified model metadata and backend capabilities, not copy the example blindly.

### **5.6 Unsupported combinations**

The component must validate combinations before inference begins.

Examples:

- `CustomVoice` with `--speaker Ryan`: valid.
- `Base` with `--ref-audio`: valid.
- `Base` with `--speaker Ryan`: invalid.
- `VoiceDesign` with `--instruct`: valid.
- `CustomVoice` with `--ref-audio`: invalid.
- `Base` with `--x-vector-only` and no reference audio: invalid.
- `VoiceDesign` with `--speaker`: invalid.

An invalid combination must return a structured `INVALID_ARGUMENT` error. It must not be passed to the inference backend.

## **6. Rust implementation requirements**

### **6.1 Language and toolchain**

The worker must be written in Rust.

Use a stable Rust toolchain. The exact compiler version must be pinned in `rust-toolchain.toml` and used in CI.

The implementation must use a committed `Cargo.lock` for reproducible builds.

### **6.2 Backend selection**

Primary backend:

`<Link url="https://github.com/TrevorS/qwen3-tts-rs" title="TrevorS/qwen3-tts-rs"/>`

The implementation must evaluate the exact revision selected for release before finalizing the adapter.

The backend currently documents CPU inference, optional BLAS acceleration, CUDA, Apple Metal, streaming synthesis, cloning, preset speakers and voice design. These are backend-reported capabilities, not a guarantee that every build target supports every feature.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://github.com\&sz=32)

GitHub+1



The implementation must not assume that a backend's CLI is the appropriate integration interface. Prefer its Rust library API when the library supports the required operation.

### **6.3 Adapter interface**

Define an internal adapter interface conceptually equivalent to:

```
pub trait TtsBackend: Send + Sync {
    fn inspect_model(
        &self,
        model_path: &Path,
    ) -> Result<ModelInfo, BackendError>;

    fn load_model(
        &self,
        model_path: &Path,
        device: DeviceSpec,
    ) -> Result<Box<dyn LoadedTtsModel>, BackendError>;
}

pub trait LoadedTtsModel: Send {
    fn capabilities(&self) -> ModelCapabilities;

    fn synthesize(
        &mut self,
        request: &SynthesisRequest,
        sink: &mut dyn AudioSink,
        cancel: &CancellationToken,
    ) -> Result<SynthesisSummary, BackendError>;
}
```

This is the component's internal abstraction, not a claim that the upstream crate implements these exact traits.

The adapter must:

- Convert canonical language identifiers to backend types.
- Convert canonical speaker identifiers to backend types.
- Validate model/mode compatibility.
- Convert reference audio into the backend's required representation.
- Apply generation settings.
- Receive generated audio.
- Normalize output audio.
- Forward audio chunks to the worker's output pipeline.
- Translate backend errors into stable component errors.
- Check cancellation at the earliest points supported by the backend.
- Report unsupported features explicitly.

If the upstream backend cannot support an operation through its public Rust API, the developer must document that limitation and propose an alternative before implementing a second inference path.

### **6.4 Backend revision record**

Every release must expose:

```
component_version
worker_version
protocol_version
backend_name
backend_version
backend_git_revision
rustc_version
build_target
enabled_features
```

These values must be available through `qwen3-tts-4d version --verbose` and the server `hello` response.

### **6.5 Internal data types**

The worker must define backend-independent types.

```
pub struct SynthesisRequest {
    pub request_id: String,
    pub model_id: String,
    pub mode: SynthesisMode,
    pub text: String,
    pub language: String,
    pub speaker: Option<String>,
    pub instruction: Option<String>,
    pub reference_audio: Option<ReferenceAudio>,
    pub generation: GenerationOptions,
    pub output: OutputOptions,
}

pub enum SynthesisMode {
    CustomVoice,
    VoiceDesign,
    VoiceCloneIcl,
    VoiceCloneXVector,
}

pub struct ReferenceAudio {
    pub path: PathBuf,
    pub transcript: Option<String>,
}

pub struct GenerationOptions {
    pub temperature: Option<f32>,
    pub top_k: Option<u32>,
    pub top_p: Option<f32>,
    pub repetition_penalty: Option<f32>,
    pub seed: Option<u64>,
    pub max_frames: Option<u32>,
    pub max_duration_seconds: Option<f32>,
}

pub struct OutputOptions {
    pub format: AudioFormat,
    pub sample_rate: u32,
    pub channels: u16,
    pub bit_depth: u16,
}

pub enum AudioFormat {
    Wav,
    Pcm,
}
```

The adapter must validate numeric values against backend-supported ranges. The worker must not accept NaN, infinity, negative durations or invalid sampling parameters.

### **6.6 Rust dependency policy**

The developer must evaluate and pin the following dependency categories:

| Purpose             | Requirement                                     |
| ------------------- | ----------------------------------------------- |
| CLI parsing         | Typed parser with generated help                |
| JSON                | Serde serialization/deserialization             |
| Async orchestration | Tokio or a documented equivalent                |
| Errors              | Structured internal error types                 |
| Logging             | Structured logs to stderr                       |
| Audio device output | CPAL or a documented equivalent                 |
| WAV encoding        | Hound or a documented equivalent                |
| Model download      | Hugging Face-compatible download implementation |
| Hashing             | SHA-256 or stronger                             |
| Cancellation        | Shared cancellation token                       |
| Temporary files     | Secure temporary-file management                |

Avoid adding a dependency merely because it is convenient. Every dependency must be compatible with all release targets and licensed appropriately.

### **6.7 Threading**

The worker must separate:

- Protocol input.
- Job scheduling.
- Model loading.
- Inference.
- Audio encoding.
- Playback.
- Protocol output.

No blocking model-loading or inference operation may block the JSONL control reader.

The initial release must permit only one active inference operation per worker. Requests received while inference is active must follow the documented queue policy.

Audio playback may run independently of inference when the backend produces audio incrementally.

## **7. CLI specification**

The executable must expose a stable CLI independent of the upstream backend's own command-line interface.

The CLI is the public interface for manual operation, scripting, diagnostics and automated tests. It must use the same validation and request structures as the persistent server.

Executable:

```
qwen3-tts-4d
```

### **7.1 Global options**

```
qwen3-tts-4d [GLOBAL OPTIONS] <COMMAND>
```

Global options:

| Option                | Default              | Description                               |
| --------------------- | -------------------- | ----------------------------------------- |
| `--config PATH`       | Platform config path | Configuration file                        |
| `--cache-dir PATH`    | Platform cache path  | Model cache directory                     |
| `--log-level LEVEL`   | `warn`               | `error`, `warn`, `info`, `debug`, `trace` |
| `--log-format FORMAT` | `text`               | `text` or `json`                          |
| `--no-color`          | false                | Disable colored terminal output           |
| `--quiet`             | false                | Suppress non-error human-readable output  |
| `--json`              | false                | Use JSON for command results              |
| `--version`           | —                    | Print version and exit                    |
| `--help`              | —                    | Print help and exit                       |

Global options must be accepted before the subcommand. The implementation may additionally support them after the subcommand where the argument parser permits this without ambiguity.

### **7.2 Command overview**

```
qwen3-tts-4d version
qwen3-tts-4d doctor
qwen3-tts-4d models list
qwen3-tts-4d models inspect
qwen3-tts-4d models download
qwen3-tts-4d models remove
qwen3-tts-4d voices list
qwen3-tts-4d devices list
qwen3-tts-4d synthesize
qwen3-tts-4d serve
qwen3-tts-4d status
qwen3-tts-4d cancel
```

All commands must support `--help`.

### **7.3&#x20;**`version`

```
qwen3-tts-4d version
qwen3-tts-4d version --verbose
```

Default output:

```
qwen3-tts-4d 1.0.0
```

Verbose output must include:

- Component version.
- Worker version.
- Protocol version.
- Backend version and revision.
- Rust compiler version.
- Operating system and architecture.
- Enabled acceleration features.

`--json` must return a JSON object containing the same information.

### **7.4&#x20;**`doctor`

```
qwen3-tts-4d doctor
qwen3-tts-4d doctor --model 0.6B-CustomVoice
qwen3-tts-4d doctor --device auto
```

Options:

| Option            | Default | Description                                 |
| ----------------- | ------- | ------------------------------------------- |
| `--model ID`      | None    | Test a specific model                       |
| `--device DEVICE` | `auto`  | Test a specific device                      |
| `--deep`          | false   | Perform extended model and inference checks |

Checks:

1. Worker executable integrity.
2. Configuration readability.
3. Cache directory accessibility.
4. Available storage.
5. Model metadata validity.
6. Required shared model files.
7. Available inference devices.
8. Required native libraries.
9. Audio device availability.
10. Backend initialization.
11. Optional model loading.
12. Optional short synthesis test.

The command must distinguish between fatal errors and optional capability warnings.

It must not download a model unless explicitly instructed.

### **7.5&#x20;**`models list`

```
qwen3-tts-4d models list
qwen3-tts-4d models list --available
qwen3-tts-4d models list --installed
```

Options:

| Option        | Default | Description                    |
| ------------- | ------- | ------------------------------ |
| `--available` | false   | Show known downloadable models |
| `--installed` | false   | Show locally installed models  |
| `--all`       | false   | Show both                      |
| `--json`      | global  | JSON output                    |

Default behaviour: show installed models.

Each item must include:

- Component model ID.
- Repository ID.
- Variant.
- Local path, if installed.
- Installation status.
- Verification status.
- Downloaded size, if known.
- Available capabilities.

### **7.6&#x20;**`models inspect`

```
qwen3-tts-4d models inspect 1.7B-CustomVoice
qwen3-tts-4d models inspect --path /models/customvoice
```

Exactly one of model ID or `--path` must be supplied.

The command must inspect:

- Model configuration.
- Model variant.
- Required tokenizer files.
- Required weight files.
- Compatibility with the installed backend.
- Supported operations.
- Missing files.
- File integrity where manifests are available.

It must not load the complete model into memory unless `--load-test` is specified.

### **7.7&#x20;**`models download`

```
qwen3-tts-4d models download 0.6B-CustomVoice
qwen3-tts-4d models download 1.7B-VoiceDesign
```

Options:

| Option             | Default            | Description                                     |
| ------------------ | ------------------ | ----------------------------------------------- |
| `--revision REV`   | Repository default | Hugging Face revision                           |
| `--cache-dir PATH` | Configured cache   | Destination root                                |
| `--force`          | false              | Replace existing installation                   |
| `--resume`         | true               | Resume partial downloads                        |
| `--verify`         | true               | Verify after download                           |
| `--offline`        | false              | Refuse network access                           |
| `--token-env NAME` | None               | Environment variable containing an access token |

The command must:

1. Resolve the component model ID.
2. Resolve all required repositories and files.
3. Calculate required disk space where possible.
4. Create a temporary installation directory.
5. Download required files.
6. Verify file sizes and hashes where published.
7. Validate model configuration.
8. Atomically move the completed model into its final cache location.
9. Write an installation manifest.

A failed or interrupted download must not leave a model marked as installed.

Do not store access tokens in the model manifest or logs.

### **7.8&#x20;**`models remove`

```
qwen3-tts-4d models remove 0.6B-CustomVoice
```

Options:

```
--force
--dry-run
```

The command must refuse to remove a model currently in use by a worker unless `--force` is specified and the worker can safely unload it.

Shared tokenizer files must not be deleted if another installed model references them.

### **7.9&#x20;**`voices list`

```
qwen3-tts-4d voices list
qwen3-tts-4d voices list --model 1.7B-CustomVoice
```

Options:

| Option            | Default              | Description        |
| ----------------- | -------------------- | ------------------ |
| `--model ID`      | Active/default model | Model to inspect   |
| `--language NAME` | All                  | Filter by language |
| `--json`          | global               | JSON output        |

The command must list only voices available for the selected model.

For CustomVoice, include the canonical speaker ID and, if available, its descriptive metadata and native language.

For VoiceDesign and Base models, explain the relevant conditioning method rather than returning fictitious preset voices.

### **7.10&#x20;**`devices list`

```
qwen3-tts-4d devices list
qwen3-tts-4d devices list --type audio
qwen3-tts-4d devices list --type inference
```

Supported device types:

```
audio
inference
```

Audio devices must include:

- Device identifier.
- Display name.
- Default input/output status.
- Supported sample rates, where available.
- Supported channel counts, where available.

Inference devices must include:

- Device identifier.
- Device type.
- Available memory, where available.
- Backend support status.
- Whether it is selected by `auto`.

Device identifiers must be stable for the lifetime of the current process, not assumed to be stable across system restarts.

### **7.11&#x20;**`synthesize`

Basic usage:

```
qwen3-tts-4d synthesize \
  --model 1.7B-CustomVoice \
  --text "Hello, world." \
  --language English \
  --speaker Ryan \
  --output hello.wav
```

Voice design:

```
qwen3-tts-4d synthesize \
  --model 1.7B-VoiceDesign \
  --mode design \
  --text "Welcome to the demonstration." \
  --language English \
  --instruct "A calm, mature male narrator with a warm low voice." \
  --output welcome.wav
```

Voice cloning with ICL:

```
qwen3-tts-4d synthesize \
  --model 1.7B-Base \
  --mode clone \
  --text "This is a cloned voice." \
  --language English \
  --ref-audio reference.wav \
  --ref-text "A transcript of the reference recording." \
  --output clone.wav
```

Voice cloning with x-vector:

```
qwen3-tts-4d synthesize \
  --model 1.7B-Base \
  --mode clone \
  --text "This is a cloned voice." \
  --language English \
  --ref-audio reference.wav \
  --x-vector-only \
  --output clone.wav
```

#### **7.11.1 Required arguments**

| Argument          | Required | Description                      |
| ----------------- | -------- | -------------------------------- |
| `--model ID`      | Yes      | Model ID or installed model path |
| `--text TEXT`     | Yes\*    | Text to synthesize               |
| `--input FILE`    | No       | Read text from a UTF-8 file      |
| `--language NAME` | Yes      | Target language                  |
| `--mode MODE`     | No       | `custom`, `design`, `clone`      |
| `--output FILE`   | No       | Output file                      |
| `--format FORMAT` | No       | `wav` or `pcm`                   |

\*Exactly one of `--text` and `--input` must be supplied.

If `--mode` is omitted, it must be inferred from the selected model variant. If inference is ambiguous, fail with an error rather than selecting an arbitrary mode.

#### **7.11.2 Voice options**

| Argument           | Description                                  |
| ------------------ | -------------------------------------------- |
| `--speaker NAME`   | Preset speaker for CustomVoice               |
| `--instruct TEXT`  | Natural-language voice or style instruction  |
| `--ref-audio FILE` | Reference recording for Base cloning         |
| `--ref-text TEXT`  | Transcript of reference recording            |
| `--x-vector-only`  | Use speaker embedding without ICL transcript |

`--ref-text` requires `--ref-audio`.

`--x-vector-only` requires `--ref-audio` and is mutually exclusive with ICL reference-text mode.

`--speaker` and `--ref-audio` cannot be combined.

`--instruct` is valid only for model variants that support instruction conditioning.

#### **7.11.3 Generation options**

| Argument                     | Default         | Description               |
| ---------------------------- | --------------- | ------------------------- |
| `--device DEVICE`            | `auto`          | Inference device          |
| `--temperature FLOAT`        | Backend default | Sampling temperature      |
| `--top-k INTEGER`            | Backend default | Top-k sampling            |
| `--top-p FLOAT`              | Backend default | Nucleus sampling          |
| `--repetition-penalty FLOAT` | Backend default | Repetition penalty        |
| `--seed INTEGER`             | Backend default | Random seed               |
| `--frames INTEGER`           | Backend default | Maximum generation frames |
| `--duration SECONDS`         | Unset           | Maximum duration          |
| `--chunk-frames INTEGER`     | Backend default | Streaming chunk size      |

The implementation must use the pinned backend's supported defaults and bounds. It must not silently change those values between backend upgrades.

`--duration` and `--frames` are mutually exclusive. If both are provided, return `INVALID_ARGUMENT`.

#### **7.11.4 Output options**

| Argument           | Default        | Description                         |
| ------------------ | -------------- | ----------------------------------- |
| `--sample-rate HZ` | 24000          | Output sample rate                  |
| `--channels N`     | 1              | Output channel count                |
| `--bit-depth BITS` | 16             | Output bit depth                    |
| `--overwrite`      | false          | Replace existing output file        |
| `--play`           | false          | Play generated audio                |
| `--device-id ID`   | System default | Audio output device                 |
| `--no-normalize`   | false          | Disable optional peak normalization |

The backend's native waveform output is 24 kHz. The component's default file format is mono PCM16 WAV. Any conversion must be performed explicitly by the audio subsystem.

The default must not imply that the model itself generates arbitrary sample rates or channel layouts.

#### **7.11.5 Standard output**

By default, synthesis progress and diagnostics go to stderr.

When `--json` is specified, the final machine-readable result goes to stdout. Audio data must never be written to stdout in the default command.

If raw PCM is ever supported through stdout, it must require an explicit output mode and disable all textual output.

### **7.12&#x20;**`serve`

```
qwen3-tts-4d serve
qwen3-tts-4d serve --stdio
qwen3-tts-4d serve --stdio --device auto
qwen3-tts-4d serve --socket PATH
```

Options:

| Option                   | Default | Description                          |
| ------------------------ | ------- | ------------------------------------ |
| `--stdio`                | true    | Use stdin/stdout JSONL               |
| `--socket PATH`          | None    | Use a local IPC socket or named pipe |
| `--device DEVICE`        | `auto`  | Default inference device             |
| `--model ID`             | None    | Preload one model                    |
| `--idle-timeout SECONDS` | 0       | Optional idle shutdown               |
| `--max-queue INTEGER`    | 8       | Maximum queued jobs                  |
| `--no-playback`          | false   | Disable audio playback subsystem     |

`serve` must run until it receives a shutdown request, loses its controlling connection, or encounters an unrecoverable fatal error.

The worker must not write human-readable messages to stdout. All logs must go to stderr.

### **7.13&#x20;**`status`

```
qwen3-tts-4d status
```

When a worker is running, return:

- Worker ID.
- Process ID.
- Worker version.
- Protocol version.
- Current state.
- Active model.
- Active inference device.
- Current job.
- Queue length.
- Audio playback state.
- Memory information where available.

If no worker is running, return `WORKER_NOT_RUNNING`.

### **7.14&#x20;**`cancel`

```
qwen3-tts-4d cancel JOB_ID
```

Cancellation must be idempotent. Cancelling an already completed job must return its current terminal status without changing it.

### **7.15 Exit codes**

| Exit code | Meaning                          |
| --------- | -------------------------------- |
| 0         | Success                          |
| 1         | General application error        |
| 2         | Invalid command-line arguments   |
| 3         | Configuration error              |
| 4         | Model not installed              |
| 5         | Model invalid or incompatible    |
| 6         | Backend initialization failure   |
| 7         | Inference failure                |
| 8         | Audio subsystem failure          |
| 9         | IPC or worker failure            |
| 10        | Cancelled                        |
| 11        | Network/download failure         |
| 12        | Permission or filesystem failure |
| 13        | Unsupported operation            |
| 14        | Timeout                          |

For JSON output, errors must include a stable error code and human-readable message.

## **8. Configuration**

### **8.1 Configuration file**

Default configuration location:

- macOS: `~/Library/Application Support/Qwen3TTS/config.toml`
- Windows: `%APPDATA%\Qwen3TTS\config.toml`

The exact path must use platform-native directory discovery rather than hardcoded assumptions about user names.

Example:

```
[general]
log_level = "warn"
log_format = "text"

[models]
cache_dir = ""
default_model = "0.6B-CustomVoice"

[inference]
device = "auto"
max_queue = 8
idle_timeout_seconds = 0

[audio]
sample_rate = 24000
channels = 1
bit_depth = 16
output_device = "default"
playback_enabled = true

[generation]
temperature = 0.7
top_k = 50
top_p = 0.9
repetition_penalty = 1.05
```

The sample generation defaults must be reconciled with the pinned backend's defaults before release. If the backend defaults differ, the configuration must either explicitly override them or omit them.

### **8.2 Precedence**

Configuration precedence, highest first:

1. Explicit command-line arguments.
2. Per-request JSONL values.
3. Configuration file.
4. Component defaults.

The 4D API must follow the same precedence rules.

### **8.3 Environment variables**

The worker may support:

```
QWEN3_TTS_HOME
QWEN3_TTS_CACHE
QWEN3_TTS_CONFIG
QWEN3_TTS_DEVICE
QWEN3_TTS_LOG_LEVEL
HF_HOME
HF_TOKEN
```

Tokens must never be returned by `doctor`, `status`, or `version`.

## **9. Model storage and download management**

### **9.1 Cache layout**

Use a component-owned cache structure:

```
Qwen3TTS/
├── config.toml
├── models/
│   ├── 0.6B-Base/
│   │   ├── model/
│   │   ├── tokenizer/
│   │   └── manifest.json
│   ├── 0.6B-CustomVoice/
│   │   ├── model/
│   │   ├── tokenizer/
│   │   └── manifest.json
│   ├── 1.7B-Base/
│   │   ├── model/
│   │   ├── tokenizer/
│   │   └── manifest.json
│   ├── 1.7B-CustomVoice/
│   │   ├── model/
│   │   ├── tokenizer/
│   │   └── manifest.json
│   └── 1.7B-VoiceDesign/
│       ├── model/
│       ├── tokenizer/
│       └── manifest.json
├── temporary/
└── logs/
```

This is the logical layout. The implementation may use content-addressed shared files to avoid duplicate tokenizer storage, provided the public model paths and manifests remain deterministic.

### **9.2 Installation manifest**

Each installed model must have a manifest containing:

```
{
  "schema_version": 1,
  "model_id": "1.7B-CustomVoice",
  "repository": "Qwen/Qwen3-TTS-12Hz-1.7B-CustomVoice",
  "revision": "resolved-revision",
  "variant": "custom_voice",
  "backend_revision": "pinned-revision",
  "installed_at": "2026-12-19T00:00:00Z",
  "files": [
    {
      "path": "config.json",
      "size": 1234,
      "sha256": "..."
    }
  ],
  "verified": true
}
```

The manifest must be written only after successful installation and validation.

### **9.3 Download safety**

Downloads must:

- Use HTTPS.
- Validate repository identifiers.
- Prevent path traversal.
- Avoid extracting untrusted archive paths.
- Use temporary files.
- Resume only when the server supports reliable range requests.
- Verify available checksums.
- Avoid overwriting an existing working installation until the new one is validated.

### **9.4 Offline operation**

Once models and all required tokenizer files are installed, inference must work without network access.

The worker must not attempt silent network downloads during an offline synthesis request.

If a required file is missing, return `MODEL_INCOMPLETE`.

## **10. IPC architecture**

The 4D component and Rust worker communicate through two logical channels:

1. JSONL control channel.
2. Binary audio channel.

The channels may be implemented using separate pipes, a local socket and a socket pair, or another documented local IPC mechanism.

They must remain logically separate.

The protocol must not embed base64-encoded audio in JSON messages for normal streaming operation.

### **10.1 Transport requirements**

For the initial implementation, the preferred transport is:

- JSONL over worker stdin/stdout.
- Binary audio over a separate local IPC channel.

If a separate channel cannot be created portably through the chosen 4D process-launch mechanism, use a local socket or named pipe.

The transport must be local to the machine and must not expose an unauthenticated network listener.

### **10.2 Message framing**

Each control message is one UTF-8 JSON object followed by one LF byte (`0x0A`).

CRLF input may be accepted for compatibility, but the worker must emit LF.

Messages must not contain literal unescaped newline characters inside JSON strings.

Maximum control-message size: 1 MiB.

Oversized or malformed messages must produce a protocol error when recovery is possible. If framing cannot be recovered, the worker must terminate the connection.

### **10.3 Common envelope**

All messages must include:

```
{
  "protocol": "qwen3-tts",
  "protocol_version": 1,
  "type": "request",
  "id": "unique-message-id",
  "timestamp": "2026-12-19T00:00:00Z",
  "payload": {}
}
```

Fields:

| Field              | Type    | Required | Description              |
| ------------------ | ------- | -------- | ------------------------ |
| `protocol`         | string  | Yes      | Fixed identifier         |
| `protocol_version` | integer | Yes      | Protocol major version   |
| `type`             | string  | Yes      | Message type             |
| `id`               | string  | Yes      | Message ID               |
| `timestamp`        | string  | Yes      | RFC 3339 UTC timestamp   |
| `payload`          | object  | Yes      | Message-specific content |

The `id` must be unique within a worker session.

Responses must contain `reply_to` where they correspond to a request.

### **10.4 Message types**

Client-to-worker:

```
hello
ping
synthesize
cancel
status
load_model
unload_model
list_models
inspect_model
list_voices
list_devices
play
stop_playback
shutdown
```

Worker-to-client:

```
hello
pong
accepted
queued
model_loading
model_loaded
synthesis_started
audio_started
audio_chunk
progress
completed
cancelled
failed
status
model_list
model_info
voice_list
device_list
playback_started
playback_stopped
shutdown_complete
protocol_error
```

A worker may introduce additional message types only through a protocol-versioned extension.

### **10.5 Handshake**

On connection, the client must send:

```
{
  "protocol": "qwen3-tts",
  "protocol_version": 1,
  "type": "hello",
  "id": "client-hello-1",
  "timestamp": "2026-12-19T00:00:00Z",
  "payload": {
    "client_name": "Qwen3TTS 4D Component",
    "client_version": "1.0.0",
    "supported_protocol_versions": [1],
    "requested_features": [
      "synthesis",
      "streaming_audio",
      "cancellation",
      "playback"
    ]
  }
}
```

The worker must reply with:

```
{
  "protocol": "qwen3-tts",
  "protocol_version": 1,
  "type": "hello",
  "id": "worker-hello-1",
  "reply_to": "client-hello-1",
  "timestamp": "2026-12-19T00:00:00Z",
  "payload": {
    "worker_name": "qwen3-tts-4d",
    "worker_version": "1.0.0",
    "backend_version": "resolved-version",
    "supported_protocol_versions": [1],
    "selected_protocol_version": 1,
    "features": [
      "synthesis",
      "streaming_audio",
      "cancellation",
      "playback"
    ]
  }
}
```

If there is no common protocol version, the worker must return `PROTOCOL_VERSION_UNSUPPORTED` and close the connection.

### **10.6 Synthesis request schema**

```
{
  "protocol": "qwen3-tts",
  "protocol_version": 1,
  "type": "synthesize",
  "id": "request-001",
  "timestamp": "2026-12-19T00:00:00Z",
  "payload": {
    "model": "1.7B-CustomVoice",
    "mode": "custom",
    "text": "Hello, world.",
    "language": "English",
    "speaker": "Ryan",
    "instruct": null,
    "reference_audio": null,
    "generation": {
      "temperature": 0.7,
      "top_k": 50,
      "top_p": 0.9,
      "repetition_penalty": 1.05,
      "seed": 42,
      "max_frames": 2048,
      "max_duration_seconds": null,
      "chunk_frames": 10
    },
    "output": {
      "format": "pcm",
      "sample_rate": 24000,
      "channels": 1,
      "bit_depth": 16
    },
    "playback": false
  }
}
```

The values above illustrate the structure. The worker must validate all fields before accepting the job.

### **10.7 Reference audio schema**

```
{
  "path": "/absolute/path/reference.wav",
  "transcript": "The transcript of the reference audio.",
  "mode": "icl"
}
```

`mode` values:

```
icl
x_vector
```

Reference audio must be accessible to the worker process.

The 4D component must either:

- Supply a filesystem path accessible to the worker; or
- Materialize the audio into a managed temporary file before submitting the request.

It must not pass an in-memory 4D picture/blob address to the worker as if it were a filesystem path.

### **10.8 Job acceptance**

The worker must respond immediately to a valid synthesis request:

```
{
  "protocol": "qwen3-tts",
  "protocol_version": 1,
  "type": "accepted",
  "id": "event-001",
  "reply_to": "request-001",
  "timestamp": "2026-12-19T00:00:00Z",
  "payload": {
    "job_id": "job-001",
    "state": "accepted"
  }
}
```

If another inference is active, the worker may respond:

```
{
  "protocol": "qwen3-tts",
  "protocol_version": 1,
  "type": "queued",
  "id": "event-002",
  "reply_to": "request-001",
  "timestamp": "2026-12-19T00:00:00Z",
  "payload": {
    "job_id": "job-001",
    "state": "queued",
    "queue_position": 1
  }
}
```

The worker must not report a job as accepted if validation has failed.

### **10.9 Progress events**

Progress event:

```
{
  "protocol": "qwen3-tts",
  "protocol_version": 1,
  "type": "progress",
  "id": "event-003",
  "timestamp": "2026-12-19T00:00:00Z",
  "payload": {
    "job_id": "job-001",
    "stage": "generating",
    "fraction": 0.45,
    "message": "Generating speech"
  }
}
```

Progress stages:

```
queued
loading_model
preparing_input
generating
decoding
encoding
playing
completed
```

The fraction is optional. It must be omitted when the backend cannot provide a meaningful estimate.

The worker must not fabricate a percentage merely to provide a progress bar.

### **10.10 Audio metadata event**

Before audio chunks are sent, the worker must emit:

```
{
  "protocol": "qwen3-tts",
  "protocol_version": 1,
  "type": "audio_started",
  "id": "event-004",
  "timestamp": "2026-12-19T00:00:00Z",
  "payload": {
    "job_id": "job-001",
    "audio_stream_id": "audio-001",
    "sample_rate": 24000,
    "channels": 1,
    "sample_format": "s16le",
    "encoding": "pcm",
    "streaming": true
  }
}
```

### **10.11 Completion event**

```
{
  "protocol": "qwen3-tts",
  "protocol_version": 1,
  "type": "completed",
  "id": "event-005",
  "timestamp": "2026-12-19T00:00:00Z",
  "payload": {
    "job_id": "job-001",
    "duration_seconds": 3.42,
    "sample_rate": 24000,
    "channels": 1,
    "sample_format": "s16le",
    "total_samples": 82080,
    "output_path": "/path/to/output.wav",
    "audio_stream_id": "audio-001"
  }
}
```

`output_path` may be null when no file output was requested.

### **10.12 Cancellation**

Request:

```
{
  "protocol": "qwen3-tts",
  "protocol_version": 1,
  "type": "cancel",
  "id": "cancel-001",
  "timestamp": "2026-12-19T00:00:00Z",
  "payload": {
    "job_id": "job-001"
  }
}
```

Response:

```
{
  "protocol": "qwen3-tts",
  "protocol_version": 1,
  "type": "cancelled",
  "id": "event-006",
  "reply_to": "cancel-001",
  "timestamp": "2026-12-19T00:00:00Z",
  "payload": {
    "job_id": "job-001",
    "state": "cancelled"
  }
}
```

Cancellation must be idempotent.

The worker must stop producing further audio for the cancelled job as soon as safely possible. It must close or invalidate the corresponding audio stream.

### **10.13 Status request**

```
{
  "protocol": "qwen3-tts",
  "protocol_version": 1,
  "type": "status",
  "id": "status-001",
  "timestamp": "2026-12-19T00:00:00Z",
  "payload": {}
}
```

Response:

```
{
  "protocol": "qwen3-tts",
  "protocol_version": 1,
  "type": "status",
  "id": "event-007",
  "reply_to": "status-001",
  "timestamp": "2026-12-19T00:00:00Z",
  "payload": {
    "worker_state": "ready",
    "active_model": "1.7B-CustomVoice",
    "device": "metal",
    "active_job": null,
    "queue_length": 0,
    "playback_state": "idle"
  }
}
```

### **10.14 Error response**

```
{
  "protocol": "qwen3-tts",
  "protocol_version": 1,
  "type": "failed",
  "id": "event-008",
  "reply_to": "request-001",
  "timestamp": "2026-12-19T00:00:00Z",
  "payload": {
    "job_id": "job-001",
    "error": {
      "code": "MODEL_NOT_INSTALLED",
      "message": "The requested model is not installed.",
      "details": {
        "model": "1.7B-CustomVoice"
      },
      "recoverable": true
    }
  }
}
```

Error messages intended for users must be understandable without Rust or backend knowledge.

Stack traces must never be included in normal JSONL responses.

### **10.15 JSONL protocol rules**

- One JSON object per line.
- UTF-8 only.
- No binary content in JSONL.
- Every request has a unique ID.
- Every correlated response has `reply_to`.
- Every job has a stable `job_id`.
- Events may arrive asynchronously.
- Unknown optional fields must be ignored.
- Unknown message types must produce a protocol error.
- Unknown required fields must produce a validation error.
- Protocol version changes must be explicit.
- The worker must preserve event ordering for a given job.

## **11. Binary audio transport**

### **11.1 Purpose**

The binary channel transports generated PCM data from the worker to the 4D component.

It must not use JSON arrays of samples or base64 strings for normal streaming.

### **11.2 Frame format**

Each binary frame must contain a fixed-size header followed by payload bytes.

Version 1 header:

| Field            | Size    | Type             |
| ---------------- | ------- | ---------------- |
| Magic            | 4 bytes | ASCII `Q3AU`     |
| Version          | 1 byte  | Unsigned integer |
| Frame type       | 1 byte  | Unsigned integer |
| Flags            | 2 bytes | Unsigned integer |
| Stream ID length | 2 bytes | Unsigned integer |
| Sequence number  | 4 bytes | Unsigned integer |
| Payload length   | 4 bytes | Unsigned integer |
| Reserved         | 2 bytes | Zero             |

All multi-byte header integers use little-endian byte order.

The stream ID follows the header as UTF-8 bytes. The audio payload follows the stream ID.

The maximum audio payload per frame is 1 MiB.

### **11.3 Frame types**

| Value | Name          | Meaning              |
| ----- | ------------- | -------------------- |
| 1     | `AUDIO_DATA`  | PCM payload          |
| 2     | `AUDIO_END`   | End of stream        |
| 3     | `AUDIO_ABORT` | Stream cancelled     |
| 4     | `AUDIO_ERROR` | Audio stream failure |

### **11.4 Audio format**

Version 1 must support:

```
PCM signed 16-bit little-endian
Mono
24000 Hz
```

The worker may support additional internal formats, but the 4D IPC contract must normalize to the format above.

If output sample-rate conversion is requested, it must happen in the worker before transmission.

### **11.5 Sequence numbers**

Sequence numbers begin at zero and increase by one for every data frame.

The receiver must detect:

- Missing frames.
- Duplicate frames.
- Out-of-order frames.
- Unexpected stream identifiers.
- Invalid payload lengths.

If the transport guarantees ordered delivery, any sequence discontinuity must be treated as a protocol failure.

### **11.6 Backpressure**

The receiver must be able to indicate that it cannot currently consume audio data.

The worker must not allocate an unlimited queue of PCM buffers.

A bounded buffer must be used. When it fills, the worker must pause production if the backend permits it, or apply a documented buffering strategy.

If the backend cannot pause generation, the worker must use a bounded spool strategy or fail with `AUDIO_BACKPRESSURE`.

The worker must never silently discard audio samples.

### **11.7 Stream completion**

Every stream must end with exactly one terminal frame:

- `AUDIO_END`
- `AUDIO_ABORT`
- `AUDIO_ERROR`

A completed stream must not send additional audio data.

The JSONL `completed`, `cancelled` or `failed` event must agree with the binary stream terminal state.

## **12. Job management and state machine**

### **12.1 Job states**

Every synthesis request must be represented by a job.

Allowed states:

```
created
accepted
queued
loading_model
preparing
generating
decoding
encoding
playing
completed
cancelling
cancelled
failed
```

Terminal states:

```
completed
cancelled
failed
```

A job cannot transition out of a terminal state.

### **12.2 State transitions**

```
created
   |
   v
accepted
   |
   +----------------------+
   |                      |
   v                      v
queued              loading_model
   |                      |
   +----------------------+
              |
              v
          preparing
              |
              v
          generating
              |
              v
           decoding
              |
              v
           encoding
              |
              v
          completed
```

Cancellation may be requested from any nonterminal state:

```
active state
    |
    v
cancelling
    |
    v
cancelled
```

Any nonterminal state may transition to `failed` following an unrecoverable error.

If playback is requested, playback may follow generation or run concurrently with generation when streaming playback is supported.

The implementation must document the actual event sequence for both modes.

### **12.3 Job identity**

Job IDs must be unique within a worker session.

The recommended format is:

```
job-{random-uuid}
```

Job IDs must not be reused while the worker is running.

### **12.4 Queue policy**

Version 1 must permit:

- One active inference job.
- A configurable bounded queue.
- FIFO scheduling.
- Explicit rejection when the queue is full.

Default maximum queue length: 8.

The queue length excludes the currently executing job.

A queued job may be cancelled without loading its model.

### **12.5 Model switching**

The worker must maintain a model manager.

The initial policy is:

- One loaded inference model at a time per worker.
- Reuse the currently loaded model for subsequent requests.
- When a request requires another model, unload the current model before loading the new one unless the backend and available memory justify a documented multi-model strategy.
- Do not switch models while inference is active.
- Report model-loading progress.

The component must not promise instantaneous switching.

### **12.6 Cancellation semantics**

Cancellation must be cooperative.

The worker must:

1. Mark the job as cancelling.
2. Stop accepting new output from that job.
3. Signal the backend cancellation token.
4. Stop audio playback for that job, if active.
5. Close the associated binary audio stream.
6. Release temporary files and buffers.
7. Mark the job as cancelled.
8. Emit the terminal event.

If the backend cannot interrupt an operation immediately, cancellation must be acknowledged as requested, and the worker must finish the earliest safe cleanup step.

The public API must distinguish a cancellation request from confirmed cancellation.

### **12.7 Worker crash recovery**

If the worker process terminates unexpectedly:

- All active jobs become failed from the 4D client's perspective.
- The component must report `WORKER_CRASHED`.
- The component must discard incomplete audio streams.
- Temporary files must be cleaned up when safe.
- The component may restart the worker on the next operation.
- It must not automatically replay a failed synthesis job unless the caller explicitly requests retry.

### **12.8 Timeouts**

The component must support:

- Worker startup timeout.
- Handshake timeout.
- Model load timeout.
- Job timeout.
- Shutdown timeout.

Timeouts must be configurable.

A timeout must not be interpreted as successful completion.

## **13. Audio subsystem**

### **13.1 Internal audio representation**

The normalized internal representation is:

```
Sample rate: 24000 Hz
Channels: 1
Encoding: signed PCM
Bit depth: 16
Byte order: little-endian
```

The backend's native output must be inspected and converted to this format.

The upstream Rust implementation documents a 24 kHz decoder output and standard WAV/PCM16 output. The component should preserve this as its initial native output contract.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://github.com\&sz=32)

GitHub+1



### **13.2 WAV output**

WAV files must use a standard RIFF/WAVE PCM format.

Requirements:

- PCM format code.
- Correct sample rate.
- Correct channel count.
- Correct bit depth.
- Correct byte rate.
- Correct block alignment.
- Correct data chunk length.
- Valid RIFF chunk sizes.
- No invalid or incomplete headers in finalized files.

The worker must write to a temporary file and rename it atomically after successful completion.

If synthesis fails, an incomplete output file must not be presented as a completed WAV file.

### **13.3 File naming**

If the caller does not specify an output path, the CLI must create a filename using:

```
qwen3-tts-YYYYMMDD-HHMMSS.wav
```

The filename must be unique. If a collision occurs, append a numeric suffix.

The 4D API must not create output files unless the caller requests one or uses an API whose documented behaviour includes file output.

### **13.4 Audio conversion**

The audio subsystem must provide:

- Sample-rate conversion.
- Channel conversion where supported.
- PCM bit-depth conversion.
- WAV encoding.
- Optional peak normalization.
- Duration and sample-count calculation.

Resampling must use a quality-appropriate algorithm and must not be implemented by simply changing the WAV sample-rate header.

### **13.5 Reference audio validation**

Reference audio must be checked before backend invocation.

Requirements:

- File exists.
- File is readable.
- File is not empty.
- Format is supported by the audio decoder.
- Sample rate is known.
- Channel count is known.
- Duration is within configured limits.
- Samples contain valid finite values.
- Audio can be converted to the backend's required sample format.

The worker should normalize reference audio to the format required by the backend. The current Rust backend documents automatic reference-audio resampling to 24 kHz; the adapter must verify whether this remains true in the pinned revision rather than relying on it implicitly.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://github.com\&sz=32)

GitHub



### **13.6 Playback**

Playback must be optional.

The worker must support:

- Play generated audio.
- Stop playback.
- Select output device.
- Report playback state.
- Report playback completion.
- Handle device disconnection.
- Handle unavailable audio devices.

Playback must not be required for file generation.

### **13.7 Playback buffering**

Use a bounded playback buffer.

The audio callback must not:

- Perform model inference.
- Perform file I/O.
- Allocate large memory blocks.
- Block waiting for the JSONL control reader.
- Call into 4D.

The callback must consume prepared PCM buffers and handle underruns gracefully.

### **13.8 Device changes**

If the selected audio device disappears during playback:

- Stop playback.
- Emit `AUDIO_DEVICE_LOST`.
- Preserve the generated file if one exists.
- Do not silently switch to a different device unless the caller has explicitly enabled fallback.

## **14. Error model**

### **14.1 Stable error codes**

The worker must expose these public error codes.

| Code                           | Meaning                               |
| ------------------------------ | ------------------------------------- |
| `INVALID_ARGUMENT`             | Invalid request parameter             |
| `INVALID_MODE`                 | Unknown synthesis mode                |
| `UNSUPPORTED_MODE`             | Model does not support requested mode |
| `UNSUPPORTED_LANGUAGE`         | Language unavailable                  |
| `UNSUPPORTED_SPEAKER`          | Speaker unavailable                   |
| `MODEL_NOT_FOUND`              | Model identifier unknown              |
| `MODEL_NOT_INSTALLED`          | Model not downloaded                  |
| `MODEL_INCOMPLETE`             | Required files missing                |
| `MODEL_CORRUPT`                | Model files invalid                   |
| `MODEL_INCOMPATIBLE`           | Model/backend incompatibility         |
| `MODEL_LOAD_FAILED`            | Model failed to load                  |
| `DEVICE_UNAVAILABLE`           | Inference device unavailable          |
| `BACKEND_ERROR`                | Inference backend failure             |
| `SYNTHESIS_FAILED`             | Generation failed                     |
| `CANCELLED`                    | Job cancelled                         |
| `TIMEOUT`                      | Operation timed out                   |
| `QUEUE_FULL`                   | Job queue is full                     |
| `WORKER_CRASHED`               | Worker terminated unexpectedly        |
| `WORKER_NOT_RUNNING`           | No worker available                   |
| `PROTOCOL_ERROR`               | Invalid IPC message                   |
| `PROTOCOL_VERSION_UNSUPPORTED` | No compatible protocol version        |
| `AUDIO_INVALID`                | Invalid audio input                   |
| `AUDIO_DEVICE_LOST`            | Playback device disconnected          |
| `AUDIO_BACKPRESSURE`           | Audio consumer cannot keep up         |
| `AUDIO_ENCODING_FAILED`        | Output encoding failed                |
| `FILE_NOT_FOUND`               | Requested file missing                |
| `FILE_ACCESS_DENIED`           | Insufficient filesystem permissions   |
| `FILE_WRITE_FAILED`            | Output file could not be written      |
| `DOWNLOAD_FAILED`              | Model download failed                 |
| `CHECKSUM_MISMATCH`            | File integrity check failed           |
| `CONFIGURATION_ERROR`          | Invalid configuration                 |
| `INTERNAL_ERROR`               | Unexpected component error            |

### **14.2 Error structure**

Every error must contain:

```
{
  "code": "MODEL_NOT_INSTALLED",
  "message": "The requested model is not installed.",
  "details": {},
  "recoverable": true
}
```

The `details` object may contain diagnostic values, but must not include:

- Authentication tokens.
- Private environment variables.
- User credentials.
- Full stack traces.
- Sensitive data from reference recordings.

### **14.3 Error translation**

Backend errors must be mapped to stable public errors.

The component must not expose raw Rust panic messages or internal dependency error types as its normal public API.

A panic in a worker thread must be caught at the process boundary where possible and reported as a worker failure.

### **14.4 Logging**

Log levels:

```
error
warn
info
debug
trace
```

Logs must go to stderr or the configured log file.

Logs must not include full synthesis text by default. If verbose text logging is enabled, it must be an explicit opt-in.

Reference audio contents must never be logged.

## **15. 4D integration architecture**

### **15.1 Public design**

The public 4D interface must be a class-based API:

```
cs.Qwen3TTS
```

The class should be usable from ordinary 4D code without exposing the IPC protocol.

The implementation must distinguish between:

1. The public 4D class interface.
2. The native plug-in bridge.
3. The worker process.

The public class may be implemented as a 4D project class backed by native plug-in commands. The native plug-in must not attempt to invent a separate object model that conflicts with 4D's class system.

### **15.2 Native plug-in responsibilities**

The native plug-in must:

- Register the native commands required by the 4D wrapper.
- Start and supervise the Rust worker.
- Manage process handles.
- Manage IPC descriptors.
- Receive worker events.
- Maintain safe native-side state.
- Convert worker errors into 4D-compatible errors.
- Ensure no unsafe cross-thread access to 4D runtime objects.
- Clean up on plug-in unload.

The 4D Plugin SDK provides the native C interface for plug-in integration and process-related facilities. The developer must consult the SDK version targeted by the project rather than relying on legacy examples without checking their current equivalents.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://developer.4d.com\&sz=32)

developer.4d.com+1



### **15.3 Worker process creation**

The component must use one documented process-launch mechanism.

Preferred implementation:

- Native plug-in launches the bundled Rust executable.
- Native plug-in owns the process handle.
- Native plug-in owns the control and binary IPC endpoints.
- Worker lifetime is managed by the component.

A 4D `SystemWorker` implementation may be evaluated as an alternative if the minimum supported 4D version provides the necessary process and stream capabilities. It must not be mixed with a second independent process supervisor.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://developer.4d.com\&sz=32)

4D Docs



### **15.4 Threading boundary**

The implementation must assume that 4D runtime objects and values have thread-affinity constraints unless the relevant SDK API explicitly documents otherwise.

The worker reader thread must never directly manipulate:

- 4D objects.
- 4D collections.
- 4D text values.
- 4D picture values.
- 4D process state.
- 4D UI elements.

Instead, worker threads must place plain native event records into a thread-safe queue.

The 4D-facing execution context must drain the queue and perform any 4D object updates or callback invocation in a context approved by the SDK.

### **15.5 Public API design goals**

The public class must support:

- Instance configuration.
- Default configuration.
- Model inspection.
- Voice listing.
- Synchronous synthesis.
- Asynchronous synthesis.
- Playback.
- Cancellation.
- Status inspection.
- Shutdown and cleanup.

The API must not require developers to manually parse JSONL or handle raw binary IPC.

## **16. Public 4D API contract**

The following contracts are normative for the public API. Exact 4D syntax must be implemented according to the target 4D version's class and type-system conventions.

### **16.1 Class:&#x20;**`cs.Qwen3TTS`

Constructor:

```
Class constructor($options : Object)
```

Options:

| Property      | Type    | Default            |
| ------------- | ------- | ------------------ |
| `model`       | Text    | `0.6B-CustomVoice` |
| `device`      | Text    | `auto`             |
| `cacheFolder` | Text    | Platform default   |
| `sampleRate`  | Integer | 24000              |
| `channels`    | Integer | 1                  |
| `bitDepth`    | Integer | 16                 |
| `autoStart`   | Boolean | True               |
| `playback`    | Boolean | False              |
| `logLevel`    | Text    | `warn`             |
| `maxQueue`    | Integer | 8                  |
| `timeout`     | Real    | 0                  |

The constructor must validate options, initialize the object and defer expensive model loading until required.

`autoStart` means start the worker and complete the protocol handshake. It does not mean download or load a model automatically.

### **16.2 Properties**

Public read-only properties:

| Property          | Type           | Description                 |
| ----------------- | -------------- | --------------------------- |
| `version`         | Text           | Component version           |
| `workerVersion`   | Text           | Worker version              |
| `protocolVersion` | Integer        | Negotiated protocol version |
| `state`           | Text           | Worker state                |
| `model`           | Text           | Current default model       |
| `device`          | Text           | Selected inference device   |
| `isReady`         | Boolean        | Worker handshake completed  |
| `isBusy`          | Boolean        | Inference active            |
| `activeJob`       | Object or Null | Current job                 |
| `queueLength`     | Integer        | Number of queued jobs       |

The implementation may expose additional properties, but must not change the meaning of these properties between compatible releases.

### **16.3 Configuration methods**

```
setModel($model : Text)
setDevice($device : Text)
setPlayback($enabled : Boolean)
setAudioOptions($options : Object)
setGenerationOptions($options : Object)
setTimeout($seconds : Real)
```

These methods update the instance's default configuration.

They must not mutate the configuration of a job that has already been accepted.

### **16.4 Lifecycle methods**

```
start() : Object
stop() : Object
restart() : Object
dispose()
```

`start()`:

- Launches the worker if necessary.
- Performs the handshake.
- Negotiates protocol version.
- Initializes worker state.
- Returns status information.

`stop()`:

- Rejects new jobs.
- Requests shutdown.
- Waits up to the configured timeout.
- Terminates the worker if graceful shutdown fails.
- Releases resources.

`restart()`:

- Stops the existing worker.
- Starts a new worker.
- Does not automatically replay jobs.

`dispose()`:

- Releases all instance resources.
- Stops the worker if this instance owns it and no other instance uses it.
- Is safe to call more than once.

### **16.5 Model methods**

```
listModels($options : Object) : Collection
inspectModel($model : Text) : Object
downloadModel($model : Text; $options : Object) : Object
removeModel($model : Text; $options : Object) : Object
```

`listModels()` returns model metadata, installation state and capabilities.

`inspectModel()` returns the verified model configuration and compatibility information.

`downloadModel()` must be asynchronous for large downloads or provide a job object. It must not block the 4D main execution context for the duration of a model download.

`removeModel()` must refuse to remove a loaded or active model unless a safe unload is performed.

### **16.6 Voice methods**

```
listVoices($model : Text; $options : Object) : Collection
```

The result must contain:

```
id
name
description
nativeLanguage
model
```

Properties not available from the model metadata must be omitted or null, not fabricated.

### **16.7 Synchronous synthesis**

```
synthesize($text : Text; $options : Object) : Object
```

This method blocks until synthesis has completed or failed.

It must not be implemented in a way that blocks the 4D UI thread.

The developer must verify the correct 4D execution context and document the restrictions. If a synchronous API cannot be implemented safely in the target environment, it must be implemented as a wrapper around the asynchronous API with a supported waiting mechanism, or omitted rather than creating unsafe behaviour.

Return object:

```
{
  "success": true,
  "jobID": "job-001",
  "duration": 3.42,
  "sampleRate": 24000,
  "channels": 1,
  "format": "wav",
  "path": "/path/to/output.wav",
  "audio": null
}
```

The `audio` property is optional and should not contain an enormous in-memory sample array by default.

### **16.8 Asynchronous synthesis**

```
synthesizeAsync($text : Text; $options : Object) : cs.Qwen3TTSJob
```

This method must return promptly after the worker accepts the request.

The returned job object represents the worker job and provides status, cancellation and completion information.

### **16.9 Convenience methods**

```
speak($text : Text; $options : Object) : Object
speakAndRecord($text : Text; $path : Text; $options : Object) : Object
designVoice($text : Text; $description : Text; $options : Object) : Object
cloneVoice($text : Text; $referenceAudio : Text; $options : Object) : Object
play($path : Text; $options : Object) : Object
stopPlayback() : Object
```

Semantics:

- `speak()` synthesizes and plays.
- `speakAndRecord()` synthesizes, saves and optionally plays.
- `designVoice()` selects a VoiceDesign model and supplies the description.
- `cloneVoice()` selects a Base model and supplies the reference audio.
- `play()` plays an existing audio file through the worker audio subsystem.
- `stopPlayback()` stops current playback.

Convenience methods must use the same validation and request pipeline as `synthesize()`.

### **16.10 Status and diagnostics**

```
status() : Object
doctor($options : Object) : Object
listDevices($type : Text) : Collection
cancel($jobID : Text) : Object
```

`status()` returns worker and job state.

`doctor()` performs diagnostics and must distinguish warnings from fatal errors.

`listDevices()` returns available audio or inference devices.

`cancel()` requests cancellation and returns the cancellation state.

## **17. Job class contract**

### **17.1 Class:&#x20;**`cs.Qwen3TTSJob`

A job object is created by `synthesizeAsync()`.

Properties:

| Property      | Type             | Description             |
| ------------- | ---------------- | ----------------------- |
| `id`          | Text             | Worker job ID           |
| `state`       | Text             | Current job state       |
| `progress`    | Real or Null     | Progress fraction       |
| `stage`       | Text             | Current stage           |
| `text`        | Text             | Original synthesis text |
| `model`       | Text             | Selected model          |
| `createdAt`   | Date or DateTime | Creation time           |
| `startedAt`   | Date or DateTime | Start time              |
| `completedAt` | Date or DateTime | Completion time         |
| `result`      | Object or Null   | Final result            |
| `error`       | Object or Null   | Final error             |

Methods:

```
cancel() : Object
wait($timeout : Real) : Object
isDone() : Boolean
isCancelled() : Boolean
isFailed() : Boolean
getResult() : Object
getError() : Object
```

`wait()` must return a status object rather than silently converting a timeout into a failure.

`getResult()` must fail with a clear error if the job has not completed successfully.

### **17.2 Job events**

The public job object must expose these logical events:

```
onAccepted
onQueued
onStarted
onProgress
onAudioChunk
onCompleted
onCancelled
onError
```

The implementation must follow the target 4D version's supported callback/event conventions.

Callbacks must execute in a safe 4D context. They must never be invoked directly from the native worker reader thread.

### **17.3 Result object**

Successful job result:

```
{
  "success": true,
  "jobID": "job-001",
  "model": "1.7B-CustomVoice",
  "mode": "custom",
  "language": "English",
  "speaker": "Ryan",
  "duration": 3.42,
  "sampleRate": 24000,
  "channels": 1,
  "bitDepth": 16,
  "totalSamples": 82080,
  "path": "/path/to/output.wav",
  "cancelled": false
}
```

### **17.4 Error object**

```
{
  "success": false,
  "jobID": "job-001",
  "code": "SYNTHESIS_FAILED",
  "message": "Speech generation failed.",
  "details": {},
  "recoverable": false
}
```

### **17.5 Object lifetime**

A job object must remain usable after completion.

The worker may discard internal job resources after a configurable retention period, but the 4D job object must retain its final result or error.

Disposing the parent `Qwen3TTS` instance must not invalidate already completed job objects.

For active jobs, disposing the parent must trigger the documented cancellation or detachment policy.

## **18. Native plug-in command boundary**

The native plug-in should expose the smallest practical set of commands to the 4D wrapper.

Suggested internal command groups:

```
Q3TTS_Initialize
Q3TTS_StartWorker
Q3TTS_StopWorker
Q3TTS_SendRequest
Q3TTS_PollEvents
Q3TTS_ReadAudio
Q3TTS_GetStatus
Q3TTS_Dispose
```

These are internal bridge commands, not the public 4D developer API.

The plug-in must use typed parameters and explicit error returns.

It must not expose raw pointers, native thread handles or file descriptors to 4D code.

The native boundary must define ownership of every allocated buffer. All memory returned to 4D must have a documented release mechanism.

### **18.1 Event polling**

The native layer must provide a safe way for the 4D wrapper to retrieve pending events.

It must support:

- Non-blocking polling.
- Bounded event batches.
- Event ordering.
- Worker disconnection notification.
- Queue overflow detection.

The implementation must not rely on an infinite blocking call from the 4D main thread.

### **18.2 Resource ownership**

The native plug-in owns:

- Worker process handle.
- IPC handles.
- Native event queue.
- Native audio buffer queue.
- Instance registry.
- Process cleanup state.

The worker owns:

- Model memory.
- Inference tensors.
- Backend resources.
- Worker-side audio buffers.
- Temporary download and generation resources.

The 4D wrapper owns:

- Public class instances.
- 4D job objects.
- User-visible result objects.
- Callback registrations.

### **18.3 Multiple instances**

Multiple `cs.Qwen3TTS` objects must be supported.

The implementation must decide whether they share a worker or own independent workers.

Version 1 requirement:

- Instances in the same 4D process should share one worker when configuration and model requirements are compatible.
- Instances must retain independent settings and job registries.
- An instance must not shut down a worker still used by another instance.
- Incompatible worker configuration must be rejected or assigned to a separate worker according to a documented policy.

The worker registry must use reference counting or an equivalent explicit ownership model.

### **18.4 Client-server 4D**

The initial release must document whether synthesis occurs on the 4D Server machine or the 4D client machine.

Default policy:

- The worker runs on the machine hosting the component instance.
- A 4D Server process uses server-side model storage and devices.
- A 4D client process uses client-side model storage and devices.

The component must not silently assume that a client-side path is accessible to the server.

If client-server use is not supported in the first release, the component must detect the context and return a clear unsupported-environment error.

## **19. Security and privacy**

### **19.1 Process security**

The worker must:

- Run with the permissions of the owning 4D process.
- Avoid unnecessary elevated privileges.
- Accept only local IPC connections.
- Validate all incoming messages.
- Restrict file access to paths explicitly supplied by the caller.
- Avoid executing arbitrary shell commands.
- Avoid interpreting synthesis text as a command or script.

### **19.2 File access**

All file paths must be validated.

The worker must reject:

- Invalid paths.
- Paths containing prohibited traversal.
- Output paths that resolve to protected application resources.
- Unsupported filesystem objects.
- Files that cannot be read or written.

Symlink handling must be documented, particularly for model cache operations and output paths.

### **19.3 Reference voice data**

Reference audio may contain personal voice data.

The component must:

- Avoid uploading reference audio unless a future explicitly selected remote service requires it.
- Avoid copying reference audio into persistent storage unnecessarily.
- Delete temporary copies when no longer needed.
- Never log reference audio contents.
- Clearly document the temporary-file retention policy.

### **19.4 Network use**

Network access is permitted only for model downloads and other explicitly documented update operations.

Synthesis must not silently transmit text or reference audio to an external service.

### **19.5 Dependency security**

Release builds must:

- Pin dependencies.
- Run dependency vulnerability checks.
- Include a software bill of materials.
- Record license information.
- Document model licenses and third-party notices.

## **20. Platform and build requirements**

### **20.1 Target platforms**

Initial target matrix:

| Platform | Architecture                  | Inference     |
| -------- | ----------------------------- | ------------- |
| macOS    | Apple Silicon                 | Metal and CPU |
| macOS    | Intel                         | CPU           |
| Windows  | x64                           | CPU           |
| Windows  | x64 with supported NVIDIA GPU | CUDA          |

The actual support matrix must reflect the selected backend revision and its build features.

### **20.2 macOS**

Requirements:

- Build for Apple Silicon.
- Build for Intel if the selected 4D version/platform requires it.
- Use Metal only where the backend supports it.
- Provide CPU fallback.
- Package required native libraries.
- Sign and notarize the application/plugin distribution as required by the release channel.

### **20.3 Windows**

Requirements:

- Build x64 release binaries.
- Provide CPU fallback.
- Provide a separately validated CUDA-enabled build if supported.
- Package or document required runtime dependencies.
- Avoid assuming CUDA is installed.
- Detect missing CUDA runtime dependencies before model loading.

### **20.4 Cargo features**

Use explicit build profiles.

Illustrative feature profiles:

```
cpu
metal
cuda
```

The exact feature names must match the pinned backend and must be tested independently.

Do not build a universal binary with incompatible acceleration dependencies merely to simplify packaging.

### **20.5 Build outputs**

The build must produce:

```
qwen3-tts-4d
4D plugin binary
model metadata resources
configuration template
license notices
```

The plug-in must locate the worker executable relative to its installed bundle, not rely on the current working directory or PATH.

### **20.6 Packaging**

The distribution must include:

- Native 4D plug-in.
- Rust worker executable.
- Required native runtime libraries.
- Manifest.
- Default configuration.
- License notices.
- Version information.

Model weights must not be bundled into the standard plug-in package unless a separate distribution explicitly requires it.

### **20.7 Installation verification**

The plug-in must verify:

- Worker executable exists.
- Executable architecture matches the host.
- Required libraries can be loaded.
- Worker version is compatible.
- Protocol handshake succeeds.

An incompatible worker must produce a diagnostic error rather than an unexplained plug-in failure.

## **21. Performance and resource management**

### **21.1 Model loading**

Model loading is expensive and must be lazy.

The worker must report:

```
model_loading
model_loaded
```

The 4D API must expose model loading as an observable state.

### **21.2 Model reuse**

The worker should reuse a loaded model across requests.

It must not reload the model for every synthesis call.

### **21.3 Memory**

The worker must release:

- Temporary tensors.
- Intermediate audio buffers.
- Cancelled job buffers.
- Temporary reference-audio data.
- Completed job resources after retention expiry.

The implementation must document peak memory requirements for each supported model/device combination.

### **21.4 Streaming**

Streaming must be implemented only where supported by the pinned backend.

The worker must distinguish:

- Streaming inference.
- Streaming audio delivery.
- Streaming playback.

These are separate capabilities.

A model may produce audio incrementally while the worker buffers the complete result for file output. The public API must not confuse this with guaranteed real-time playback.

### **21.5 Latency metrics**

The worker should record:

- Worker startup time.
- Model load time.
- Time to first audio.
- Total synthesis time.
- Audio duration.
- Real-time factor.
- Playback startup latency.

These metrics should be available in verbose result objects and diagnostic logs.

### **21.6 Memory limits**

The worker must not attempt to load a model when the system cannot reasonably accommodate it.

Where reliable memory estimates are unavailable, the worker must report that memory suitability could not be determined rather than inventing a guarantee.

### **21.7 Queue limits**

The worker must use bounded queues for:

- Jobs.
- Audio frames.
- Protocol events.
- Playback buffers.

All overflow behaviour must be explicit.

## **22. Project structure**

Suggested repository layout:

```
qwen3-tts-4d/
│
├── Cargo.toml
├── Cargo.lock
├── rust-toolchain.toml
├── README.md
├── LICENSE
│
├── docs/
│   ├── SPECIFICATION.md
│   ├── CLI.md
│   ├── PROTOCOL.md
│   ├── AUDIO_IPC.md
│   ├── MODEL_COMPATIBILITY.md
│   ├── FOUR_D_API.md
│   ├── BUILD.md
│   ├── TESTING.md
│   └── SECURITY.md
│
├── src/
│   ├── main.rs
│   ├── lib.rs
│   │
│   ├── cli/
│   │   ├── mod.rs
│   │   ├── arguments.rs
│   │   ├── commands.rs
│   │   ├── synthesize.rs
│   │   ├── models.rs
│   │   ├── voices.rs
│   │   ├── devices.rs
│   │   └── doctor.rs
│   │
│   ├── server/
│   │   ├── mod.rs
│   │   ├── lifecycle.rs
│   │   ├── scheduler.rs
│   │   ├── jobs.rs
│   │   └── events.rs
│   │
│   ├── protocol/
│   │   ├── mod.rs
│   │   ├── envelope.rs
│   │   ├── messages.rs
│   │   ├── validation.rs
│   │   ├── jsonl.rs
│   │   └── version.rs
│   │
│   ├── audio_ipc/
│   │   ├── mod.rs
│   │   ├── frame.rs
│   │   ├── reader.rs
│   │   ├── writer.rs
│   │   └── stream.rs
│   │
│   ├── backend/
│   │   ├── mod.rs
│   │   ├── adapter.rs
│   │   ├── model.rs
│   │   ├── capabilities.rs
│   │   ├── generation.rs
│   │   └── errors.rs
│   │
│   ├── models/
│   │   ├── mod.rs
│   │   ├── registry.rs
│   │   ├── download.rs
│   │   ├── manifest.rs
│   │   ├── cache.rs
│   │   └── verification.rs
│   │
│   ├── audio/
│   │   ├── mod.rs
│   │   ├── pcm.rs
│   │   ├── resample.rs
│   │   ├── wav.rs
│   │   ├── playback.rs
│   │   └── devices.rs
│   │
│   ├── config/
│   │   ├── mod.rs
│   │   ├── settings.rs
│   │   └── paths.rs
│   │
│   ├── errors/
│   │   ├── mod.rs
│   │   └── codes.rs
│   │
│   └── util/
│       ├── mod.rs
│       ├── hashing.rs
│       ├── filesystem.rs
│       └── logging.rs
│
├── fourd/
│   ├── plugin/
│   │   ├── src/
│   │   ├── Resources/
│   │   └── manifest.json
│   │
│   ├── Classes/
│   │   ├── Qwen3TTS.4dm
│   │   └── Qwen3TTSJob.4dm
│   │
│   └── Methods/
│
├── tests/
│   ├── cli/
│   ├── protocol/
│   ├── audio_ipc/
│   ├── backend/
│   ├── model_manager/
│   ├── integration/
│   └── fixtures/
│
├── scripts/
│   ├── build-macos.sh
│   ├── build-windows.ps1
│   ├── package.sh
│   └── verify-release.sh
│
└── .github/
    └── workflows/
```

The exact 4D project structure must follow the selected 4D version and the plug-in packaging conventions of the SDK.

## **23. Testing strategy**

Testing must be implemented in layers.

### **23.1 Unit tests**

Required unit tests:

- CLI argument parsing.
- Language normalization.
- Speaker normalization.
- Model ID resolution.
- Model/mode compatibility.
- Generation parameter validation.
- Configuration precedence.
- Error mapping.
- Job state transitions.
- Cancellation state transitions.
- JSON serialization.
- JSONL framing.
- Binary audio header encoding.
- Binary audio header decoding.
- PCM conversion.
- WAV encoding.
- Path validation.
- Model manifest validation.

Unit tests must not require model weights or a GPU.

### **23.2 Protocol tests**

A standalone protocol test client must be implemented.

It must test:

- Successful handshake.
- Unsupported protocol version.
- Ping/pong.
- Model listing.
- Model inspection.
- Valid synthesis request.
- Invalid synthesis request.
- Job acceptance.
- Queueing.
- Status retrieval.
- Cancellation.
- Worker shutdown.
- Malformed JSON.
- Oversized JSON.
- Unknown message type.
- Worker termination during a request.

The test client must not depend on the 4D plug-in.

### **23.3 Binary audio tests**

Test:

- Valid frame.
- Invalid magic.
- Invalid version.
- Invalid frame type.
- Invalid payload length.
- Invalid stream ID.
- Sequence discontinuity.
- End-of-stream.
- Cancellation.
- Audio error.
- Maximum-size payload.
- Partial read and write.
- Backpressure.

### **23.4 Backend integration tests**

For every supported model variant:

1. Verify model discovery.
2. Verify model loading.
3. Generate a short sentence.
4. Validate audio format.
5. Validate sample count.
6. Validate nonempty output.
7. Validate WAV output.
8. Validate language parameter handling.
9. Validate model/mode rejection.
10. Validate cancellation where supported.

Reference-audio tests must use properly licensed test recordings.

### **23.5 Audio quality tests**

Automated tests should verify:

- Output is not silent.
- Output is not clipped beyond defined limits.
- Output sample rate is correct.
- Output duration is reasonable.
- Output contains no invalid floating-point values before PCM conversion.
- Resampling preserves expected duration.
- WAV files are readable by independent audio decoders.

Perceptual quality must also be evaluated through human listening tests. Automated numerical checks cannot establish voice quality.

### **23.6 4D integration tests**

Test:

- Component initialization.
- Worker startup.
- Worker version mismatch.
- Model listing.
- Voice listing.
- Synchronous synthesis.
- Asynchronous synthesis.
- Job completion.
- Job cancellation.
- Callback delivery.
- Callback context safety.
- Multiple component instances.
- Shared worker reference counting.
- Worker crash recovery.
- 4D application shutdown.
- Server/client context handling.
- File output.
- Playback.
- Error translation.

### **23.7 Stress tests**

Test:

- Repeated synthesis.
- Long text.
- Rapid cancellation.
- Queue saturation.
- Model switching.
- Repeated worker restart.
- Audio device removal.
- Worker crash during inference.
- Large reference-audio files.
- Insufficient disk space.
- Insufficient memory.

### **23.8 Regression tests**

Every reported production defect must be represented by a reproducible test where practical.

Protocol and CLI compatibility tests must run on every release candidate.

## **24. Acceptance criteria**

The component is not complete merely because a short audio file can be generated.

All of the following must be satisfied.

### **24.1 Backend**

- Pinned Rust backend revision builds reproducibly.
- Backend adapter uses the verified public API.
- All five released model variants are inspected.
- Supported operations are correctly reported.
- Unsupported operations are rejected.
- CPU inference works on the supported CPU targets.
- Metal inference works on the supported Apple Silicon target.
- CUDA inference works on the validated Windows target, if included in the release.
- Backend errors are mapped to stable component errors.

### **24.2 CLI**

- All documented commands exist.
- All documented arguments are parsed.
- `--help` is accurate.
- Exit codes are stable.
- JSON output is valid.
- stdout is not polluted by logs.
- Model download can resume.
- Offline inference works.
- Synthesis output is a valid WAV file.
- All invalid argument combinations are rejected.

### **24.3 IPC**

- Handshake works.
- Protocol version is negotiated.
- JSONL framing is correct.
- Binary audio framing is correct.
- Audio sequence numbers are validated.
- Job states are consistent.
- Cancellation is implemented.
- Backpressure is bounded.
- Worker crash is detected.
- Shutdown is graceful.

### **24.4 4D API**

- `cs.Qwen3TTS` is available.
- Constructor options are validated.
- Worker startup is managed.
- Model discovery works.
- Voice discovery works.
- Synchronous synthesis works safely.
- Asynchronous synthesis works.
- Job objects expose correct state.
- Completion and error callbacks are safe.
- Cancellation works.
- Multiple instances work.
- Worker lifecycle is correct.
- 4D shutdown releases native resources.

### **24.5 Audio**

- Output defaults to mono 24 kHz PCM16 WAV.
- WAV files are valid.
- Resampling is correct.
- Reference audio is validated.
- Playback works on supported devices.
- Playback failure does not destroy generated output.
- Cancellation stops audio delivery.
- No unbounded audio buffer growth occurs.

### **24.6 Packaging**

- Worker executable is bundled.
- Plug-in locates the correct executable.
- Architecture compatibility is checked.
- Required runtime libraries are packaged or documented.
- Installation does not require Python.
- Model weights are downloaded separately.
- Version information is consistent.
- Release notices and licenses are included.

## **25. Implementation sequence**

The developer must follow this order to minimize architectural rework.

### **Phase 1 — Backend feasibility**

1. Pin the Rust backend revision.
2. Build a minimal Rust test program.
3. Load each model variant.
4. Test all model modes.
5. Test reference audio.
6. Test streaming.
7. Test CPU and available accelerators.
8. Document unsupported features.
9. Freeze the adapter interface.

**Deliverable:** Backend feasibility report and working adapter prototype.

Do not begin the full 4D API before this phase is complete.

### **Phase 2 — Core Rust library**

1. Implement canonical request and response types.
2. Implement model registry.
3. Implement model capability discovery.
4. Implement validation.
5. Implement backend adapter.
6. Implement model cache.
7. Implement audio normalization.
8. Implement WAV output.
9. Implement structured errors.

**Deliverable:** Rust library that can synthesize without a CLI or 4D.

### **Phase 3 — CLI**

1. Implement global argument handling.
2. Implement `version`.
3. Implement `doctor`.
4. Implement model commands.
5. Implement voice commands.
6. Implement device commands.
7. Implement `synthesize`.
8. Implement exit codes.
9. Implement JSON output.
10. Add CLI tests.

**Deliverable:** Usable standalone executable.

### **Phase 4 — Worker and IPC**

1. Implement JSONL framing.
2. Implement protocol version negotiation.
3. Implement worker lifecycle.
4. Implement model loading events.
5. Implement job scheduler.
6. Implement cancellation.
7. Implement binary audio framing.
8. Implement backpressure.
9. Implement crash handling.
10. Implement protocol conformance tests.

**Deliverable:** Persistent worker usable by an independent test client.

### **Phase 5 — Native 4D bridge**

1. Establish the target 4D SDK version.
2. Implement plug-in initialization.
3. Implement worker process launch.
4. Implement native IPC.
5. Implement event queue.
6. Implement thread-safe resource ownership.
7. Implement worker cleanup.
8. Implement 4D error translation.

**Deliverable:** Native bridge that starts and controls the worker.

### **Phase 6 — Public 4D classes**

1. Implement `cs.Qwen3TTS`.
2. Implement configuration methods.
3. Implement lifecycle methods.
4. Implement model methods.
5. Implement voice methods.
6. Implement synchronous synthesis.
7. Implement asynchronous synthesis.
8. Implement `cs.Qwen3TTSJob`.
9. Implement callback delivery.
10. Implement playback methods.

**Deliverable:** Complete public 4D API.

### **Phase 7 — Packaging and acceptance**

1. Build all target platforms.
2. Package the worker and plug-in.
3. Test installation.
4. Test model download.
5. Test offline operation.
6. Run integration tests.
7. Run stress tests.
8. Run audio quality tests.
9. Run acceptance checklist.
10. Prepare release documentation.

**Deliverable:** Release candidate.

## **26. Release and compatibility policy**

### **26.1 Versioning**

Use semantic versioning.

```
MAJOR.MINOR.PATCH
```

- MAJOR: incompatible public API or protocol change.
- MINOR: backward-compatible features.
- PATCH: bug fixes and compatible improvements.

### **26.2 Protocol versioning**

The JSONL protocol has its own version.

Version 1 is:

```
qwen3-tts protocol 1
```

A worker must explicitly reject unsupported major protocol versions.

### **26.3 CLI compatibility**

Existing commands and documented arguments must remain compatible within a major version.

An argument must not silently change meaning between minor releases.

### **26.4 4D API compatibility**

Public method names, argument meanings and result structures must remain compatible within a major version.

New optional properties may be added without breaking existing clients.

### **26.5 Backend upgrades**

Upgrading the upstream Rust backend requires:

1. Review of upstream API changes.
2. Revalidation of model support.
3. Revalidation of model compatibility.
4. Revalidation of generation options.
5. Revalidation of streaming behaviour.
6. Revalidation of reference audio.
7. Regression tests.
8. Updated backend revision metadata.

An upstream backend upgrade must not automatically change the component's public behaviour.

## **27. Documentation deliverables**

The release must include:

| Document                 | Purpose                              |
| ------------------------ | ------------------------------------ |
| `README.md`              | Installation and quick start         |
| `CLI.md`                 | Complete CLI reference               |
| `PROTOCOL.md`            | JSONL control protocol               |
| `AUDIO_IPC.md`           | Binary audio transport               |
| `FOUR_D_API.md`          | 4D class and method reference        |
| `MODEL_COMPATIBILITY.md` | Model and operation matrix           |
| `BUILD.md`               | Build and packaging instructions     |
| `TESTING.md`             | Test procedures                      |
| `SECURITY.md`            | Security and privacy model           |
| `CHANGELOG.md`           | Release history                      |
| `LICENSES.md`            | Dependency and model license notices |

The documentation must be generated or validated against implementation definitions where possible. Avoid maintaining different, contradictory copies of method signatures and protocol schemas.

## **28. Final architectural decisions**

The following decisions define the intended version 1 implementation.

| Concern                 | Decision                                                                 |
| ----------------------- | ------------------------------------------------------------------------ |
| Product                 | Qwen3-TTS 4D component                                                   |
| Public 4D class         | `cs.Qwen3TTS`                                                            |
| Job class               | `cs.Qwen3TTSJob`                                                         |
| Worker executable       | `qwen3-tts-4d`                                                           |
| Implementation language | Rust                                                                     |
| Inference backend       | TrevorS `qwen3-tts-rs`, pinned revision                                  |
| Inference framework     | Candle through the selected backend                                      |
| 4D integration          | Native plug-in bridge plus public 4D class wrapper                       |
| Process architecture    | Separate worker process                                                  |
| Control protocol        | Versioned JSONL                                                          |
| Audio IPC               | Separate binary PCM stream                                               |
| Default audio           | 24 kHz, mono, signed PCM16                                               |
| Default file            | WAV                                                                      |
| Playback                | CPAL or validated equivalent                                             |
| Model loading           | Lazy                                                                     |
| Model reuse             | Reuse currently loaded model                                             |
| Active inference        | One per worker                                                           |
| Queue                   | FIFO, bounded                                                            |
| Cancellation            | Cooperative                                                              |
| Model storage           | Component-owned cache                                                    |
| Model downloads         | Hugging Face-compatible                                                  |
| Default model           | 0.6B CustomVoice                                                         |
| Model variants          | All five released variants                                               |
| Voice modes             | Preset, design, ICL clone, x-vector clone                                |
| Initial languages       | Ten released languages, subject to model/backend verification            |
| Initial platforms       | macOS and Windows                                                        |
| Acceleration            | Metal, CPU and validated CUDA                                            |
| Distribution            | Native 4D plug-in and bundled Rust worker; weights downloaded separately |

## **29. Technical references and implementation constraints**

The developer must use these sources as the authoritative technical references for the initial implementation.

1\. **Qwen3-TTS official repository** — model architecture, model variants, supported languages and official usage:\


[QwenLM/Qwen3-TTS](https://github.com/QwenLM/Qwen3-TTS?utm_source=chatgpt.com)

2\. **Qwen3-TTS Hugging Face collection** — released model repositories and tokenizer:\


[Hugging Face collection reference supplied in the project context](https://huggingface.co/collections/nvidia/parakeet-asr?utm_source=chatgpt.com)



[Qwen model repository](https://huggingface.co/Qwen?utm_source=chatgpt.com)

3\. **Rust inference backend** — Rust implementation, model loading, generation, streaming, device support and current limitations:\


[TrevorS/qwen3-tts-rs](https://github.com/TrevorS/qwen3-tts-rs?utm_source=chatgpt.com)

4\. **4D Plugin SDK** — native plug-in API, process integration, memory and execution constraints:\


[4D Plugin SDK](https://github.com/4d/4D-Plugin-SDK?utm_source=chatgpt.com)

5\. **4D Plugin API documentation:**\


[4D Plugin API documentation](https://developer.4d.com/4D-Plugin-SDK/?utm_source=chatgpt.com)

6\. **4D SystemWorker documentation** — reference for the alternative process-launch mechanism, if evaluated:\


[4D SystemWorker](https://developer.4d.com/docs/API/SystemWorkerClass?utm_source=chatgpt.com)

### **29.1 Mandatory pre-implementation verification**

The developer must not treat this specification as evidence that every proposed integration point already exists upstream.

Before implementation, verify:

- The exact backend crate version and public Rust API.
- The exact feature flags and platform build requirements.
- The actual streaming API and cancellation limitations.
- The exact model and tokenizer file requirements.
- The exact generation option ranges and defaults.
- The exact supported device combinations.
- The target 4D version and its SDK compatibility.
- The native process and threading APIs available in that SDK.
- The availability and behaviour of the required 4D class and callback mechanisms.

Any discrepancy must be recorded in a short technical decision record before the affected interface is implemented.

The developer must not silently change the public contracts to accommodate an upstream limitation. If a contract cannot be implemented as written, document the limitation and obtain approval for the change.

## **30. Definition of done**

The project is finished when a developer can install the component, write ordinary 4D code, and synthesize speech without having to understand the Rust backend, manage the worker process, or interact with IPC.

The following must work as a complete end-to-end example:

```
var $tts : cs.Qwen3TTS
var $job : cs.Qwen3TTSJob
var $result : Object

$tts:=cs.Qwen3TTS.new({
    model: "1.7B-CustomVoice";
    device: "auto"
})

$job:=$tts.synthesizeAsync(
    "Hello. This is speech generated by Qwen3-TTS.",
    {
        language: "English";
        speaker: "Ryan";
        output: {
            path: Folder(fk desktop folder).file("qwen3-demo.wav").platformPath
        }
    }
)

$result:=$job.wait(300)

If ($job.isFailed())
    ALERT($job.getError().message)
Else
    ALERT("Speech generated successfully.")
End if

$tts.dispose()
```

The exact 4D syntax and folder-path API must be checked against the selected 4D version during implementation. This example expresses the intended public API rather than prescribing an unverified SDK syntax detail.

A developer must also be able to perform the equivalent operation without 4D:

```
qwen3-tts-4d models download 1.7B-CustomVoice

qwen3-tts-4d synthesize \
  --model 1.7B-CustomVoice \
  --mode custom \
  --text "Hello. This is speech generated by Qwen3-TTS." \
  --language English \
  --speaker Ryan \
  --output qwen3-demo.wav
```

**The 4D API and CLI must produce equivalent synthesis results when given equivalent model, input text, language, voice and generation settings.**

That equivalence, together with the protocol, lifecycle, platform, error-handling and acceptance requirements above, defines the deliverable.

**Important correction:** I need to stop and correct the document above. I carried over a Qwen3-TTS design from unrelated context, but the project in this conversation is the **NVIDIA Parakeet ASR 4D component**, using `parakeet-rs` and the `Transcribepsy2` CLI design as its compatibility reference. The Qwen3-TTS specification above is therefore not the document you asked for. Please disregard it.

I’m replacing it with the Parakeet ASR implementation specification, including the model matrix, transcription and timestamp contracts, CLI, JSONL protocol, Rust worker, 4D API, audio handling, and acceptance tests.

# **Developer Implementation Specification**

## **Parakeet ASR 4D Component**

**Document type:** Full implementation specification\
**Product:** Native 4D speech-recognition component\
**Primary inference library:** `parakeet-rs`\
**Implementation language:** Rust\
**Public 4D class:** `cs.Parakeet`\
**Worker executable:** `parakeet-4d`\
**CLI design precedent:** `Transcribepsy2`\
**Control protocol:** Versioned JSONL\
**Audio input:** 16 kHz mono PCM, normalized internally to floating-point samples\
**Primary output:** Structured transcription with optional word and sentence timestamps

## **1. Project purpose**

Develop a native 4D component that provides speech recognition using NVIDIA Parakeet model families through the Rust library `parakeet-rs`.

The component must provide a consistent, practical interface for:

- Transcribing audio files.
- Transcribing audio supplied from 4D memory.
- Recognizing English and supported multilingual speech.
- Producing punctuation and capitalization where supported by the model.
- Producing word-level and sentence-level timestamps where supported.
- Processing long recordings.
- Performing streaming transcription where supported.
- Identifying speakers where supported by the selected model and diarization subsystem.
- Returning structured transcription results to 4D.
- Exporting results as JSON, SRT, VTT, TXT and other useful formats.
- Inspecting installed models and their capabilities.
- Managing model downloads and local caches.
- Running inference on CPU or supported acceleration backends.

The component must also provide a standalone CLI whose argument conventions are compatible with the design approach established by `Transcribepsy2`.

The CLI and 4D component must use the same Rust implementation, model registry, audio-processing pipeline, configuration system and transcription result structures.

## **2. Scope and boundaries**

### **2.1 In scope**

1. A native 4D plug-in.
2. A public 4D class API.
3. A Rust worker executable.
4. A stable CLI.
5. A versioned JSONL control protocol.
6. Binary audio transport for streaming input and output events where required.
7. Model discovery, installation and verification.
8. Audio decoding and resampling.
9. Offline transcription.
10. Long-form transcription.
11. Timestamp extraction.
12. Streaming transcription for supported models.
13. Speaker attribution and diarization for supported models.
14. Structured result serialization.
15. Platform-specific builds and packaging.
16. Automated testing.

### **2.2 Out of scope for version 1**

- Training or fine-tuning acoustic models.
- Model conversion from NeMo checkpoints.
- Arbitrary ONNX graph modification.
- Cloud transcription services.
- Translation.
- Text-to-speech.
- Speaker voice cloning.
- Forced alignment using a separate alignment model.
- Audio editing or noise-removal workstation features.
- Guaranteed diarization for models that do not provide speaker information.

These may be added later without changing the basic public transcription contract.

## **3. Core architecture**

The component must separate 4D integration from inference.

```
┌─────────────────────────────────────────────────────────────┐
│                         4D Application                      │
│                                                             │
│  ┌───────────────────────────────────────────────────────┐  │
│  │                   cs.Parakeet                         │  │
│  │                                                       │  │
│  │  Transcription API / options / jobs / results         │  │
│  └──────────────────────────┬────────────────────────────┘  │
│                             │                               │
│  ┌──────────────────────────▼────────────────────────────┐  │
│  │                   Native 4D Plugin                    │  │
│  │                                                       │  │
│  │  Process supervision / IPC / callbacks / conversion  │  │
│  └──────────────────────────┬────────────────────────────┘  │
└─────────────────────────────┼───────────────────────────────┘
                              │
                    JSONL control protocol
                     Binary audio transport
                              │
┌─────────────────────────────▼───────────────────────────────┐
│                       parakeet-4d                           │
│                        Rust worker                          │
│                                                             │
│  ┌───────────────────────────────────────────────────────┐  │
│  │                       CLI                             │  │
│  └───────────────────────────────────────────────────────┘  │
│                                                             │
│  ┌───────────────────────────────────────────────────────┐  │
│  │                  Request Manager                      │  │
│  │                                                       │  │
│  │  Validation / scheduling / cancellation / events     │  │
│  └──────────────────────────┬────────────────────────────┘  │
│                             │                               │
│  ┌──────────────────────────▼────────────────────────────┐  │
│  │                    Audio Pipeline                     │  │
│  │                                                       │  │
│  │  Decode / resample / channel mix / normalize / chunk  │  │
│  └──────────────────────────┬────────────────────────────┘  │
│                             │                               │
│  ┌──────────────────────────▼────────────────────────────┐  │
│  │                   Model Registry                      │  │
│  │                                                       │  │
│  │  Model metadata / capabilities / model loading        │  │
│  └──────────────────────────┬────────────────────────────┘  │
│                             │                               │
│  ┌──────────────────────────▼────────────────────────────┐  │
│  │                    parakeet-rs                        │  │
│  │                                                       │  │
│  │  CTC / TDT / EOU / Nemotron / Unified / other models  │  │
│  │  ONNX Runtime or supported Burn execution backend    │  │
│  └───────────────────────────────────────────────────────┘  │
│                                                             │
│  ┌───────────────────────────────────────────────────────┐  │
│  │                  Result Processor                     │  │
│  │                                                       │  │
│  │  Timestamps / segments / speakers / export formats   │  │
│  └───────────────────────────────────────────────────────┘  │
└─────────────────────────────────────────────────────────────┘
```

### **3.1 Architectural rules**

- The inference engine must run outside the 4D process.
- The 4D plug-in must not link directly against ONNX Runtime or Burn.
- The worker must own model memory and inference resources.
- The CLI must use the same Rust library as the server.
- The public 4D API must not expose Rust types.
- All model-specific differences must be normalized into a stable internal representation.
- Audio processing must be centralized and shared by the CLI and 4D API.
- Model capabilities must be discovered from the model registry and verified metadata.
- The component must not advertise functionality unsupported by the selected model.

## **4. Technology choices**

| Concern                             | Required technology                                      |
| ----------------------------------- | -------------------------------------------------------- |
| Core implementation                 | Rust                                                     |
| ASR implementation                  | `parakeet-rs`                                            |
| Default inference runtime           | ONNX Runtime, unless the selected Burn build is approved |
| Alternative inference runtime       | Burn, where supported and validated                      |
| CLI parser                          | `clap`                                                   |
| JSON serialization                  | Serde                                                    |
| Configuration                       | TOML                                                     |
| Async process and protocol handling | Tokio or equivalent                                      |
| Logging                             | `tracing`                                                |
| Audio file decoding                 | Symphonia or another validated decoder                   |
| Audio output encoding               | WAV/PCM encoder                                          |
| Resampling                          | A high-quality Rust resampling implementation            |
| Checksums                           | SHA-256                                                  |
| Cancellation                        | Cancellation token or equivalent                         |
| 4D integration                      | Native 4D Plug-in SDK                                    |
| Control protocol                    | JSONL                                                    |
| Audio IPC                           | Binary framed PCM                                        |

### **4.1&#x20;**`parakeet-rs`

Primary dependency:

[altunenes/parakeet-rs](https://github.com/altunenes/parakeet-rs?utm_source=chatgpt.com)

The current project documentation describes:

- CTC transcription.
- TDT transcription.
- Multilingual TDT with automatic language detection.
- Parakeet Ultra.
- End-of-utterance streaming recognition.
- Nemotron streaming recognition.
- Unified offline and buffered streaming recognition.
- Multitalker recognition.
- Cohere Transcribe.
- Sortformer diarization.
- Word/token timestamps for supported model families.

It also documents 16 kHz mono audio as the standard input and notes that some offline CTC/TDT model paths have practical recording-length limits.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://github.com\&sz=32)

GitHub+2



The project must pin a tested `parakeet-rs` version or Git revision. It must not depend on an unpinned `master` branch.

### **4.2 Backend integration constraint**

The `parakeet-rs` API is the inference boundary.

The component must not duplicate the acoustic model, tokenizer, decoder or ONNX execution logic.

The component may implement:

- Audio decoding.
- Resampling.
- Long-form segmentation.
- Request scheduling.
- Result normalization.
- Subtitle formatting.
- JSON output.
- File management.
- IPC.
- 4D integration.

It must not reimplement model-specific decoding unless a documented upstream limitation requires a separately approved extension.

### **4.3 Backend version policy**

The release must record:

```
component_version
worker_version
protocol_version
parakeet_rs_version
parakeet_rs_git_revision
inference_runtime
inference_runtime_version
rustc_version
build_target
enabled_features
```

These must be available through:

```
parakeet-4d version --verbose
```

and the JSONL handshake.

## **5. Model family and compatibility matrix**

This section defines the model registry and the initial support policy.

An important distinction must be maintained between:

1. NVIDIA Parakeet model families.
2. Other ASR models supported by `parakeet-rs`.
3. Auxiliary diarization models.

The component must not label every model supported by `parakeet-rs` as an NVIDIA Parakeet model.

### **5.1 Primary Parakeet models**

The following model families must be represented in the model registry.

| Model                      | Architecture   | Language     | Processing | Timestamps                             |
| -------------------------- | -------------- | ------------ | ---------- | -------------------------------------- |
| `parakeet-ctc-0.6b`        | CTC            | English      | Offline    | Token/word, subject to backend support |
| `parakeet-tdt-0.6b-v2`     | TDT            | English      | Offline    | Yes                                    |
| `parakeet-tdt-0.6b-v3`     | TDT            | 25 languages | Offline    | Yes                                    |
| `parakeet-tdt-1.1b`        | TDT            | English      | Offline    | Yes                                    |
| `parakeet-tdt_ctc-1.1b`    | Hybrid TDT/CTC | English      | Offline    | Yes                                    |
| `parakeet-tdt_ctc-0.6b-ja` | Hybrid TDT/CTC | Japanese     | Offline    | Yes                                    |
| `parakeet-ctc-1.1b`        | CTC            | English      | Offline    | Backend-dependent                      |

The exact model inventory must be checked against the selected `parakeet-rs` revision and the official NVIDIA model collection before release. NVIDIA's NeMo model catalogue identifies multiple Parakeet architectures and language-specific variants.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://docs.nvidia.com\&sz=32)

NeMo-Speech+1



### **5.2 Extended models supported by the backend**

These models may be registered as optional model families, but must be distinguished from Parakeet-branded checkpoints.

| Model family      | Architecture/use          | Language coverage     | Processing                     |
| ----------------- | ------------------------- | --------------------- | ------------------------------ |
| Parakeet Ultra    | TDT fine-tune             | Multilingual          | Offline                        |
| Orukeet           | TDT fine-tune             | Multilingual          | Offline                        |
| Parakeet EOU      | End-of-utterance ASR      | English               | Streaming                      |
| Nemotron Speech   | Cache-aware streaming ASR | English               | Streaming                      |
| Nemotron 3.5 ASR  | Cache-aware streaming ASR | Multilingual variants | Streaming                      |
| Parakeet Unified  | RNNT                      | English               | Offline and buffered streaming |
| Multitalker       | Multi-speaker ASR         | Model-dependent       | Streaming                      |
| Cohere Transcribe | Encoder-decoder ASR       | 14 languages          | Offline/long-form              |

The model registry must identify each family by its actual model identity, architecture, language support and backend type.

### **5.3 Auxiliary diarization models**

Diarization models are not transcription models.

They must be represented separately.

Initial supported auxiliary model:

```
Nemotron-3 Diarization / Sortformer
```

The backend documents diarization configurations with speaker counts up to eight and separate streaming profiles. The actual profile and model version must be verified against the pinned backend.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://github.com\&sz=32)

GitHub+1



### **5.4 Capability matrix**

The component must use a capability matrix like the following.

| Capability                   | CTC                    | TDT                    | EOU             | Nemotron        | Unified           | Multitalker     | Cohere            |
| ---------------------------- | ---------------------- | ---------------------- | --------------- | --------------- | ----------------- | --------------- | ----------------- |
| Offline transcription        | Yes                    | Yes                    | No              | No              | Yes               | Model-dependent | Yes               |
| Streaming input              | No                     | No                     | Yes             | Yes             | Yes               | Yes             | No                |
| Automatic language detection | Model-dependent        | Yes                    | Model-dependent | Model-dependent | Model-dependent   | Model-dependent | Model-dependent   |
| Word/token timestamps        | Yes, backend-dependent | Yes                    | Not guaranteed  | Not guaranteed  | Backend-dependent | Model-dependent | Backend-dependent |
| Sentence timestamps          | Derived where possible | Derived where possible | Derived         | Derived         | Derived           | Derived         | Derived           |
| Punctuation                  | Yes                    | Yes                    | Model-dependent | Yes             | Yes               | Model-dependent | Yes               |
| Speaker attribution          | No                     | No                     | No              | No              | No                | Yes             | No                |
| Long-form                    | Chunked                | Chunked                | Streaming       | Streaming       | Buffered          | Streaming       | Yes               |

This table is a high-level capability guide. Runtime capability metadata is authoritative.

### **5.5 Model identifiers**

Use stable component IDs.

Examples:

```
parakeet-ctc-0.6b
parakeet-tdt-0.6b-v2
parakeet-tdt-0.6b-v3
parakeet-tdt-1.1b
parakeet-tdt-ctc-1.1b
parakeet-tdt-ctc-0.6b-ja
parakeet-ultra
parakeet-eou
nemotron-streaming-en
parakeet-unified-en-0.6b
multitalker-parakeet
cohere-transcribe
```

The registry must also preserve the original repository identifier and revision.

### **5.6 Model metadata schema**

Each registered model must have metadata equivalent to:

```
{
  "id": "parakeet-tdt-0.6b-v3",
  "name": "Parakeet TDT 0.6B V3",
  "publisher": "NVIDIA",
  "repository": "nvidia/parakeet-tdt-0.6b-v3",
  "backend": "parakeet_rs",
  "architecture": "tdt",
  "parameters": "0.6B",
  "languages": ["auto"],
  "processing": {
    "offline": true,
    "streaming": false,
    "long_form": true
  },
  "capabilities": {
    "punctuation": true,
    "capitalization": true,
    "word_timestamps": true,
    "sentence_timestamps": true,
    "speaker_diarization": false
  },
  "audio": {
    "sample_rate": 16000,
    "channels": 1,
    "sample_format": "f32"
  },
  "installed": false
}
```

The example is illustrative. The registry must populate language codes, timestamp support, model file requirements and other fields from verified model metadata.

### **5.7 Language identifiers**

Use BCP-47 language tags where the model provides locale-level identifiers.

Examples:

```
en
en-US
ja
ja-JP
de
fr
es
it
pt
nl
ru
```

For multilingual models that perform automatic language detection, use:

```
auto
```

The component must not expose a language selector for an English-only model as if it could translate or recognize arbitrary languages.

### **5.8 Model compatibility validation**

Before inference, validate:

- Model ID.
- Model architecture.
- Language support.
- Offline or streaming mode.
- Timestamp mode.
- Speaker attribution requirement.
- Required auxiliary models.
- Audio format.
- Long-form settings.
- Execution provider.

Invalid combinations must return a structured error before inference starts.

Examples:

- CTC model with a streaming session: reject.
- TDT multilingual model with `language=auto`: valid.
- English-only CTC model with `language=ja`: reject.
- Multitalker model without required diarization assets: reject.
- EOU model with offline timestamp request: reject unless the adapter explicitly supports a compatible output mode.
- Cohere model with unsupported locale: reject.

## **6. Rust backend implementation**

### **6.1 Dependency declaration**

The Rust project must use a pinned dependency declaration.

Illustrative dependency:

```
[dependencies]
parakeet-rs = {
    version = "0.4.4",
    default-features = false,
    features = ["burn"]
}
```

This is a CPU/Burn-oriented example, not the universal release configuration. The actual feature set must be selected per target.

The currently documented `parakeet-rs` 0.4 series adds a pure-Rust Burn backend alongside ONNX Runtime. The project documents CPU and GPU execution options and feature-specific builds.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://docs.rs\&sz=32)

Docs.rs+1



The developer must verify the exact crates.io release and feature list before pinning it.

### **6.2 Runtime strategy**

The implementation must support two backend configurations.

**Configuration A — ONNX Runtime**

- Uses `parakeet-rs` ONNX Runtime integration.
- Uses supported ONNX Execution Providers.
- Requires compatible runtime libraries.
- Must verify runtime availability before model loading.

**Configuration B — Burn**

- Uses the pure-Rust Burn backend where supported.
- Avoids shipping ONNX Runtime when built with `default-features = false`.
- Must validate the selected GPU backend and its platform dependencies.
- Must demonstrate output parity against ONNX Runtime for the supported model set.

The two configurations must expose the same component API.

### **6.3 Execution provider selection**

Canonical device values:

```
auto
cpu
cuda
webgpu
directml
tensorrt
migraphx
metal
vulkan
```

Only providers compiled into the executable may be selected.

`auto` must:

1. Detect available providers.
2. Check whether the selected provider supports the selected model.
3. Attempt initialization.
4. Fall back only when the fallback is explicitly allowed.
5. Report the actual provider used.

The worker must report both the requested and selected provider.

Do not claim that a provider is available merely because its name is recognized.

### **6.4 Backend adapter interface**

Create a component-owned abstraction.

```
pub trait AsrBackend: Send {
    fn inspect_model(
        &self,
        model_path: &Path,
    ) -> Result<ModelInfo, BackendError>;

    fn load_model(
        &self,
        model_path: &Path,
        config: ExecutionConfig,
    ) -> Result<Box<dyn LoadedAsrModel>, BackendError>;
}

pub trait LoadedAsrModel: Send {
    fn capabilities(&self) -> ModelCapabilities;

    fn transcribe(
        &mut self,
        audio: &AudioBuffer,
        options: &TranscriptionOptions,
        cancel: &CancellationToken,
    ) -> Result<TranscriptionResult, BackendError>;
}
```

For streaming models, define a separate streaming interface:

```
pub trait StreamingAsrModel: Send {
    fn start_session(
        &mut self,
        options: &StreamingOptions,
    ) -> Result<SessionId, BackendError>;

    fn push_audio(
        &mut self,
        session: SessionId,
        samples: &[f32],
        end_of_stream: bool,
    ) -> Result<Vec<TranscriptionEvent>, BackendError>;

    fn end_session(
        &mut self,
        session: SessionId,
    ) -> Result<TranscriptionResult, BackendError>;

    fn cancel_session(
        &mut self,
        session: SessionId,
    ) -> Result<(), BackendError>;
}
```

These are component-owned abstractions. They are not assertions that `parakeet-rs` implements these exact traits.

The adapter must map the actual backend API into these stable interfaces.

### **6.5 Model-specific adapters**

Implement separate adapter modules:

```
CtcAdapter
TdtAdapter
EouAdapter
NemotronAdapter
UnifiedAdapter
MultitalkerAdapter
CohereAdapter
SortformerAdapter
```

Only implement adapters included in the release scope.

The adapter must own model-specific details such as:

- Model construction.
- Model-specific audio preparation.
- Timestamp mode selection.
- Streaming chunk size.
- Language selection.
- Model-specific result conversion.
- Model-specific cancellation limitations.
- Auxiliary model requirements.

### **6.6 Backend initialization**

ONNX Runtime initialization must be managed at process scope where required by the selected library.

If the backend requires one shared ONNX Runtime environment, initialize it once and pass the corresponding execution configuration to all models.

Do not create independent ONNX environments per job.

For Burn builds, initialize the selected backend/device once and reuse it where possible.

### **6.7 Model loading**

Model loading must be lazy.

The worker must:

1. Resolve the component model ID.
2. Resolve the installed model path.
3. Verify required files.
4. Initialize the selected runtime.
5. Construct the backend model.
6. Inspect actual capabilities.
7. Cache the loaded model.
8. Emit `model_loaded`.

The model manager must not claim a model is ready merely because its files exist.

### **6.8 Thread safety**

The developer must inspect the actual `Send` and `Sync` characteristics of each `parakeet-rs` model type.

Do not assume that every model object can be called concurrently.

If a model is mutable or not safe for concurrent calls, place it behind a dedicated worker task or mutex.

The initial design must use one active inference operation per loaded model instance.

Multiple models may be loaded only if resource constraints and backend thread-safety have been verified.

### **6.9 Audio buffer type**

Define a component-owned audio representation:

```
pub struct AudioBuffer {
    pub samples: Vec<f32>,
    pub sample_rate: u32,
    pub channels: u16,
    pub duration_seconds: f64,
}
```

The canonical model input is:

```
16,000 Hz
Mono
f32
Normalized waveform
```

Input files may be in other supported formats. They must be decoded and converted before reaching the model adapter.

### **6.10 Transcription request**

```
pub struct TranscriptionRequest {
    pub request_id: String,
    pub model_id: String,
    pub input: AudioInput,
    pub options: TranscriptionOptions,
    pub output: OutputOptions,
}

pub enum AudioInput {
    File(PathBuf),
    Inline(AudioBuffer),
    Stream(StreamDescriptor),
}

pub struct TranscriptionOptions {
    pub language: Option<String>,
    pub timestamps: TimestampMode,
    pub punctuation: Option<bool>,
    pub capitalization: Option<bool>,
    pub diarization: DiarizationOptions,
    pub long_form: LongFormOptions,
    pub decoding: DecodingOptions,
}

pub enum TimestampMode {
    None,
    Tokens,
    Words,
    Sentences,
}

pub struct OutputOptions {
    pub formats: Vec<OutputFormat>,
    pub output_directory: Option<PathBuf>,
    pub output_basename: Option<String>,
    pub overwrite: bool,
}
```

The component may normalize `Words` to token timestamps when the backend provides token boundaries and the postprocessor can safely combine them into words.

The API must distinguish backend-provided word timestamps from timestamps derived by postprocessing.

### **6.11 Error mapping**

Backend errors must be translated into component-owned error codes.

Do not expose raw backend errors as public API values.

Catch worker-thread panics where possible and convert them to worker failure events.

## **7. Audio ingestion and preprocessing**

### **7.1 Canonical input**

The inference layer must receive:

```
Sample rate: 16000 Hz
Channels: 1
Sample format: f32
Range: normalized floating-point waveform
```

This matches the documented `parakeet-rs` audio input conventions.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://github.com\&sz=32)

GitHub+1



### **7.2 Supported input formats**

The component should support at least:

- WAV PCM16.
- WAV PCM24.
- WAV PCM32.
- WAV IEEE float32.
- FLAC.
- MP3.
- M4A/AAC.
- OGG Vorbis.
- Opus, where the decoder dependency supports it.

The implementation must use a reliable decoder library.

The worker must not depend on an external `ffmpeg` installation for its core WAV functionality.

If FFmpeg is optionally supported, it must be detected and invoked without shell interpolation.

### **7.3 Resampling**

All input must be resampled to 16 kHz.

The resampler must:

- Preserve duration.
- Avoid aliasing.
- Handle non-integer sample-rate ratios.
- Handle empty and short inputs.
- Avoid introducing large DC offsets.
- Report conversion errors.

Do not merely change the sample-rate metadata.

### **7.4 Channel conversion**

For multi-channel input, the default policy is a documented downmix to mono.

The component must not simply discard all channels except the first.

The downmix must avoid clipping and must preserve intelligible speech.

An optional channel-selection mode may be exposed:

```
mix
left
right
channel:N
```

### **7.5 Normalization**

Normalization must be configurable.

The default must not aggressively normalize every recording, because doing so can amplify background noise.

The audio pipeline should support:

- No normalization.
- Peak normalization.
- RMS normalization.

The selected mode must be visible in request metadata.

### **7.6 Silence handling**

The component may detect leading and trailing silence.

It must not silently remove pauses within the speech.

If silence trimming is enabled, report the original and trimmed time offsets so that returned timestamps can be mapped to the original recording.

### **7.7 Audio validation**

Reject:

- Empty files.
- Corrupt headers.
- Unsupported codecs.
- Invalid sample rates.
- Zero channels.
- NaN or infinite samples.
- Unreasonably large files beyond configured limits.
- Files that cannot be read.

Return a structured `AUDIO_INVALID` error with the relevant details.

### **7.8 In-memory audio**

The 4D API must support transcription from an in-memory audio representation.

The bridge must not assume that a 4D BLOB or Picture value is directly usable by Rust.

The native bridge must either:

1. Copy audio bytes into a managed native buffer and pass them through the binary IPC channel; or
2. Write a temporary audio file and pass its path.

The preferred method for large recordings is streamed binary transport.

## **8. Long-form transcription**

### **8.1 Purpose**

Some offline model paths have practical input-length limits.

The component must provide a long-form mode independent of the model's own inference method.

### **8.2 Windowing**

Long-form transcription must support:

```
window duration
overlap fraction
```

Default initial settings:

```
window: 60 seconds
overlap: 0.25
```

These are component defaults, not model requirements. They must be benchmarked and configurable.

The implementation must allow:

```
--window-sec 30
--overlap 0
```

as a faster, lower-memory alternative.

### **8.3 Window boundaries**

The long-form processor must:

1. Decode the source audio.
2. Convert to canonical audio format.
3. Divide audio into windows.
4. Include configured overlap.
5. Transcribe each window.
6. Convert timestamps to absolute source-file offsets.
7. Identify overlapping transcript regions.
8. Merge duplicate or repeated text.
9. Preserve punctuation.
10. Return a unified transcript.

### **8.4 Timestamp offsets**

Each window has an absolute start offset.

A token timestamp returned by the model must be adjusted:

\\[ t\_{\mathrm{absolute}} = t\_{\mathrm{window}} + t\_{\mathrm{windowStart}} \\]

The component must account for any trimmed silence or other preprocessing offsets.

### **8.5 Overlap reconciliation**

The component must not concatenate overlapping transcripts naively.

It must implement a documented merge algorithm based on:

- Word/token sequence similarity.
- Timestamp proximity.
- Overlap region.
- Confidence information where available.

If reconciliation is uncertain, prefer retaining text over deleting potentially valid speech.

### **8.6 Long-form memory policy**

The worker must not load the entire decoded recording into multiple duplicate buffers.

Use streaming file reads and bounded windows where possible.

The long-form processor must expose its current window index and progress.

### **8.7 Model-specific restrictions**

The component must query the selected model's capabilities.

A model that natively supports long-form processing may use its native path.

A model with a shorter practical context must use component windowing.

The component must not advertise an arbitrary maximum duration without testing it on the selected model and target hardware.

## **9. Streaming transcription**

### **9.1 Streaming modes**

The component must distinguish:

- Streaming audio ingestion.
- Streaming model inference.
- Streaming partial transcript delivery.
- End-of-utterance detection.
- Final transcript assembly.

These are separate capabilities.

### **9.2 Streaming-capable model families**

The initial streaming adapter targets:

- Parakeet EOU.
- Nemotron streaming.
- Parakeet Unified.
- Multitalker, where enabled.

The model registry must expose actual streaming capability rather than inferring it from model naming.

### **9.3 Streaming session**

Each streaming session must have:

```
session_id
model_id
language
sample_rate
channels
state
started_at
last_audio_at
last_event_at
```

Session states:

```
created
ready
receiving
processing
utterance_detected
finalizing
completed
cancelled
failed
```

### **9.4 Audio chunking**

The worker must use the chunk sizes required by the selected model.

Examples documented by the current backend include:

- EOU: 160 ms chunks at 16 kHz.
- Nemotron streaming: 560 ms chunks at 16 kHz.
- Multitalker: approximately 1.12 second chunks.

These are backend examples, not universal chunk-size defaults. The adapter must own the exact model-specific chunking.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://github.com\&sz=32)

GitHub+1



### **9.5 Partial transcript events**

A partial event must identify whether its text is:

- A provisional hypothesis.
- A stable committed segment.
- A final utterance result.

The client must not assume that partial text will never be revised unless the selected model adapter guarantees that property.

### **9.6 End of utterance**

For EOU models, the worker must expose end-of-utterance events.

The worker must not invent end-of-utterance detection for offline models.

### **9.7 Streaming cancellation**

A streaming session must be cancellable independently of other sessions.

If the underlying model instance cannot safely serve concurrent sessions, the worker must serialize session operations or allocate independent model instances.

### **9.8 Stream completion**

A streaming session must finish with exactly one terminal event:

```
session_completed
session_cancelled
session_failed
```

## **10. Timestamps and transcription result model**

### **10.1 Timestamp contract**

All public timestamps must use seconds relative to the original audio input.

Use floating-point seconds internally and serialize as JSON numbers.

Do not expose sample indexes as the primary public timestamp representation.

### **10.2 Timestamp modes**

```
none
tokens
words
sentences
```

`tokens` returns backend token-level boundaries.

`words` returns word-level segments where the backend supports them or where a documented postprocessor can safely derive them.

`sentences` returns sentence-level segments.

The implementation must not label arbitrary token timings as word timings without a valid conversion.

### **10.3 Canonical result schema**

```
{
  "schema_version": 1,
  "request_id": "request-001",
  "model": {
    "id": "parakeet-tdt-0.6b-v3",
    "architecture": "tdt",
    "language": "en"
  },
  "audio": {
    "duration": 12.5,
    "sample_rate": 16000,
    "channels": 1
  },
  "transcription": {
    "text": "Hello. Welcome to the demonstration.",
    "language": "en",
    "language_probability": null
  },
  "segments": [
    {
      "id": 0,
      "start": 0.0,
      "end": 1.2,
      "text": "Hello.",
      "speaker_id": null,
      "tokens": []
    },
    {
      "id": 1,
      "start": 1.3,
      "end": 2.8,
      "text": "Welcome to the demonstration.",
      "speaker_id": null,
      "tokens": []
    }
  ],
  "speakers": [],
  "statistics": {
    "processing_seconds": 0.8,
    "real_time_factor": 0.064,
    "audio_seconds": 12.5
  }
}
```

Optional fields must be omitted or null according to the documented schema. The implementation must use one consistent policy.

### **10.4 Segment schema**

```
{
  "id": 1,
  "start": 1.25,
  "end": 1.82,
  "text": "welcome",
  "speaker_id": null,
  "confidence": null,
  "tokens": []
}
```

The component must not fabricate confidence values.

### **10.5 Token schema**

```
{
  "id": 0,
  "start": 1.25,
  "end": 1.48,
  "text": "wel",
  "confidence": null
}
```

Token text must be preserved as returned by the backend.

### **10.6 Speaker schema**

```
{
  "id": "speaker_0",
  "label": "Speaker 1",
  "first_seen": 0.4,
  "last_seen": 12.2
}
```

Speaker labels are presentation labels. They do not identify real-world people.

### **10.7 Speaker segments**

```
{
  "id": 0,
  "start": 1.2,
  "end": 3.5,
  "speaker_id": "speaker_0",
  "text": "This is the first speaker."
}
```

### **10.8 Text reconstruction**

The component must preserve the backend's transcription text.

Any normalization must be explicit and configurable.

Do not silently:

- Translate.
- Rewrite.
- Summarize.
- Remove disfluencies.
- Change names.
- Change numbers.
- Change punctuation.

The component may offer formatting options, but raw model text must remain retrievable.

### **10.9 Language reporting**

For multilingual models, return the detected language when the backend exposes it.

If the backend does not expose a probability, return null.

Do not invent language confidence.

## **11. Export formats**

The component must support:

| Format     | Extension | Required |
| ---------- | --------- | -------- |
| JSON       | `.json`   | Yes      |
| Plain text | `.txt`    | Yes      |
| SubRip     | `.srt`    | Yes      |
| WebVTT     | `.vtt`    | Yes      |
| TSV        | `.tsv`    | Optional |
| CSV        | `.csv`    | Optional |

### **11.1 JSON**

JSON must preserve the canonical result schema.

### **11.2 TXT**

Plain text must contain the final reconstructed transcript.

Optional settings:

- Include timestamps.
- Include speaker labels.
- Include paragraph breaks.

### **11.3 SRT**

SRT timestamps must use:

```
HH:MM:SS,mmm
```

Segments must be ordered by start time.

### **11.4 VTT**

VTT timestamps must use:

```
HH:MM:SS.mmm
```

The output must begin with:

```
WEBVTT
```

### **11.5 Subtitle segmentation**

Subtitle generation must not arbitrarily split every token into an independent subtitle.

The default subtitle segmentation should use sentence segments where available.

When only token timings are available, the formatter may group tokens into readable caption segments using configurable duration and character limits.

### **11.6 Export destination**

If an output basename is specified, generate the requested formats with that basename.

Example:

```
meeting.json
meeting.txt
meeting.srt
meeting.vtt
```

Do not overwrite existing files unless `--overwrite` is supplied.

## **12. CLI specification**

The executable must be named:

```
parakeet-4d
```

The CLI should follow the simple, explicit argument style of the supplied `Transcribepsy2` design: a model path, an input WAV path, explicit processing controls and concise transcript output.

It must preserve the recognizable conventions:

```
--model
--wav
--threads
--window-sec
--overlap
--verbose
```

The CLI must not copy implementation-specific options from an unrelated engine if they do not make sense for `parakeet-rs`.

### **12.1 Basic syntax**

```
parakeet-4d [GLOBAL OPTIONS] <COMMAND>
```

Commands:

```
version
doctor
models list
models inspect
models download
models remove
transcribe
stream
diarize
serve
status
cancel
```

### **12.2 Global options**

| Argument              | Default          | Description                     |
| --------------------- | ---------------- | ------------------------------- |
| `--config PATH`       | Platform default | Configuration file              |
| `--cache-dir PATH`    | Platform default | Model cache                     |
| `--log-level LEVEL`   | `warn`           | Log level                       |
| `--log-format FORMAT` | `text`           | `text` or `json`                |
| `--no-color`          | false            | Disable terminal color          |
| `--quiet`             | false            | Suppress progress               |
| `--json`              | false            | Machine-readable command output |
| `--version`           | —                | Version information             |
| `--help`              | —                | Help                            |

### **12.3&#x20;**`version`

```
parakeet-4d version
parakeet-4d version --verbose
```

Verbose output includes component version, worker version, backend version, runtime, enabled providers, architecture and build target.

### **12.4&#x20;**`doctor`

```
parakeet-4d doctor
parakeet-4d doctor --model parakeet-tdt-0.6b-v3
parakeet-4d doctor --device cpu
```

Checks:

- Worker installation.
- Model cache.
- Model files.
- Backend runtime.
- Available execution providers.
- Audio decoder.
- Output directory permissions.
- Optional model load.
- Optional short transcription.

Do not download models during `doctor` unless explicitly requested.

### **12.5&#x20;**`models list`

```
parakeet-4d models list
parakeet-4d models list --installed
parakeet-4d models list --available
parakeet-4d models list --all
```

Default: installed models.

### **12.6&#x20;**`models inspect`

```
parakeet-4d models inspect parakeet-tdt-0.6b-v3
parakeet-4d models inspect --path /models/parakeet-tdt
```

Exactly one model ID or path must be provided.

Return architecture, language coverage, capabilities, required files, installation state and compatibility.

### **12.7&#x20;**`models download`

```
parakeet-4d models download parakeet-tdt-0.6b-v3
```

Options:

```
--revision REV
--cache-dir PATH
--force
--resume
--verify
--offline
--token-env NAME
```

Download must use the official repository or a verified mirror.

The model manager must preserve the model's license and repository attribution.

### **12.8&#x20;**`models remove`

```
parakeet-4d models remove parakeet-tdt-0.6b-v3
```

Options:

```
--force
--dry-run
```

Refuse to remove a model currently in use unless it can be safely unloaded.

### **12.9&#x20;**`transcribe`

Basic:

```
parakeet-4d transcribe \
  --model parakeet-tdt-0.6b-v3 \
  --wav recording.wav
```

With timestamps:

```
parakeet-4d transcribe \
  --model parakeet-tdt-0.6b-v3 \
  --wav recording.wav \
  --timestamps words
```

Long recording:

```
parakeet-4d transcribe \
  --model parakeet-tdt-0.6b-v3 \
  --wav meeting.wav \
  --window-sec 60 \
  --overlap 0.25
```

Japanese:

```
parakeet-4d transcribe \
  --model parakeet-tdt-ctc-0.6b-ja \
  --wav japanese.wav \
  --language ja
```

#### **12.9.1 Input options**

| Argument          | Required | Description                      |
| ----------------- | -------- | -------------------------------- |
| `--model ID`      | Yes      | Model ID or installed model path |
| `--wav FILE`      | Yes\*    | Input audio file                 |
| `--input FILE`    | Yes\*    | Alias for input file             |
| `--language CODE` | No       | Language code or `auto`          |
| `--device DEVICE` | No       | Execution provider               |
| `--threads N`     | No       | CPU thread count                 |

\*Exactly one of `--wav` and `--input` must be provided.

`--wav` is retained as the compatibility spelling from the CLI design precedent. `--input` is the more general spelling for future formats.

#### **12.9.2 Transcription options**

| Argument               | Default                 | Description                                |
| ---------------------- | ----------------------- | ------------------------------------------ |
| `--timestamps MODE`    | `none`                  | `none`, `tokens`, `words`, `sentences`     |
| `--punctuation`        | Model default           | Enable punctuation where supported         |
| `--no-punctuation`     | Model default           | Disable punctuation where supported        |
| `--capitalization`     | Model default           | Enable capitalization where supported      |
| `--no-capitalization`  | Model default           | Disable capitalization where supported     |
| `--diarize`            | false                   | Enable speaker diarization where supported |
| `--long-form`          | auto                    | Enable long-form processing                |
| `--window-sec SECONDS` | 60                      | Window duration                            |
| `--overlap FRACTION`   | 0.25                    | Window overlap                             |
| `--language`           | `auto` or model default | Language selection                         |

The punctuation and capitalization flags may be rejected when the selected model does not expose these controls.

#### **12.9.3 Output options**

| Argument               | Default                      | Description                               |
| ---------------------- | ---------------------------- | ----------------------------------------- |
| `--output PATH`        | stdout or generated basename | Output destination                        |
| `--format FORMAT`      | `txt`                        | `txt`, `json`, `srt`, `vtt`, `tsv`, `csv` |
| `--output-dir PATH`    | Current directory            | Output directory                          |
| `--basename NAME`      | Input basename               | Output basename                           |
| `--overwrite`          | false                        | Replace existing files                    |
| `--timestamps-in-text` | false                        | Include timestamps in TXT                 |
| `--speaker-labels`     | true when diarization exists | Include speaker labels                    |

#### **12.9.4 Performance options**

| Argument          | Default         | Description              |
| ----------------- | --------------- | ------------------------ |
| `--threads N`     | Runtime default | CPU threads              |
| `--device DEVICE` | `auto`          | Execution provider       |
| `--batch-size N`  | 1               | Batch size, if supported |
| `--window-sec N`  | 60              | Long-form window         |
| `--overlap F`     | 0.25            | Window overlap           |
| `--verbose`       | false           | Detailed timing output   |
| `--profile`       | false           | Performance diagnostics  |

`--threads` must not be interpreted as a GPU stream count.

The worker must validate that `--batch-size` is supported by the selected backend/model combination.

### **12.10&#x20;**`stream`

```
parakeet-4d stream \
  --model parakeet-eou \
  --input-device default
```

Options:

```
--model ID
--input-device ID
--language CODE
--device DEVICE
--chunk-ms N
--end-silence-ms N
--timestamps MODE
--format FORMAT
--output PATH
--verbose
```

Only streaming-capable models may be used.

If a model has a fixed internal chunk size, the CLI must not override it unless the backend explicitly supports that option.

### **12.11&#x20;**`diarize`

```
parakeet-4d diarize \
  --model nemotron-3-diarization \
  --input recording.wav
```

Options:

```
--model ID
--input FILE
--profile PROFILE
--max-speakers N
--output PATH
--format json
--device DEVICE
```

The command must be able to run diarization separately from transcription where supported.

### **12.12&#x20;**`serve`

```
parakeet-4d serve
parakeet-4d serve --stdio
parakeet-4d serve --socket PATH
```

Options:

```
--stdio
--socket PATH
--device DEVICE
--model ID
--max-queue N
--idle-timeout SECONDS
```

The worker must remain active until shutdown or connection loss.

### **12.13&#x20;**`status`

```
parakeet-4d status
```

Returns worker status, active model, selected runtime, current job, queue length and active streaming sessions.

### **12.14&#x20;**`cancel`

```
parakeet-4d cancel JOB_ID
```

Cancellation is idempotent.

### **12.15 CLI output conventions**

Human-readable transcription:

```
Hello, welcome to the demonstration.
```

Verbose diagnostic output must go to stderr.

JSON output must go to stdout.

Audio data must never be mixed with transcript output.

### **12.16 Exit codes**

| Code | Meaning                        |
| ---- | ------------------------------ |
| 0    | Success                        |
| 1    | General failure                |
| 2    | Invalid arguments              |
| 3    | Configuration error            |
| 4    | Model not installed            |
| 5    | Model invalid                  |
| 6    | Backend initialization failure |
| 7    | Transcription failure          |
| 8    | Audio input failure            |
| 9    | Output failure                 |
| 10   | Cancelled                      |
| 11   | Download failure               |
| 12   | Runtime/provider unavailable   |
| 13   | Unsupported operation          |
| 14   | Protocol/worker failure        |
| 15   | Timeout                        |

### **12.17 CLI compatibility rules**

- Preserve `--model`.
- Preserve `--wav`.
- Preserve `--threads`.
- Preserve `--window-sec`.
- Preserve `--overlap`.
- Preserve `--verbose`.
- Use explicit values rather than ambiguous positional arguments.
- Keep transcript output clean on stdout.
- Keep diagnostic output on stderr.
- Do not introduce flags that imply unsupported model functionality.

## **13. Configuration**

### **13.1 Configuration file**

Default locations:

macOS:

```
~/Library/Application Support/Parakeet4D/config.toml
```

Windows:

```
%APPDATA%\Parakeet4D\config.toml
```

### **13.2 Example**

```
[general]
log_level = "warn"
log_format = "text"

[models]
cache_dir = ""
default_model = "parakeet-tdt-0.6b-v3"

[inference]
device = "auto"
threads = 0
max_queue = 8

[audio]
sample_rate = 16000
channels = 1
normalize = "none"
decoder = "auto"

[transcription]
timestamps = "words"
language = "auto"
long_form = "auto"
window_sec = 60
overlap = 0.25

[diarization]
enabled = false
model = "nemotron-3-diarization"
max_speakers = 8
```

### **13.3 Precedence**

Highest priority first:

1. Explicit CLI argument.
2. Per-request JSONL value.
3. Instance-specific 4D setting.
4. Configuration file.
5. Component default.

### **13.4 Environment variables**

Support:

```
PARAKEET4D_HOME
PARAKEET4D_CACHE
PARAKEET4D_CONFIG
PARAKEET4D_DEVICE
PARAKEET4D_LOG_LEVEL
HF_HOME
HF_TOKEN
```

Credentials must never be written to logs or manifests.

## **14. Model management and cache**

### **14.1 Model sources**

The model registry must distinguish:

- Official NVIDIA model repositories.
- Third-party fine-tunes.
- Exported ONNX model bundles.
- Quantized variants.
- Auxiliary diarization models.

The registry must not assume every repository has the same directory layout.

### **14.2 Download sources**

Use Hugging Face-compatible downloads.

Examples of repositories that may be used, subject to model compatibility verification:

- `nvidia/parakeet-tdt-0.6b-v3`
- `nvidia/parakeet-tdt-0.6b-v2`
- `nvidia/parakeet-ctc-0.6b`
- `altunenes/parakeet-rs`

The backend repository documents the required ONNX files for different model types.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://github.com\&sz=32)

GitHub+1



### **14.3 Model directory**

Logical cache:

```
Parakeet4D/
├── config.toml
├── models/
│   ├── parakeet-ctc-0.6b/
│   │   ├── model.onnx
│   │   ├── model.onnx_data
│   │   ├── tokenizer.json
│   │   └── manifest.json
│   ├── parakeet-tdt-0.6b-v3/
│   │   ├── encoder-model.onnx
│   │   ├── encoder-model.onnx.data
│   │   ├── decoder_joint-model.onnx
│   │   ├── vocab.txt
│   │   └── manifest.json
│   └── nemotron-3-diarization/
│       ├── model.onnx
│       └── manifest.json
├── temporary/
└── logs/
```

This layout is illustrative. The registry must define exact file manifests per model.

### **14.4 Manifest**

```
{
  "schema_version": 1,
  "model_id": "parakeet-tdt-0.6b-v3",
  "repository": "nvidia/parakeet-tdt-0.6b-v3",
  "revision": "resolved-revision",
  "architecture": "tdt",
  "backend_version": "pinned-version",
  "installed_at": "2026-12-19T00:00:00Z",
  "files": [
    {
      "path": "encoder-model.onnx",
      "size": 123456,
      "sha256": "..."
    }
  ],
  "verified": true
}
```

### **14.5 Integrity**

The model manager must:

- Verify downloaded files.
- Verify required files exist.
- Detect partial downloads.
- Support resumption where possible.
- Write manifests only after validation.
- Use atomic installation.
- Prevent path traversal.
- Avoid deleting shared files.
- Preserve license and attribution files.

### **14.6 Offline mode**

After installation, transcription must work without network access.

The worker must never silently download model files during transcription.

## **15. JSONL control protocol**

### **15.1 Overview**

The 4D component communicates with the Rust worker through a versioned JSONL protocol.

One JSON object per line.

UTF-8 encoding.

LF line termination.

No binary audio inside JSON.

### **15.2 Common envelope**

```
{
  "protocol": "parakeet-4d",
  "protocol_version": 1,
  "type": "request",
  "id": "message-001",
  "timestamp": "2026-12-19T00:00:00Z",
  "payload": {}
}
```

Fields:

| Field              | Type            | Required |
| ------------------ | --------------- | -------- |
| `protocol`         | string          | Yes      |
| `protocol_version` | integer         | Yes      |
| `type`             | string          | Yes      |
| `id`               | string          | Yes      |
| `timestamp`        | RFC 3339 string | Yes      |
| `payload`          | object          | Yes      |

### **15.3 Message types**

Client to worker:

```
hello
ping
transcribe
start_stream
push_audio
end_stream
cancel
status
load_model
unload_model
list_models
inspect_model
download_model
list_devices
diarize
shutdown
```

Worker to client:

```
hello
pong
accepted
queued
model_loading
model_loaded
transcription_started
progress
partial_transcript
segment
transcription_completed
stream_started
utterance_detected
stream_completed
diarization_completed
cancelled
failed
status
model_list
model_info
device_list
download_progress
download_completed
shutdown_complete
protocol_error
```

### **15.4 Handshake request**

```
{
  "protocol": "parakeet-4d",
  "protocol_version": 1,
  "type": "hello",
  "id": "hello-001",
  "timestamp": "2026-12-19T00:00:00Z",
  "payload": {
    "client_name": "Parakeet 4D Component",
    "client_version": "1.0.0",
    "supported_protocol_versions": [1],
    "requested_features": [
      "offline_transcription",
      "timestamps",
      "streaming",
      "diarization"
    ]
  }
}
```

### **15.5 Handshake response**

```
{
  "protocol": "parakeet-4d",
  "protocol_version": 1,
  "type": "hello",
  "id": "worker-hello-001",
  "reply_to": "hello-001",
  "timestamp": "2026-12-19T00:00:00Z",
  "payload": {
    "worker_version": "1.0.0",
    "backend": "parakeet-rs",
    "backend_version": "0.4.4",
    "runtime": "burn",
    "supported_protocol_versions": [1],
    "selected_protocol_version": 1,
    "features": [
      "offline_transcription",
      "timestamps",
      "streaming",
      "diarization"
    ]
  }
}
```

The values in the response must reflect the actual executable build.

### **15.6 Transcription request**

```
{
  "protocol": "parakeet-4d",
  "protocol_version": 1,
  "type": "transcribe",
  "id": "request-001",
  "timestamp": "2026-12-19T00:00:00Z",
  "payload": {
    "model": "parakeet-tdt-0.6b-v3",
    "input": {
      "type": "file",
      "path": "/audio/recording.wav"
    },
    "options": {
      "language": "auto",
      "timestamps": "words",
      "long_form": {
        "enabled": true,
        "window_sec": 60,
        "overlap": 0.25
      },
      "diarization": {
        "enabled": false,
        "model": null
      }
    },
    "output": {
      "formats": ["json", "txt", "srt"],
      "directory": "/output",
      "basename": "recording",
      "overwrite": false
    }
  }
}
```

### **15.7 Accepted response**

```
{
  "protocol": "parakeet-4d",
  "protocol_version": 1,
  "type": "accepted",
  "id": "event-001",
  "reply_to": "request-001",
  "timestamp": "2026-12-19T00:00:00Z",
  "payload": {
    "job_id": "job-001",
    "state": "accepted"
  }
}
```

### **15.8 Queued response**

```
{
  "protocol": "parakeet-4d",
  "protocol_version": 1,
  "type": "queued",
  "id": "event-002",
  "reply_to": "request-001",
  "timestamp": "2026-12-19T00:00:00Z",
  "payload": {
    "job_id": "job-001",
    "queue_position": 1
  }
}
```

### **15.9 Progress event**

```
{
  "protocol": "parakeet-4d",
  "protocol_version": 1,
  "type": "progress",
  "id": "event-003",
  "timestamp": "2026-12-19T00:00:00Z",
  "payload": {
    "job_id": "job-001",
    "stage": "transcribing",
    "fraction": 0.45,
    "window_index": 2,
    "window_count": 5
  }
}
```

If the backend cannot provide a meaningful percentage, omit `fraction`.

### **15.10 Partial transcript event**

```
{
  "protocol": "parakeet-4d",
  "protocol_version": 1,
  "type": "partial_transcript",
  "id": "event-004",
  "timestamp": "2026-12-19T00:00:00Z",
  "payload": {
    "session_id": "session-001",
    "text": "Hello and welcome",
    "stability": "provisional",
    "start": 0.0,
    "end": 1.2
  }
}
```

`stability` values:

```
provisional
committed
final
```

Only emit stability levels supported by the model adapter.

### **15.11 Segment event**

```
{
  "protocol": "parakeet-4d",
  "protocol_version": 1,
  "type": "segment",
  "id": "event-005",
  "timestamp": "2026-12-19T00:00:00Z",
  "payload": {
    "job_id": "job-001",
    "segment": {
      "id": 0,
      "start": 0.0,
      "end": 1.2,
      "text": "Hello.",
      "speaker_id": null
    }
  }
}
```

### **15.12 Completion event**

```
{
  "protocol": "parakeet-4d",
  "protocol_version": 1,
  "type": "transcription_completed",
  "id": "event-006",
  "reply_to": "request-001",
  "timestamp": "2026-12-19T00:00:00Z",
  "payload": {
    "job_id": "job-001",
    "result": {
      "schema_version": 1,
      "text": "Hello. Welcome to the demonstration.",
      "language": "en",
      "duration": 12.5,
      "segments": [],
      "speakers": []
    },
    "files": {
      "json": "/output/recording.json",
      "txt": "/output/recording.txt",
      "srt": "/output/recording.srt"
    }
  }
}
```

### **15.13 Cancellation request**

```
{
  "protocol": "parakeet-4d",
  "protocol_version": 1,
  "type": "cancel",
  "id": "cancel-001",
  "timestamp": "2026-12-19T00:00:00Z",
  "payload": {
    "job_id": "job-001"
  }
}
```

Cancellation must be idempotent.

### **15.14 Error response**

```
{
  "protocol": "parakeet-4d",
  "protocol_version": 1,
  "type": "failed",
  "id": "event-007",
  "reply_to": "request-001",
  "timestamp": "2026-12-19T00:00:00Z",
  "payload": {
    "job_id": "job-001",
    "error": {
      "code": "MODEL_NOT_INSTALLED",
      "message": "The requested model is not installed.",
      "details": {
        "model": "parakeet-tdt-0.6b-v3"
      },
      "recoverable": true
    }
  }
}
```

### **15.15 Protocol requirements**

- Maximum JSON message size: 1 MiB.
- Every request must have a unique ID.
- Every correlated response must include `reply_to`.
- Events may arrive asynchronously.
- Events for one job must preserve logical ordering.
- Unknown optional fields must be ignored.
- Unknown message types must return a protocol error.
- Unsupported protocol versions must be rejected.
- Worker logs must never be written to stdout.

## **16. Binary audio IPC**

### **16.1 Purpose**

The binary channel is used for in-memory audio supplied by 4D and streaming audio supplied incrementally.

The component must not encode PCM samples as JSON arrays or base64 for ordinary audio transport.

### **16.2 Frame header**

Version 1:

| Field            | Size    | Description             |
| ---------------- | ------- | ----------------------- |
| Magic            | 4 bytes | `PKAS`                  |
| Version          | 1 byte  | Protocol version        |
| Frame type       | 1 byte  | Audio frame type        |
| Flags            | 2 bytes | Frame flags             |
| Stream ID length | 2 bytes | UTF-8 identifier length |
| Sequence         | 4 bytes | Sequence number         |
| Sample rate      | 4 bytes | Samples per second      |
| Channels         | 2 bytes | Channel count           |
| Sample format    | 1 byte  | PCM format              |
| Reserved         | 1 byte  | Zero                    |
| Payload length   | 4 bytes | Audio byte count        |

All multi-byte integers use little-endian byte order.

### **16.3 Frame types**

| Value | Name          |
| ----- | ------------- |
| 1     | `AUDIO_DATA`  |
| 2     | `AUDIO_END`   |
| 3     | `AUDIO_ABORT` |
| 4     | `AUDIO_ERROR` |

### **16.4 Sample formats**

Initial supported formats:

```
1 = signed 16-bit PCM little-endian
2 = float32 little-endian
```

The worker must normalize received data to internal `f32`.

### **16.5 Audio stream rules**

- Stream IDs must be unique within the worker session.
- Sequence numbers begin at zero.
- Sequence numbers increase monotonically.
- The receiver must detect missing or duplicate frames.
- A stream must end with exactly one terminal frame.
- Payload length must be validated.
- Maximum audio payload per frame: 1 MiB.

### **16.6 Backpressure**

Use bounded audio queues.

The worker must never allow unlimited buffering.

When the consumer cannot keep up, the worker must apply a defined backpressure policy.

For streaming models, the worker must pause or throttle ingestion where possible.

It must never silently drop audio frames.

## **17. Job lifecycle and scheduling**

### **17.1 Job states**

```
created
accepted
queued
loading_model
preparing_audio
transcribing
merging
diarizing
exporting
completed
cancelling
cancelled
failed
```

Terminal states:

```
completed
cancelled
failed
```

### **17.2 Scheduling**

Version 1:

- One active inference job per model instance.
- Bounded FIFO queue.
- Default queue capacity: 8.
- Explicit queue-full error.
- Multiple models may be loaded only if memory permits and backend concurrency is verified.

### **17.3 Model reuse**

The worker should reuse loaded model instances.

It must not reload the model for every transcription.

### **17.4 Model switching**

Model switching must:

1. Wait for or cancel active jobs according to policy.
2. Release the current model.
3. Load the new model.
4. Validate capabilities.
5. Report the new model state.

### **17.5 Cancellation**

Cancellation must:

- Mark the job as cancelling.
- Signal the backend where supported.
- Stop long-form window processing.
- Stop reading additional audio.
- Stop producing new events for the job.
- Release temporary resources.
- Mark the job cancelled.

If the backend cannot interrupt an active inference call, cancellation must be acknowledged as pending until the current safe interruption point.

### **17.6 Worker crash**

On worker crash:

- Active jobs fail with `WORKER_CRASHED`.
- Incomplete results are discarded.
- Partial output files must not be marked complete.
- The 4D component must detect disconnection.
- Restart must be possible.
- Jobs must not automatically replay.

## **18. Error model**

Stable error codes:

```
INVALID_ARGUMENT
UNSUPPORTED_MODEL
UNSUPPORTED_LANGUAGE
UNSUPPORTED_OPERATION
MODEL_NOT_FOUND
MODEL_NOT_INSTALLED
MODEL_INCOMPLETE
MODEL_CORRUPT
MODEL_INCOMPATIBLE
MODEL_LOAD_FAILED
BACKEND_INIT_FAILED
BACKEND_ERROR
RUNTIME_UNAVAILABLE
DEVICE_UNAVAILABLE
AUDIO_INVALID
AUDIO_DECODE_FAILED
AUDIO_RESAMPLE_FAILED
AUDIO_TOO_SHORT
AUDIO_TOO_LONG
TRANSCRIPTION_FAILED
TIMESTAMP_UNAVAILABLE
DIARIZATION_UNAVAILABLE
DIARIZATION_FAILED
STREAMING_UNAVAILABLE
QUEUE_FULL
CANCELLED
TIMEOUT
FILE_NOT_FOUND
FILE_ACCESS_DENIED
FILE_WRITE_FAILED
DOWNLOAD_FAILED
CHECKSUM_MISMATCH
PROTOCOL_ERROR
PROTOCOL_VERSION_UNSUPPORTED
WORKER_NOT_RUNNING
WORKER_CRASHED
CONFIGURATION_ERROR
INTERNAL_ERROR
```

Every error must include:

```
{
  "code": "AUDIO_INVALID",
  "message": "The supplied audio file could not be decoded.",
  "details": {},
  "recoverable": false
}
```

Do not expose Rust stack traces in ordinary API responses.

Logs must not contain full audio samples or unnecessary transcript text.

## **19. 4D integration**

### **19.1 Public class**

The public class is:

```
cs.Parakeet
```

It must provide a native 4D experience.

The user must not need to:

- Launch a shell.
- Manage worker processes.
- Parse JSONL.
- Handle native file descriptors.
- Decode binary IPC.
- Know which Rust model type is in use.

### **19.2 Native plug-in boundary**

The native plug-in is responsible for:

- Worker process launch.
- Process supervision.
- IPC setup.
- Event polling.
- Native audio buffer ownership.
- Thread-safe communication.
- 4D value conversion.
- Error translation.
- Plug-in cleanup.

The public 4D class may be implemented as a project class backed by native plug-in commands.

The 4D SDK's native API must be checked against the actual supported 4D version. The developer must not assume that an older plug-in threading example is safe in a modern 4D environment.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://developer.4d.com\&sz=32)

developer.4d.com+1



### **19.3 Threading requirements**

- The inference worker must never call 4D APIs.
- The IPC reader must not manipulate 4D objects.
- Native event records must be queued safely.
- 4D callbacks must be dispatched in a valid 4D execution context.
- No long-running inference call may block the 4D UI thread.
- All native buffers must have explicit ownership and release rules.

### **19.4 Process ownership**

The component owns the worker process.

The worker must be started lazily or when `start()` is called.

Multiple 4D instances may share a worker when configuration is compatible.

A component instance must not terminate a worker still used by another instance.

### **19.5 Client-server behaviour**

The component must define where the worker runs.

Initial rule:

- Worker runs on the machine hosting the component instance.
- Server-side execution uses server-side models and paths.
- Client-side execution uses client-side models and paths.

The component must not silently assume that a client file path exists on the server.

If the initial release does not support a given 4D deployment mode, it must detect that environment and return an explicit error.

## **20. Public 4D API**

The following is the normative public API. Exact syntax must be implemented according to the target 4D version.

### **20.1 Constructor**

```
Class constructor($options : Object)
```

Options:

| Property        | Type    | Default                |
| --------------- | ------- | ---------------------- |
| `model`         | Text    | `parakeet-tdt-0.6b-v3` |
| `device`        | Text    | `auto`                 |
| `threads`       | Integer | 0                      |
| `cacheFolder`   | Text    | Platform default       |
| `timestamps`    | Text    | `words`                |
| `language`      | Text    | `auto`                 |
| `longForm`      | Boolean | True                   |
| `windowSeconds` | Real    | 60                     |
| `overlap`       | Real    | 0.25                   |
| `autoStart`     | Boolean | True                   |
| `logLevel`      | Text    | `warn`                 |
| `maxQueue`      | Integer | 8                      |
| `timeout`       | Real    | 0                      |

Constructor behaviour:

- Validate settings.
- Create instance state.
- Initialize the native bridge.
- Start the worker if `autoStart` is true.
- Complete protocol handshake.
- Do not automatically download models.

### **20.2 Public properties**

| Property          | Type           | Description              |
| ----------------- | -------------- | ------------------------ |
| `version`         | Text           | Component version        |
| `workerVersion`   | Text           | Worker version           |
| `backendVersion`  | Text           | `parakeet-rs` version    |
| `protocolVersion` | Integer        | Negotiated protocol      |
| `state`           | Text           | Worker state             |
| `model`           | Text           | Default model            |
| `device`          | Text           | Actual selected provider |
| `isReady`         | Boolean        | Worker ready             |
| `isBusy`          | Boolean        | Inference active         |
| `activeJob`       | Object or Null | Active job               |
| `queueLength`     | Integer        | Pending jobs             |

### **20.3 Configuration methods**

```
setModel($model : Text)
setDevice($device : Text)
setThreads($threads : Integer)
setLanguage($language : Text)
setTimestampMode($mode : Text)
setLongForm($enabled : Boolean)
setLongFormOptions($options : Object)
setDiarization($options : Object)
setOutputOptions($options : Object)
setTimeout($seconds : Real)
```

These methods update instance defaults.

They must not modify a job already accepted by the worker.

### **20.4 Lifecycle methods**

```
start() : Object
stop() : Object
restart() : Object
dispose()
```

`start()` launches the worker and performs the handshake.

`stop()` rejects new jobs, requests graceful shutdown and releases resources.

`restart()` stops and starts the worker without replaying jobs.

`dispose()` releases instance resources and is idempotent.

### **20.5 Model methods**

```
listModels($options : Object) : Collection
inspectModel($model : Text) : Object
downloadModel($model : Text; $options : Object) : Object
removeModel($model : Text; $options : Object) : Object
```

### **20.6 Device methods**

```
listDevices($options : Object) : Collection
```

Return actual available execution providers and device information.

### **20.7 Transcription methods**

```
transcribe($audio : Text; $options : Object) : Object
transcribeAsync($audio : Text; $options : Object) : cs.ParakeetJob
transcribeBuffer($audio : Blob; $options : Object) : Object
transcribeBufferAsync($audio : Blob; $options : Object) : cs.ParakeetJob
```

`$audio` is a file path.

The buffer methods accept audio bytes and must use the native bridge to transport them to the worker.

The component must document which encoded audio formats are supported for BLOB input.

### **20.8 Streaming methods**

```
startStream($options : Object) : cs.ParakeetStream
```

Streaming is only valid for streaming-capable models.

### **20.9 Diarization methods**

```
diarize($audio : Text; $options : Object) : Object
diarizeAsync($audio : Text; $options : Object) : cs.ParakeetJob
```

Diarization may be performed separately from transcription if supported by the selected model.

### **20.10 Export methods**

```
exportJSON($result : Object; $path : Text)
exportText($result : Object; $path : Text; $options : Object)
exportSRT($result : Object; $path : Text; $options : Object)
exportVTT($result : Object; $path : Text; $options : Object)
```

Export functions must use the same result representation as the CLI.

### **20.11 Diagnostics**

```
status() : Object
doctor($options : Object) : Object
cancel($jobID : Text) : Object
```

## **21. Job class**

### **21.1 Class name**

```
cs.ParakeetJob
```

### **21.2 Properties**

| Property      | Type           | Description         |
| ------------- | -------------- | ------------------- |
| `id`          | Text           | Job ID              |
| `state`       | Text           | Current state       |
| `progress`    | Real or Null   | Progress fraction   |
| `stage`       | Text           | Processing stage    |
| `input`       | Text           | Original input path |
| `model`       | Text           | Selected model      |
| `createdAt`   | Date/DateTime  | Creation time       |
| `startedAt`   | Date/DateTime  | Start time          |
| `completedAt` | Date/DateTime  | Completion time     |
| `result`      | Object or Null | Final result        |
| `error`       | Object or Null | Final error         |

### **21.3 Methods**

```
cancel() : Object
wait($timeout : Real) : Object
isDone() : Boolean
isCancelled() : Boolean
isFailed() : Boolean
getResult() : Object
getError() : Object
```

`wait()` must return a timeout status without falsely marking the job as failed.

### **21.4 Events**

Logical events:

```
onAccepted
onQueued
onStarted
onProgress
onSegment
onPartialTranscript
onCompleted
onCancelled
onError
```

Callbacks must be dispatched in a valid 4D execution context.

### **21.5 Result object**

```
{
  "success": true,
  "jobID": "job-001",
  "model": "parakeet-tdt-0.6b-v3",
  "text": "Hello. Welcome to the demonstration.",
  "language": "en",
  "duration": 12.5,
  "segments": [],
  "speakers": [],
  "files": {
    "json": "/output/recording.json",
    "txt": "/output/recording.txt",
    "srt": "/output/recording.srt"
  },
  "statistics": {
    "processingSeconds": 0.8,
    "realTimeFactor": 0.064
  }
}
```

### **21.6 Lifetime**

A completed job object must retain its result even after the worker discards internal job state.

Disposing the parent component must not invalidate completed job results.

## **22. Streaming class**

### **22.1 Class name**

```
cs.ParakeetStream
```

### **22.2 Methods**

```
push($audio : Blob) : Object
finish() : Object
cancel() : Object
status() : Object
```

### **22.3 Properties**

```
id
state
model
language
startedAt
lastAudioAt
lastEventAt
```

### **22.4 Events**

```
onPartial
onCommitted
onUtterance
onCompleted
onError
```

### **22.5 Streaming guarantees**

The API must explicitly document whether:

- Partial text may be revised.
- The backend provides end-of-utterance detection.
- Timestamps are available.
- Speaker attribution is available.
- A session can be paused.
- Multiple sessions can share a model instance.

The API must not imply that all streaming models behave identically.

## **23. Native plug-in boundary**

The native bridge must expose a minimal set of internal commands:

```
PK_Initialize
PK_StartWorker
PK_StopWorker
PK_SendRequest
PK_PollEvents
PK_SendAudio
PK_ReadAudio
PK_GetStatus
PK_Dispose
```

These are internal bridge commands, not the public 4D API.

### **23.1 Memory ownership**

Every native buffer must have a documented owner.

The plug-in must not expose:

- Rust pointers.
- Native thread handles.
- File descriptors.
- Internal ONNX session pointers.
- Burn tensor handles.

### **23.2 Event polling**

Support:

- Non-blocking polling.
- Bounded event batches.
- Ordered events.
- Worker disconnection.
- Queue overflow detection.

### **23.3 Multiple instances**

Multiple `cs.Parakeet` objects must work.

Compatible instances should share a worker.

Instances must retain independent settings and job registries.

A reference-counted worker registry must prevent premature shutdown.

### **23.4 4D runtime constraints**

The developer must verify the current SDK's rules for:

- Plug-in command execution.
- External processes.
- Thread management.
- Memory ownership.
- Callback invocation.
- Client/server execution.
- Plug-in shutdown.

No 4D runtime API may be called from an arbitrary Rust or native worker thread unless the SDK explicitly permits it.

## **24. Security and privacy**

### **24.1 Local processing**

Audio must remain local.

The component must not upload recordings or transcripts to an external service during normal inference.

### **24.2 File handling**

Validate all input and output paths.

Prevent:

- Path traversal.
- Unsafe archive extraction.
- Unintended overwrites.
- Symlink-based escape from managed directories.
- Accidental deletion of shared model files.

### **24.3 Logs**

Do not log audio data.

Do not log full transcript text by default.

Verbose transcript logging must be explicit.

### **24.4 Model licensing**

Each installed model must retain its model card and license information.

The component must distinguish the license of:

- Rust source code.
- ONNX model weights.
- Third-party fine-tunes.
- Auxiliary diarization models.

Do not assume that all models in the registry share one license.

## **25. Platform and build requirements**

### **25.1 Initial target matrix**

| Platform | Architecture           | Required execution            |
| -------- | ---------------------- | ----------------------------- |
| macOS    | Apple Silicon          | CPU and validated GPU backend |
| macOS    | Intel                  | CPU                           |
| Windows  | x64                    | CPU                           |
| Windows  | x64 with supported GPU | Validated GPU backend         |

### **25.2 macOS**

The developer must validate:

- Apple Silicon builds.
- Intel builds if required by the target 4D version.
- Runtime dependencies.
- Execution provider availability.
- Plug-in architecture.
- Worker architecture.
- Signing and notarization.

The current `parakeet-rs` documentation warns that Core ML is unstable for this model family and recommends WebGPU or CPU on Apple platforms. The component must not promise Core ML acceleration without independent validation.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://github.com\&sz=32)

GitHub+1



### **25.3 Windows**

Validate:

- x64 release build.
- CPU fallback.
- ONNX Runtime dependencies, if used.
- CUDA dependencies, if enabled.
- DLL discovery.
- Plug-in and worker architecture compatibility.

### **25.4 Build profiles**

Build separate profiles for:

```
cpu
onnx-cpu
onnx-cuda
burn-cpu
burn-gpu
```

Only profiles actually supported by the pinned dependency version may be released.

### **25.5 Packaging**

The package must include:

- Native 4D plug-in.
- `parakeet-4d` executable.
- Required runtime libraries.
- Configuration template.
- Model registry metadata.
- License notices.
- Version manifest.

Model weights must be downloaded separately.

The worker must be located relative to the plug-in installation, not the current working directory or PATH.

## **26. Project structure**

```
parakeet-4d/
│
├── Cargo.toml
├── Cargo.lock
├── rust-toolchain.toml
├── README.md
├── LICENSE
│
├── docs/
│   ├── SPECIFICATION.md
│   ├── CLI.md
│   ├── MODELS.md
│   ├── PROTOCOL.md
│   ├── AUDIO_IPC.md
│   ├── FOUR_D_API.md
│   ├── STREAMING.md
│   ├── TESTING.md
│   ├── BUILD.md
│   └── SECURITY.md
│
├── src/
│   ├── main.rs
│   ├── lib.rs
│   │
│   ├── cli/
│   │   ├── mod.rs
│   │   ├── args.rs
│   │   ├── commands.rs
│   │   ├── transcribe.rs
│   │   ├── stream.rs
│   │   ├── diarize.rs
│   │   └── models.rs
│   │
│   ├── server/
│   │   ├── mod.rs
│   │   ├── lifecycle.rs
│   │   ├── scheduler.rs
│   │   ├── jobs.rs
│   │   ├── sessions.rs
│   │   └── events.rs
│   │
│   ├── protocol/
│   │   ├── mod.rs
│   │   ├── envelope.rs
│   │   ├── messages.rs
│   │   ├── validation.rs
│   │   └── jsonl.rs
│   │
│   ├── audio_ipc/
│   │   ├── mod.rs
│   │   ├── frame.rs
│   │   ├── reader.rs
│   │   └── writer.rs
│   │
│   ├── audio/
│   │   ├── mod.rs
│   │   ├── decode.rs
│   │   ├── resample.rs
│   │   ├── channels.rs
│   │   ├── normalize.rs
│   │   └── buffer.rs
│   │
│   ├── backend/
│   │   ├── mod.rs
│   │   ├── adapter.rs
│   │   ├── ctc.rs
│   │   ├── tdt.rs
│   │   ├── eou.rs
│   │   ├── nemotron.rs
│   │   ├── unified.rs
│   │   ├── multitalker.rs
│   │   ├── cohere.rs
│   │   └── sortformer.rs
│   │
│   ├── models/
│   │   ├── mod.rs
│   │   ├── registry.rs
│   │   ├── metadata.rs
│   │   ├── download.rs
│   │   ├── manifest.rs
│   │   ├── cache.rs
│   │   └── verification.rs
│   │
│   ├── transcription/
│   │   ├── mod.rs
│   │   ├── result.rs
│   │   ├── timestamps.rs
│   │   ├── long_form.rs
│   │   ├── merge.rs
│   │   ├── language.rs
│   │   └── diarization.rs
│   │
│   ├── export/
│   │   ├── mod.rs
│   │   ├── json.rs
│   │   ├── text.rs
│   │   ├── srt.rs
│   │   ├── vtt.rs
│   │   └── csv.rs
│   │
│   ├── config/
│   ├── errors/
│   └── util/
│
├── fourd/
│   ├── plugin/
│   ├── Classes/
│   │   ├── Parakeet.4dm
│   │   ├── ParakeetJob.4dm
│   │   └── ParakeetStream.4dm
│   └── Methods/
│
├── tests/
│   ├── cli/
│   ├── protocol/
│   ├── audio/
│   ├── backend/
│   ├── models/
│   ├── transcription/
│   ├── integration/
│   └── fixtures/
│
├── scripts/
│   ├── build-macos.sh
│   ├── build-windows.ps1
│   ├── package.sh
│   └── verify-release.sh
│
└── .github/
    └── workflows/
```

## **27. Testing strategy**

### **27.1 Unit tests**

Required tests:

- Model ID parsing.
- Model registry.
- Model capability validation.
- Language validation.
- Timestamp mode validation.
- Audio decoding.
- Audio resampling.
- Channel conversion.
- Normalization.
- Long-form window generation.
- Overlap reconciliation.
- Absolute timestamp conversion.
- Subtitle formatting.
- JSON serialization.
- Job state transitions.
- Cancellation.
- Protocol framing.
- Binary audio framing.
- Error mapping.

### **27.2 Backend tests**

For every released model:

1. Verify model discovery.
2. Verify required files.
3. Load the model.
4. Transcribe a known test file.
5. Verify output is nonempty.
6. Verify language behaviour.
7. Verify punctuation where applicable.
8. Verify timestamps where supported.
9. Verify long-form handling.
10. Verify execution provider.
11. Verify output parity across runtime backends where applicable.

### **27.3 Language tests**

Test representative recordings for every language the release claims to support.

Use correctly licensed datasets.

Do not use an English-only test set to claim multilingual support.

### **27.4 Long-form tests**

Test:

- Short audio.
- Audio just below one window.
- Audio just above one window.
- Audio spanning multiple windows.
- Audio with silence at boundaries.
- Audio with speech crossing boundaries.
- Audio with overlapping speech.
- Very long audio.
- Cancellation during a later window.

Verify timestamps against the original source timeline.

### **27.5 Streaming tests**

Test:

- Normal audio chunks.
- Small chunks.
- Large chunks.
- End-of-stream.
- End-of-utterance.
- Silence.
- Session cancellation.
- Session timeout.
- Partial transcript revision.
- Multiple sequential sessions.
- Model state reset.

### **27.6 Diarization tests**

Test:

- One speaker.
- Two speakers.
- Multiple speakers.
- Speaker change near chunk boundary.
- Overlapping speech.
- Long recordings.
- Missing diarization model.
- Maximum supported speaker count.

### **27.7 Protocol tests**

A standalone protocol test client must test:

- Handshake.
- Version negotiation.
- Ping/pong.
- Model listing.
- Transcription request.
- Progress events.
- Completion.
- Cancellation.
- Streaming session.
- Audio frame transport.
- Malformed JSON.
- Oversized message.
- Worker shutdown.
- Worker crash.

### **27.8 4D tests**

Test:

- Initialization.
- Worker launch.
- Model listing.
- File transcription.
- BLOB transcription.
- Asynchronous jobs.
- Job cancellation.
- Streaming.
- Event callbacks.
- Callback thread safety.
- Multiple instances.
- Shared worker lifetime.
- Worker crash recovery.
- 4D shutdown.
- Client/server deployment.
- Export functions.

## **28. Acceptance criteria**

### **Backend**

- Pinned `parakeet-rs` version builds.
- All selected model families load.
- Model compatibility is validated.
- Actual capabilities are reported.
- CPU inference works.
- Every advertised accelerator is tested.
- Backend errors map to component errors.

### **Audio**

- WAV input works.
- Other advertised formats decode correctly.
- Resampling to 16 kHz is correct.
- Multi-channel input is handled correctly.
- Invalid audio is rejected.
- BLOB input works.
- Long-form timestamps map to original audio offsets.

### **Transcription**

- Text output works.
- JSON output works.
- Word timestamps work for supported models.
- Sentence timestamps work where supported.
- Unsupported timestamp requests are rejected.
- Language detection is correctly reported.
- Long-form merge is tested.
- Streaming works for supported models.
- Partial and final results are distinguished.
- Speaker attribution works where supported.

### **CLI**

- All commands work.
- `--model` works.
- `--wav` works.
- `--threads` works.
- `--window-sec` works.
- `--overlap` works.
- `--verbose` writes diagnostics to stderr.
- JSON output is valid.
- Exit codes are stable.
- CLI output is deterministic in structure.

### **IPC**

- Handshake works.
- Protocol version is negotiated.
- JSONL framing is correct.
- Binary audio framing is correct.
- Backpressure is bounded.
- Cancellation works.
- Worker crashes are detected.
- Shutdown is graceful.

### **4D API**

- `cs.Parakeet` is available.
- `cs.ParakeetJob` is available.
- `cs.ParakeetStream` is available where streaming is enabled.
- File transcription works.
- BLOB transcription works.
- Asynchronous transcription works.
- Results use the canonical schema.
- Callback delivery is safe.
- Multiple instances work.
- Resource cleanup works.

### **Packaging**

- Worker is bundled.
- Plug-in locates the worker.
- Runtime dependencies are packaged or documented.
- Models are downloaded separately.
- Offline transcription works after model installation.
- Model licenses are preserved.
- Release build is reproducible.

## **29. Implementation sequence**

### **Phase 1 — Backend feasibility**

1. Pin `parakeet-rs`.
2. Build a minimal Rust program.
3. Test CTC.
4. Test TDT.
5. Test multilingual language detection.
6. Test timestamp modes.
7. Test long-form behaviour.
8. Test EOU streaming.
9. Test optional diarization.
10. Test execution providers.
11. Document actual limitations.

**Deliverable:** Backend feasibility report and working Rust prototype.

### **Phase 2 — Core library**

1. Define canonical types.
2. Implement model registry.
3. Implement capability validation.
4. Implement audio decoding.
5. Implement resampling.
6. Implement backend adapters.
7. Implement result normalization.
8. Implement timestamps.
9. Implement long-form processing.
10. Implement export formats.

**Deliverable:** Rust transcription library.

### **Phase 3 — CLI**

1. Implement global arguments.
2. Implement `version`.
3. Implement `doctor`.
4. Implement model commands.
5. Implement `transcribe`.
6. Implement long-form options.
7. Implement streaming.
8. Implement diarization.
9. Implement export formats.
10. Implement exit codes.
11. Implement CLI tests.

**Deliverable:** Standalone CLI.

### **Phase 4 — Worker and IPC**

1. Implement JSONL.
2. Implement handshake.
3. Implement worker lifecycle.
4. Implement job scheduling.
5. Implement binary audio input.
6. Implement streaming events.
7. Implement cancellation.
8. Implement backpressure.
9. Implement crash recovery.
10. Implement protocol tests.

**Deliverable:** Persistent worker.

### **Phase 5 — 4D native bridge**

1. Confirm 4D SDK target.
2. Implement plug-in initialization.
3. Implement worker launch.
4. Implement IPC.
5. Implement event queues.
6. Implement buffer ownership.
7. Implement error translation.
8. Implement shutdown.

**Deliverable:** Working native bridge.

### **Phase 6 — 4D public classes**

1. Implement `cs.Parakeet`.
2. Implement configuration.
3. Implement model discovery.
4. Implement synchronous transcription.
5. Implement asynchronous transcription.
6. Implement `cs.ParakeetJob`.
7. Implement streaming API.
8. Implement `cs.ParakeetStream`.
9. Implement exports.
10. Implement callbacks.

**Deliverable:** Complete 4D component API.

### **Phase 7 — Packaging and acceptance**

1. Build target platforms.
2. Package plug-in and worker.
3. Verify runtime dependencies.
4. Test model installation.
5. Test offline operation.
6. Run integration tests.
7. Run stress tests.
8. Run accuracy and timestamp tests.
9. Complete acceptance checklist.
10. Prepare release documentation.

**Deliverable:** Release candidate.

## **30. Final architectural decisions**

| Concern              | Decision                                                     |
| -------------------- | ------------------------------------------------------------ |
| Product              | Parakeet ASR 4D component                                    |
| Public class         | `cs.Parakeet`                                                |
| Job class            | `cs.ParakeetJob`                                             |
| Streaming class      | `cs.ParakeetStream`                                          |
| Worker executable    | `parakeet-4d`                                                |
| Implementation       | Rust                                                         |
| ASR backend          | `parakeet-rs`                                                |
| Runtime              | ONNX Runtime or validated Burn configuration                 |
| Native integration   | 4D Plug-in SDK                                               |
| Process architecture | Separate persistent worker                                   |
| Control protocol     | Versioned JSONL                                              |
| Audio IPC            | Binary framed PCM                                            |
| Canonical audio      | 16 kHz mono float32                                          |
| Primary operation    | Offline transcription                                        |
| Long-form            | Windowed processing with overlap                             |
| Timestamps           | Tokens, words and sentences where supported                  |
| Streaming            | EOU, Nemotron, Unified and other verified streaming adapters |
| Diarization          | Optional Sortformer integration                              |
| Results              | Canonical structured JSON                                    |
| Export               | TXT, JSON, SRT, VTT                                          |
| Model management     | Component-owned cache                                        |
| Model distribution   | Download separately                                          |
| Concurrency          | One active inference per model instance initially            |
| Queue                | Bounded FIFO                                                 |
| Cancellation         | Cooperative                                                  |
| Platforms            | macOS and Windows initially                                  |

## **31. Definition of done**

The component is complete when a developer can use it from 4D without knowing anything about Rust, ONNX Runtime, Burn, model-specific APIs or IPC.

The following is the intended usage:

```
var $asr : cs.Parakeet
var $job : cs.ParakeetJob
var $result : Object

$asr:=cs.Parakeet.new({
    model: "parakeet-tdt-0.6b-v3";
    timestamps: "words";
    language: "auto";
    longForm: True
})

$job:=$asr.transcribeAsync(
    "/Users/Shared/meeting.wav";
    {
        format: "json";
        outputDirectory: "/Users/Shared/Transcripts"
    }
)

$result:=$job.wait(300)

If ($job.isFailed())
    ALERT($job.getError().message)
Else
    ALERT($result.text)
End if

$asr.dispose()
```

The exact 4D syntax must be validated against the selected 4D release. This is the intended public contract, not a claim that the sample has already been compiled against the SDK.

The equivalent CLI operation:

```
parakeet-4d transcribe \
  --model parakeet-tdt-0.6b-v3 \
  --wav "/Users/Shared/meeting.wav" \
  --timestamps words \
  --language auto \
  --window-sec 60 \
  --overlap 0.25 \
  --format json \
  --output-dir "/Users/Shared/Transcripts"
```

Both interfaces must produce the same canonical transcription result when supplied with equivalent settings.

## **32. Primary technical references**

These are the implementation references. The developer must check them again when pinning dependencies and preparing the release.

1. [parakeet-rs — primary Rust inference backend](https://github.com/altunenes/parakeet-rs?utm_source=chatgpt.com) — Rust API, model families, audio requirements, timestamps, streaming and diarization.
2. [parakeet-rs on docs.rs](https://docs.rs/crate/parakeet-rs/latest?utm_source=chatgpt.com) — published crate documentation and feature configuration.
3. [NVIDIA Parakeet ASR collection](https://huggingface.co/collections/nvidia/parakeet-asr?utm_source=chatgpt.com) — model inventory.
4. [NVIDIA NeMo ASR checkpoints](https://docs.nvidia.com/nemo/speech/nightly/asr/asr_checkpoints.html?utm_source=chatgpt.com) — model architecture and language information.
5. [Transcribepsy2 DESIGN.md](https://github.com/miyako/Transcribepsy2/blob/main/DESIGN.md?utm_source=chatgpt.com) — CLI design precedent.
6. [4D Plugin SDK](https://github.com/4d/4D-Plugin-SDK?utm_source=chatgpt.com) — native plug-in API.
7. [4D Plugin API documentation](https://developer.4d.com/4D-Plugin-SDK/?utm_source=chatgpt.com) — SDK reference.
8. [4D SystemWorker](https://developer.4d.com/docs/API/SystemWorkerClass?utm_source=chatgpt.com) — alternative process-management reference.

### **32.1 Important implementation qualifications**

Two items must be resolved before the implementation contracts are frozen:

**First: the exact&#x20;**`parakeet-rs`**&#x20;revision.** The backend is evolving, including the addition of the Burn backend. The developer must pin the actual release, inspect its source and compile every intended model adapter. The example dependency declaration in this document is a starting point, not a substitute for that verification.

**Second: the exact 4D execution model.** The SDK version, plug-in command registration, worker process management, thread affinity and callback delivery must be confirmed against the target 4D release. The public class contracts should remain stable even if the native bridge implementation changes.

The supplied `Transcribepsy2` DESIGN.md is the CLI compatibility reference. Its exact contents should be compared line by line during implementation; the compatibility flags specified here are the minimum intended common interface.

**Final requirement:** Do not reduce this project to a thin wrapper around a single `transcribe()` call. The deliverable is a complete 4D ASR component with a stable model registry, a usable CLI, structured results, timestamps, long-form handling, streaming where supported, and a maintainable native process boundary.