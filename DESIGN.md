# **Qwen3-TTS for 4D**

## **Developer Implementation Specification**

Version 1.0 · 19 December 2026 · Implementation baseline

| Property                 | Specification                        |
| ------------------------ | ------------------------------------ |
| Project                  | Qwen3-TTS for 4D                     |
| Component                | `Qwen3TTS.4dbase`                    |
| Public 4D class          | `cs.Qwen3TTS`                        |
| Native executable        | `qwen3-tts-4d`                       |
| Implementation language  | Rust                                 |
| Primary inference engine | `TrevorS/qwen3-tts-rs`               |
| Model family             | Qwen3-TTS 12Hz                       |
| Control protocol         | JSON Lines (JSONL), version 1        |
| Integration              | `4D.SystemWorker`                    |
| Audio output             | WAV and direct audio-device playback |

# **1. Project objective**

Develop a production-quality 4D component that exposes the Qwen3-TTS model family through a consistent, native-feeling 4D API.

The component must allow 4D developers to:

1. Generate speech from text using predefined voices.
2. Design new voices using natural-language descriptions.
3. Clone voices from reference recordings.
4. Choose between the 0.6B and 1.7B model variants.
5. Generate audio into WAV files.
6. Play generated audio through a selected audio output device.
7. Play and record the same generated audio simultaneously.
8. Perform streaming synthesis with low time-to-first-audio.
9. Execute asynchronous jobs with progress reporting and cancellation.
10. Reuse loaded models between requests.
11. Download, inspect and manage model assets.
12. Operate offline after models have been downloaded.

The implementation must be a CLI-backed 4D component, not a traditional native 4D plug-in.

All inference, model loading, audio processing, WAV writing and device playback belong to the Rust executable.

The 4D layer is responsible for configuration, process management, job management and presenting a stable object-oriented interface.

## **1.1 Core design principles**

- **Rust-first:** No Python runtime or Python installation may be required.
- **One inference, multiple destinations:** Simultaneous playback and recording must use the same generated PCM stream.
- **Streaming-first:** Audio should become available before the entire utterance has been generated.
- **Persistent inference:** Models should remain loaded between requests when using server mode.
- **Stable public API:** Internal Rust APIs and CLI implementation details must not leak into the 4D interface.
- **Structured communication:** stdout is exclusively a versioned JSONL protocol.
- **Binary audio transport:** Continuous PCM data must never be base64-encoded into JSONL.
- **Explicit model compatibility:** Unsupported model and synthesis-mode combinations must be rejected.
- **Predictable lifecycle:** Every job must support status inspection and cancellation.
- **Offline operation:** Cached models must work without network access.

# **2. Reference implementations and technology selection**

Three Rust implementations have been identified.

## **2.1 Primary implementation: TrevorS/qwen3-tts-rs**

[TrevorS/qwen3-tts-rs](https://github.com/TrevorS/qwen3-tts-rs?utm_source=chatgpt.com)

Selected primary backend

This implementation should be the foundation of the component.

Reasons:

- Pure Rust inference based on Hugging Face Candle.
- No Python or ONNX runtime.
- Supports all five released Qwen3-TTS 12Hz model variants.
- Supports CustomVoice, VoiceDesign and voice cloning.
- Supports ICL and x-vector-only cloning.
- Provides streaming synthesis.
- Supports CPU, CUDA and Metal-related acceleration features.
- Provides Hugging Face model integration.
- Uses Rust-native audio processing libraries.

Its documented synthesis API includes:

```
model.synthesize(...)
model.synthesize_streaming(...)
model.synthesize_with_voice(...)
model.synthesize_voice_clone(...)
model.synthesize_voice_design(...)
model.create_voice_clone_prompt(...)
```

The implementation exposes `SynthesisOptions`, model/device selection and audio buffers.

The native executable must integrate the library directly rather than invoke its existing demonstration CLI as a subprocess.

The upstream API must be pinned to a specific reviewed Git revision. Do not track a moving branch in release builds.

## **2.2 Alternative: second-state/qwen3_tts_rs**

[second-state/qwen3_tts_rs](https://github.com/second-state/qwen3_tts_rs?utm_source=chatgpt.com)

This implementation provides:

- Named-speaker synthesis.
- Voice cloning.
- An API server.
- CPU and CUDA execution.
- Precision controls including FP32, FP16, BF16 and INT8.
- Persistent model loading in server mode.
- WAV output.

It is a useful alternative implementation and reference for CLI ergonomics and deployment.

However, its current architecture and dependencies must be evaluated separately. It must not be assumed to expose the same streaming interface or runtime behavior as the primary backend.

The component must not depend on its existing executable.

## **2.3 Alternative: danielclough/qwen3-tts-rs**

[danielclough/qwen3-tts-rs](https://github.com/danielclough/qwen3-tts-rs?utm_source=chatgpt.com)

This is another Candle-based implementation.

Notable capabilities include:

- CustomVoice.
- VoiceDesign.
- VoiceClone.
- Speaker encoder support.
- Voice prompt caching.
- Local and URL-based reference audio.
- Batch processing.
- Generation parameter controls.
- Standalone tokenizer utilities.

It is useful as an implementation reference, particularly for voice-prompt caching and CLI behavior.

It should not be combined indiscriminately with the primary backend. Differences in model loading, tokenizer handling and generation semantics must be treated as separate implementations.

## **2.4 Backend decision**

The first release must use TrevorS as the sole production inference backend.

The internal architecture should nevertheless isolate inference behind a Rust trait so that alternative backends can be introduced later without changing the CLI protocol or 4D API.

```
pub trait TtsEngine: Send + Sync {
    fn load_model(
        &mut self,
        config: &ModelConfig,
    ) -> Result<(), TtsError>;

    fn synthesize(
        &mut self,
        request: &SynthesisRequest,
        cancel: &CancellationToken,
    ) -> Result<AudioBuffer, TtsError>;

    fn synthesize_streaming(
        &mut self,
        request: &SynthesisRequest,
        cancel: &CancellationToken,
        sink: &mut dyn AudioSink,
    ) -> Result<SynthesisResult, TtsError>;

    fn unload_model(&mut self) -> Result<(), TtsError>;

    fn model_info(&self) -> ModelInfo;
}
```

The trait is an architectural contract, not a claim that these methods already exist in the upstream crate.

The adapter must map the actual pinned upstream API to this contract.

# **3. Qwen3-TTS model compatibility**

Official model collection:

[Qwen3-TTS Hugging Face collection](https://huggingface.co/collections/Qwen/qwen3-tts?utm_source=chatgpt.com)

Official source:

[QwenLM/Qwen3-TTS](https://github.com/QwenLM/Qwen3-TTS?utm_source=chatgpt.com)

The first release targets the five officially released 12Hz synthesis models and their shared tokenizer.

## **3.1 Model matrix**

| Model              | Size | Supported mode | Voice conditioning |
| ------------------ | ---- | -------------- | ------------------ |
| `0.6B-Base`        | 0.6B | Clone          | Reference audio    |
| `1.7B-Base`        | 1.7B | Clone          | Reference audio    |
| `0.6B-CustomVoice` | 0.6B | Custom         | Preset speaker     |
| `1.7B-CustomVoice` | 1.7B | Custom         | Preset speaker     |
| `1.7B-VoiceDesign` | 1.7B | Design         | Text description   |

All five models use the Qwen3-TTS 12Hz tokenizer family.

The tokenizer is a separate model asset:

`Qwen/Qwen3-TTS-Tokenizer-12Hz`

The implementation must validate that the selected model and tokenizer are compatible.

## **3.2 Model identifiers**

The following identifiers must be supported:

```
Qwen/Qwen3-TTS-12Hz-0.6B-Base
Qwen/Qwen3-TTS-12Hz-1.7B-Base

Qwen/Qwen3-TTS-12Hz-0.6B-CustomVoice
Qwen/Qwen3-TTS-12Hz-1.7B-CustomVoice

Qwen/Qwen3-TTS-12Hz-1.7B-VoiceDesign

Qwen/Qwen3-TTS-Tokenizer-12Hz
```

The CLI must accept either:

- A Hugging Face model identifier.
- An absolute local model directory.

The CLI must also support an explicit tokenizer directory override.

## **3.3 Mode compatibility matrix**

Mandatory validation

| Model family     | CustomVoice | VoiceDesign | Clone ICL | Clone X-vector |
| ---------------- | ----------- | ----------- | --------- | -------------- |
| 0.6B Base        | No          | No          | Yes       | Yes            |
| 1.7B Base        | No          | No          | Yes       | Yes            |
| 0.6B CustomVoice | Yes         | No          | No        | No             |
| 1.7B CustomVoice | Yes         | No          | No        | No             |
| 1.7B VoiceDesign | No          | Yes         | No        | No             |

Invalid combinations must return an explicit error.

Do not rely on the inference engine to detect and reject every invalid combination. The CLI must validate the model configuration before loading or generating audio.

## **3.4 Language support**

All five official synthesis models support the following ten languages:

| Language   | CLI identifier |
| ---------- | -------------- |
| Chinese    | `chinese`      |
| English    | `english`      |
| Japanese   | `japanese`     |
| Korean     | `korean`       |
| German     | `german`       |
| French     | `french`       |
| Russian    | `russian`      |
| Portuguese | `portuguese`   |
| Spanish    | `spanish`      |
| Italian    | `italian`      |

The CLI must additionally accept:

```
auto
```

`auto` requests automatic language adaptation where supported by the backend.

Language matching must be case-insensitive.

The public 4D API should use these normalized identifiers rather than expose upstream enum representations.

## **3.5 CustomVoice speakers**

The nine official preset voices are:

| Speaker  | CLI identifier |
| -------- | -------------- |
| Vivian   | `vivian`       |
| Serena   | `serena`       |
| Uncle_Fu | `uncle_fu`     |
| Dylan    | `dylan`        |
| Eric     | `eric`         |
| Ryan     | `ryan`         |
| Aiden    | `aiden`        |
| Ono_Anna | `ono_anna`     |
| Sohee    | `sohee`        |

The CLI must accept names case-insensitively and normalize underscores and documented aliases.

The canonical values returned by `voices` must be stable.

A voice name must be validated against the loaded model's speaker inventory.

Do not hardcode the assumption that all future Qwen models will have exactly nine speakers.

## **3.6 Voice conditioning modes**

### **CustomVoice**

Required:

- CustomVoice model.
- Text.
- Speaker.

Optional:

- Language.
- Style instruction.
- Generation parameters.

### **VoiceDesign**

Required:

- VoiceDesign model.
- Text.
- Natural-language voice description.

The instruction must be passed as a distinct field. It must not be merged into the speech text.

### **VoiceClone ICL**

Required:

- Base model.
- Reference audio.
- Reference transcript.
- Text to synthesize.

The reference transcript must correspond to the supplied recording.

### **VoiceClone X-vector-only**

Required:

- Base model.
- Reference audio.
- Text to synthesize.

Reference transcript is omitted.

This mode should be documented as faster and potentially lower quality than ICL.

# **4. Overall architecture**

## **4.1 Architecture diagram**

```
                  4D DATABASE
                       |
                       |
                cs.Qwen3TTS
                       |
              _WorkerController
                       |
                 4D.SystemWorker
                       |
                       v
                qwen3-tts-4d
                       |
          +------------+------------+
          |                         |
     JSONL CONTROL              PCM AUDIO
          |                         |
          |                         |
      Protocol                  Audio IPC
          |                         |
          v                         v
      Job Manager              Audio Distributor
          |                         |
          |                 +-------+-------+
          |                 |               |
          |                 v               v
          |              WAV Writer      CPAL Output
          |                 |               |
          |                 v               v
          |              Output.wav     Audio Device
          |
          v
      TtsEngine
          |
          v
      Candle / qwen3-tts-rs
          |
          +-- Talker
          |
          +-- Code Predictor
          |
          +-- 12Hz Audio Decoder
          |
          +-- Voice Conditioning
```

## **4.2 Process architecture**

Two operating modes are required.

### **One-shot mode**

A new process is launched for an individual synthesis request.

Characteristics:

- Simple process lifecycle.
- Suitable for batch jobs and command-line usage.
- Model is loaded for each invocation.
- No persistent state.
- Easy debugging.

### **Persistent server mode**

A long-running process loads the model once and handles multiple requests.

Characteristics:

- Model remains resident in memory.
- Multiple sequential requests.
- Job IDs.
- Streaming events.
- Individual job cancellation.
- Explicit shutdown.
- Model switching when required.

Persistent server mode is the recommended 4D default.

## **4.3 Concurrency**

Version 1 must support one active synthesis job per worker process.

Additional requests may be queued.

This restriction is deliberate: it avoids uncontrolled GPU memory usage, concurrent Candle model mutation and audio-device contention.

The architecture must not prevent future support for multiple independent workers.

A queued request must be distinguishable from a running request.

# **5. Rust implementation requirements**

## **5.1 Language and dependencies**

Use stable Rust.

Recommended dependencies:

| Purpose            | Crate                                    |
| ------------------ | ---------------------------------------- |
| Inference          | `qwen3-tts`                              |
| CLI                | `clap`                                   |
| Serialization      | `serde`                                  |
| JSON               | `serde_json`                             |
| Errors             | `thiserror`                              |
| General errors     | `anyhow`                                 |
| Logging            | `tracing`                                |
| Logging subscriber | `tracing-subscriber`                     |
| Audio device       | `cpal`                                   |
| WAV                | `hound`                                  |
| Resampling         | `rubato`                                 |
| Async runtime      | `tokio`                                  |
| Cancellation       | `tokio-util`                             |
| UUID               | `uuid`                                   |
| Temporary files    | `tempfile`                               |
| Hashing            | `sha2`                                   |
| Model downloads    | `hf-hub` or the upstream hub integration |
| CLI progress       | `indicatif`                              |

Use the audio and model utilities already supplied by the upstream crate where practical.

Avoid duplicate implementations of functionality already provided by the selected backend.

Pin all dependencies through `Cargo.lock`.

## **5.2 Cargo features**

The executable should expose explicit build features.

Proposed feature configuration:

```
[features]
default = ["cpu", "hub"]

cpu = ["qwen3-tts/cpu"]
hub = ["qwen3-tts/hub"]

metal = [
    "qwen3-tts/metal",
    "qwen3-tts/accelerate"
]

cuda = [
    "qwen3-tts/cuda"
]

flash-attn = [
    "cuda",
    "qwen3-tts/flash-attn"
]
```

The actual feature names must be checked against the pinned upstream revision.

Do not assume all platform features can be enabled simultaneously.

## **5.3 Device selection**

Supported device identifiers:

```
auto
cpu
cuda
cuda:0
cuda:1
metal
```

Rules:

- `auto` selects the best supported available device.
- `cpu` forces CPU execution.
- `cuda` selects the default CUDA device.
- `cuda:N` selects an explicit CUDA device.
- `metal` requests Apple Metal acceleration.
- Unsupported device requests fail before model loading.

The runtime must report the actual selected device.

It must never silently claim GPU acceleration when inference is running on CPU.

## **5.4 Precision**

Expose the precision selection only where the backend supports it.

Initial public values:

```
auto
fp32
bf16
```

Do not advertise FP16 or INT8 until they are implemented and validated in the selected Candle backend.

Default:

```
auto
```

The runtime should choose a supported precision according to device and backend capabilities.

## **5.5 Model loading**

The Rust adapter must:

1. Resolve the model identifier or local path.
2. Resolve the tokenizer directory.
3. Validate required files.
4. Detect the model variant from configuration.
5. Validate the tokenizer version.
6. Select the execution device.
7. Load model weights.
8. Initialize audio decoding.
9. Publish `model_loaded`.

The loader must not infer a model variant from a directory name alone when `config.json` provides authoritative information.

## **5.6 Streaming**

Streaming synthesis must use the upstream streaming API.

The implementation must consume audio chunks as they are generated.

Each chunk must be:

- Validated.
- Converted to the component's canonical PCM format.
- Assigned a monotonically increasing sequence number.
- Delivered to the audio distributor.
- Written to the recording destination when requested.

The consumer must not wait for the entire utterance before starting playback.

If the upstream streaming implementation has no safe cancellation point inside a generation step, cancellation must be checked between chunks and at other supported interruption boundaries.

## **5.7 Audio format**

The canonical internal format must be:

| Property       | Value           |
| -------------- | --------------- |
| Sample rate    | 24,000 Hz       |
| Channels       | 1               |
| Samples        | Float32         |
| Representation | Interleaved PCM |

The actual upstream audio metadata must be checked rather than assumed.

The default WAV output must be:

- RIFF/WAVE.
- PCM signed 16-bit.
- 24,000 Hz.
- Mono.

The output format may be extended later without changing the JSONL control protocol.

## **5.8 Audio distribution**

```
             Streaming PCM
                   |
                   v
             Audio Distributor
                   |
           +-------+-------+
           |               |
           v               v
        WAV Writer     Playback Queue
                           |
                           v
                         CPAL
                           |
                           v
                      Audio Device
```

Requirements:

- Both destinations receive identical source samples.
- The model must never be invoked twice for `both` output.
- Playback must use bounded queues.
- The CPAL callback must not block.
- The CPAL callback must not perform inference or file I/O.
- Device sample-rate conversion must be handled separately.
- Mono audio must be mapped correctly to stereo devices.
- Device disconnection must generate a structured error.
- Playback underruns must be counted and reported.
- Back-pressure must have a documented policy.

## **5.9 WAV file handling**

The output writer must:

1. Validate the destination.
2. Check whether the file exists.
3. Respect the overwrite option.
4. Write to a temporary sibling file.
5. Finalize the WAV header.
6. Rename to the destination on success.
7. Clean up temporary files after failures.

On cancellation, the default policy is to delete incomplete temporary output.

An optional `keep_partial` setting may preserve a valid partial WAV.

Never delete an existing user file during error cleanup.

# **6. Native CLI specification**

## **6.1 Executable**

```
qwen3-tts-4d
```

Windows:

```
qwen3-tts-4d.exe
```

The CLI must be the only interface required by 4D.

## **6.2 Command structure**

The following commands are mandatory:

| Command           | Purpose                       |
| ----------------- | ----------------------------- |
| `version`         | Runtime and protocol versions |
| `doctor`          | Runtime diagnostics           |
| `models`          | Model inventory               |
| `models download` | Download a model              |
| `models inspect`  | Inspect model metadata        |
| `voices`          | List available voices         |
| `devices`         | List audio output devices     |
| `synthesize`      | One-shot speech synthesis     |
| `serve`           | Start persistent worker       |
| `status`          | Query worker and job status   |
| `cancel`          | Cancel an active job          |

Command aliases:

```
generate = synthesize
```

The alias must not introduce different behavior.

## **6.3 Global arguments**

All commands should accept the following applicable global arguments:

| Argument      | Type    | Default    | Description                         |
| ------------- | ------- | ---------- | ----------------------------------- |
| `--config`    | Path    | None       | Configuration file                  |
| `--cache-dir` | Path    | OS default | Model cache                         |
| `--offline`   | Boolean | False      | Disable network access              |
| `--device`    | Enum    | `auto`     | Execution device                    |
| `--precision` | Enum    | `auto`     | Inference precision                 |
| `--threads`   | Integer | `0`        | CPU thread count; 0 = automatic     |
| `--log-level` | Enum    | `warn`     | Diagnostic logging                  |
| `--json`      | Boolean | False      | JSON output for non-worker commands |

Valid log levels:

```
trace
debug
info
warn
error
```

All paths must support Unicode.

## **6.4 Synthesis command**

Canonical syntax:

```
qwen3-tts-4d synthesize \
  --model MODEL \
  --mode MODE \
  --text TEXT \
  --output OUTPUT.wav
```

### **Required arguments**

| Argument      | Type   | Requirement                           |
| ------------- | ------ | ------------------------------------- |
| `--model`     | String | Required                              |
| `--mode`      | Enum   | Required                              |
| `--text`      | String | Required unless `--text-file` is used |
| `--text-file` | Path   | Alternative to `--text`               |

Exactly one of `--text` or `--text-file` must be supplied.

### **Model arguments**

| Argument          | Type   | Default       |
| ----------------- | ------ | ------------- |
| `--model`         | String | Required      |
| `--tokenizer-dir` | Path   | Auto-resolved |
| `--cache-dir`     | Path   | OS default    |

### **Synthesis arguments**

| Argument               | Type    | Default  |
| ---------------------- | ------- | -------- |
| `--mode`               | Enum    | Required |
| `--language`           | String  | `auto`   |
| `--speaker`            | String  | None     |
| `--instruct`           | String  | None     |
| `--ref-audio`          | Path    | None     |
| `--ref-text`           | String  | None     |
| `--x-vector-only`      | Boolean | False    |
| `--seed`               | Integer | 42       |
| `--temperature`        | Float   | 0.7      |
| `--top-k`              | Integer | 50       |
| `--top-p`              | Float   | 0.9      |
| `--repetition-penalty` | Float   | 1.05     |
| `--frames`             | Integer | 2048     |
| `--duration`           | Float   | None     |

The values above are the initial CLI defaults and must be checked against the pinned backend's `SynthesisOptions` defaults before release. The CLI contract must remain explicit even if upstream defaults change.

### **Mode values**

```
custom
design
clone
```

### **Output arguments**

| Argument         | Type    | Default      |
| ---------------- | ------- | ------------ |
| `--output`       | Path    | `output.wav` |
| `--output-mode`  | Enum    | `file`       |
| `--device-id`    | String  | `default`    |
| `--overwrite`    | Boolean | False        |
| `--stream`       | Boolean | False        |
| `--keep-partial` | Boolean | False        |

Output modes:

```
file
device
both
```

`file` requires an output path.

`device` requires an available audio output device.

`both` requires both destinations.

### **Clone arguments**

ICL:

```
qwen3-tts-4d synthesize \
  --model Qwen/Qwen3-TTS-12Hz-1.7B-Base \
  --mode clone \
  --ref-audio reference.wav \
  --ref-text "The transcript of the reference recording." \
  --text "The generated speech."
```

X-vector-only:

```
qwen3-tts-4d synthesize \
  --model Qwen/Qwen3-TTS-12Hz-0.6B-Base \
  --mode clone \
  --ref-audio reference.wav \
  --x-vector-only \
  --text "The generated speech."
```

Validation:

- `--ref-audio` is mandatory for clone mode.
- `--ref-text` is mandatory unless `--x-vector-only` is specified.
- `--x-vector-only` is only valid for Base models.
- Supplying both `--x-vector-only` and `--ref-text` must be rejected to avoid ambiguous behavior.

### **CustomVoice arguments**

```
qwen3-tts-4d synthesize \
  --model Qwen/Qwen3-TTS-12Hz-1.7B-CustomVoice \
  --mode custom \
  --speaker vivian \
  --language english \
  --instruct "Speak in a cheerful, energetic tone." \
  --text "Hello from 4D."
```

Validation:

- `--speaker` is required.
- `--instruct` is optional.
- The selected model must be CustomVoice.

### **VoiceDesign arguments**

```
qwen3-tts-4d synthesize \
  --model Qwen/Qwen3-TTS-12Hz-1.7B-VoiceDesign \
  --mode design \
  --instruct "A warm, friendly voice with a gentle British accent." \
  --language english \
  --text "Hello from 4D."
```

Validation:

- `--instruct` is required.
- `--speaker` is invalid.
- Reference-audio arguments are invalid.
- Only the 1.7B VoiceDesign model is supported.

## **6.5 Text input behavior**

The CLI must support:

1. Inline UTF-8 text.
2. UTF-8 text files.
3. Unicode punctuation.
4. Japanese and Chinese characters.
5. Newlines.
6. Long text within documented model/runtime limits.

The implementation must not assume ASCII.

Text-file reading must reject invalid UTF-8 with a clear error.

Text length limits should be configurable only within the capabilities of the upstream backend. The CLI must not silently truncate input.

# **7. Exact CLI examples**

## **7.1 List models**

```
qwen3-tts-4d models
```

JSON:

```
qwen3-tts-4d models --json
```

## **7.2 Download model**

```
qwen3-tts-4d models download \
  Qwen/Qwen3-TTS-12Hz-1.7B-CustomVoice
```

Download the tokenizer:

```
qwen3-tts-4d models download \
  Qwen/Qwen3-TTS-Tokenizer-12Hz
```

The downloader must report progress on stderr for interactive use and structured events when invoked through the worker protocol.

## **7.3 List voices**

```
qwen3-tts-4d voices \
  --model Qwen/Qwen3-TTS-12Hz-1.7B-CustomVoice
```

## **7.4 List devices**

```
qwen3-tts-4d devices
```

## **7.5 Generate a WAV file**

```
qwen3-tts-4d synthesize \
  --model Qwen/Qwen3-TTS-12Hz-0.6B-CustomVoice \
  --mode custom \
  --speaker ryan \
  --language english \
  --text "Hello world." \
  --output hello.wav
```

## **7.6 Streaming playback**

```
qwen3-tts-4d synthesize \
  --model Qwen/Qwen3-TTS-12Hz-1.7B-CustomVoice \
  --mode custom \
  --speaker vivian \
  --text "Hello from the streaming speech engine." \
  --output-mode device \
  --stream
```

## **7.7 Simultaneous playback and recording**

```
qwen3-tts-4d synthesize \
  --model Qwen/Qwen3-TTS-12Hz-1.7B-CustomVoice \
  --mode custom \
  --speaker serena \
  --text "This speech is being recorded and played simultaneously." \
  --output-mode both \
  --output speech.wav \
  --device-id default \
  --stream
```

## **7.8 Start persistent worker**

```
qwen3-tts-4d serve \
  --model Qwen/Qwen3-TTS-12Hz-1.7B-CustomVoice \
  --device auto \
  --precision auto \
  --protocol 1
```

Worker mode must reserve stdout exclusively for JSONL.

# **8. JSONL communication protocol**

## **8.1 Protocol design**

The persistent worker communicates with 4D using a versioned JSON Lines protocol.

Each line contains exactly one valid JSON object.

Transport responsibilities:

| Channel    | Purpose                         |
| ---------- | ------------------------------- |
| stdin      | Commands and requests           |
| stdout     | Structured responses and events |
| stderr     | Diagnostics and logging         |
| Binary IPC | PCM audio data                  |

Protocol version:

```
1
```

The worker must never print human-readable status messages to stdout.

## **8.2 Common message envelope**

All JSONL messages must contain:

```
{
  "protocol": 1,
  "type": "request",
  "id": "unique-message-id",
  "timestamp": "2026-12-19T12:00:00Z"
}
```

Fields:

| Field       | Type    | Required | Description        |
| ----------- | ------- | -------- | ------------------ |
| `protocol`  | Integer | Yes      | Protocol version   |
| `type`      | String  | Yes      | Message category   |
| `id`        | String  | Yes      | Unique message ID  |
| `timestamp` | String  | No       | RFC 3339 timestamp |

The timestamp is informational. Message ordering must rely on sequence numbers and IDs, not wall-clock time.

## **8.3 Request schema**

### **Synthesis request**

```
{
  "protocol": 1,
  "type": "request",
  "id": "req-001",
  "operation": "synthesize",
  "job_id": "job-001",
  "model": {
    "id": "Qwen/Qwen3-TTS-12Hz-1.7B-CustomVoice",
    "tokenizer": null
  },
  "synthesis": {
    "mode": "custom",
    "text": "Hello from 4D.",
    "language": "english",
    "speaker": "vivian",
    "instruct": "Speak naturally and warmly.",
    "reference": null,
    "parameters": {
      "seed": 42,
      "temperature": 0.7,
      "top_k": 50,
      "top_p": 0.9,
      "repetition_penalty": 1.05,
      "frames": 2048
    }
  },
  "output": {
    "mode": "both",
    "file": "/absolute/path/speech.wav",
    "device_id": "default",
    "format": "wav_pcm16",
    "stream": true,
    "keep_partial": false
  }
}
```

### **Reference audio object**

For clone requests:

```
{
  "path": "/absolute/path/reference.wav",
  "transcript": "The transcript of the reference recording.",
  "x_vector_only": false
}
```

For X-vector-only:

```
{
  "path": "/absolute/path/reference.wav",
  "transcript": null,
  "x_vector_only": true
}
```

The `reference` object must be null for CustomVoice and VoiceDesign.

## **8.4 Request validation**

The worker must reject:

- Unknown protocol versions.
- Missing required fields.
- Invalid model identifiers.
- Incompatible model/mode combinations.
- Missing reference audio.
- Missing ICL transcript.
- Missing speaker.
- Missing VoiceDesign instruction.
- Invalid output mode.
- Invalid audio-device identifiers.
- Invalid sampling parameters.
- Non-finite numeric values.
- Invalid paths.
- Duplicate active job IDs.

An invalid request must not crash the worker.

## **8.5 Event schemas**

### **Accepted**

```
{
  "protocol": 1,
  "type": "event",
  "event": "accepted",
  "job_id": "job-001",
  "sequence": 1
}
```

### **Queued**

```
{
  "protocol": 1,
  "type": "event",
  "event": "queued",
  "job_id": "job-001",
  "position": 1,
  "sequence": 2
}
```

### **Model loading**

```
{
  "protocol": 1,
  "type": "event",
  "event": "model_loading",
  "job_id": "job-001",
  "model": "Qwen/Qwen3-TTS-12Hz-1.7B-CustomVoice",
  "sequence": 3
}
```

### **Model loaded**

```
{
  "protocol": 1,
  "type": "event",
  "event": "model_loaded",
  "job_id": "job-001",
  "model": "Qwen/Qwen3-TTS-12Hz-1.7B-CustomVoice",
  "device": "metal",
  "sequence": 4
}
```

### **Synthesis started**

```
{
  "protocol": 1,
  "type": "event",
  "event": "synthesis_started",
  "job_id": "job-001",
  "sequence": 5
}
```

### **First audio**

```
{
  "protocol": 1,
  "type": "event",
  "event": "first_audio",
  "job_id": "job-001",
  "elapsed_ms": 580,
  "sequence": 6
}
```

### **Audio chunk metadata**

```
{
  "protocol": 1,
  "type": "event",
  "event": "audio_chunk",
  "job_id": "job-001",
  "chunk_index": 0,
  "sample_rate": 24000,
  "channels": 1,
  "samples": 19200,
  "duration_ms": 800,
  "sequence": 7
}
```

The actual PCM samples travel through the binary audio channel, not through this JSON object.

### **Progress**

```
{
  "protocol": 1,
  "type": "event",
  "event": "progress",
  "job_id": "job-001",
  "audio_duration_ms": 1600,
  "elapsed_ms": 1200,
  "sequence": 8
}
```

Progress must not be represented as an invented percentage when the backend cannot accurately determine total generation progress.

### **Playback started**

```
{
  "protocol": 1,
  "type": "event",
  "event": "playing",
  "job_id": "job-001",
  "device_id": "default",
  "sequence": 9
}
```

### **Completed**

```
{
  "protocol": 1,
  "type": "event",
  "event": "completed",
  "job_id": "job-001",
  "result": {
    "file": "/absolute/path/speech.wav",
    "sample_rate": 24000,
    "channels": 1,
    "encoding": "pcm_s16le",
    "duration_ms": 3400,
    "samples": 81600
  },
  "metrics": {
    "load_ms": 0,
    "time_to_first_audio_ms": 580,
    "generation_ms": 3100,
    "real_time_factor": 0.91
  },
  "sequence": 10
}
```

When the output is device-only, `file` must be null.

Metrics unavailable for a particular operation must be null rather than fabricated.

### **Cancelled**

```
{
  "protocol": 1,
  "type": "event",
  "event": "cancelled",
  "job_id": "job-001",
  "partial_output": null,
  "sequence": 11
}
```

### **Failed**

```
{
  "protocol": 1,
  "type": "event",
  "event": "failed",
  "job_id": "job-001",
  "error": {
    "code": "model_not_found",
    "message": "The requested model is not available.",
    "details": {}
  },
  "sequence": 11
}
```

## **8.6 Control request schemas**

### **Cancel**

```
{
  "protocol": 1,
  "type": "request",
  "id": "req-cancel-001",
  "operation": "cancel",
  "job_id": "job-001"
}
```

Response:

```
{
  "protocol": 1,
  "type": "response",
  "id": "req-cancel-001",
  "ok": true,
  "value": {
    "job_id": "job-001",
    "status": "cancelling"
  },
  "error": null
}
```

### **Status**

```
{
  "protocol": 1,
  "type": "request",
  "id": "req-status-001",
  "operation": "status",
  "job_id": "job-001"
}
```

### **Ping**

```
{
  "protocol": 1,
  "type": "request",
  "id": "req-ping-001",
  "operation": "ping"
}
```

Response:

```
{
  "protocol": 1,
  "type": "response",
  "id": "req-ping-001",
  "ok": true,
  "value": {
    "status": "ready",
    "protocol": 1
  },
  "error": null
}
```

### **Shutdown**

```
{
  "protocol": 1,
  "type": "request",
  "id": "req-shutdown-001",
  "operation": "shutdown"
}
```

The worker must finish or cancel active work according to the shutdown policy, release model resources and exit cleanly.

## **8.7 Binary audio IPC**

The control protocol must remain JSONL.

Audio data must use a separate binary transport.

Recommended initial implementation:

- A dedicated local IPC socket per worker.
- A unique random session token.
- Loopback-only TCP fallback where native local IPC is not practical.
- One audio stream per active job.
- Fixed PCM representation.
- Explicit chunk framing.

Suggested binary frame header:

| Field          | Size     | Description            |
| -------------- | -------- | ---------------------- |
| Magic          | 4 bytes  | `Q3AU`                 |
| Version        | 2 bytes  | Protocol version       |
| Flags          | 2 bytes  | Frame flags            |
| Job ID         | 16 bytes | UUID                   |
| Chunk index    | 4 bytes  | Sequential chunk       |
| Sample rate    | 4 bytes  | Hz                     |
| Channels       | 2 bytes  | Channel count          |
| Sample format  | 2 bytes  | Float32                |
| Payload length | 4 bytes  | Bytes following header |

All integer fields must use little-endian byte order.

The implementation must document UUID byte ordering and validate the maximum payload length.

End-of-stream must be explicitly signaled.

A chunk must never be interpreted as complete merely because a socket read returned fewer bytes than requested.

# **9. Error handling**

## **9.1 Standard error envelope**

All failures must use:

```
{
  "ok": false,
  "value": null,
  "error": {
    "code": "invalid_mode",
    "message": "The selected mode is not supported by this model.",
    "details": {
      "model": "Qwen/Qwen3-TTS-12Hz-0.6B-Base",
      "mode": "custom"
    }
  }
}
```

## **9.2 Required error codes**

| Code                      | Meaning                                |
| ------------------------- | -------------------------------------- |
| `invalid_request`         | Malformed request                      |
| `invalid_mode`            | Unsupported synthesis mode             |
| `invalid_model`           | Unknown or incompatible model          |
| `model_not_found`         | Model unavailable                      |
| `model_not_cached`        | Model unavailable offline              |
| `model_load_failed`       | Model loading failure                  |
| `tokenizer_not_found`     | Tokenizer unavailable                  |
| `tokenizer_mismatch`      | Incompatible tokenizer                 |
| `device_unavailable`      | Requested execution device unavailable |
| `audio_device_not_found`  | Output device unavailable              |
| `audio_device_lost`       | Device disconnected                    |
| `audio_backpressure`      | Audio consumer cannot keep up          |
| `reference_audio_invalid` | Invalid reference recording            |
| `reference_text_required` | ICL transcript missing                 |
| `speaker_required`        | CustomVoice speaker missing            |
| `instruction_required`    | VoiceDesign instruction missing        |
| `generation_failed`       | Inference failure                      |
| `cancelled`               | Job cancelled                          |
| `output_exists`           | Destination exists                     |
| `output_write_failed`     | WAV output failure                     |
| `protocol_mismatch`       | Protocol version mismatch              |
| `worker_unavailable`      | Worker not running                     |
| `worker_crashed`          | Worker terminated unexpectedly         |
| `timeout`                 | Operation timed out                    |
| `unsupported_platform`    | Unsupported host platform              |
| `internal_error`          | Unexpected error                       |

Error codes are part of the public contract and must not be renamed casually.

# **10. Public 4D class specification**

## **10.1 Public class**

```
cs.Qwen3TTS
```

The component must expose one primary public class.

Internal classes must be prefixed with `_` or otherwise clearly marked private.

Recommended internal classes:

```
cs.Qwen3TTS
cs._Qwen3TTSWorker
cs._Qwen3TTSJob
cs._Qwen3TTSSettings
cs._Qwen3TTSCLI
cs._Qwen3TTSProtocol
```

The implementation must follow the actual 4D class syntax and conventions of the component template.

## **10.2 Constructor**

```
var $tts : cs.Qwen3TTS

$tts:=cs.Qwen3TTS.new({
    model: "Qwen/Qwen3-TTS-12Hz-1.7B-CustomVoice";
    mode: "custom";
    language: "auto";
    speaker: "vivian";
    device: "auto";
    precision: "auto";
    cacheFolder: Folder(fk user preferences folder).folder("Qwen3TTS");
    backend: "server";
    offline: False;
    timeout: 300
})
```

### **Constructor options**

| Property      | Type        | Default          |
| ------------- | ----------- | ---------------- |
| `model`       | String      | 0.6B CustomVoice |
| `tokenizer`   | String/Path | Auto             |
| `mode`        | String      | `custom`         |
| `language`    | String      | `auto`           |
| `speaker`     | String      | `vivian`         |
| `instruct`    | String      | Empty            |
| `device`      | String      | `auto`           |
| `precision`   | String      | `auto`           |
| `cacheFolder` | Folder      | OS default       |
| `backend`     | String      | `server`         |
| `offline`     | Boolean     | False            |
| `threads`     | Integer     | 0                |
| `timeout`     | Integer     | 300              |
| `autoStart`   | Boolean     | True             |

The constructor must validate configuration and initialize the controller.

It should not necessarily load the model immediately.

Model loading should be lazy unless `autoStart` requires initialization.

## **10.3 Configuration methods**

All setters must validate inputs.

| Method                   | Contract                     |
| ------------------------ | ---------------------------- |
| `setModel(model)`        | Select model                 |
| `setTokenizer(path)`     | Override tokenizer directory |
| `setMode(mode)`          | Select synthesis mode        |
| `setLanguage(language)`  | Select language              |
| `setSpeaker(speaker)`    | Select preset voice          |
| `setInstruction(text)`   | Set voice/style instruction  |
| `setDevice(device)`      | Select execution device      |
| `setPrecision(value)`    | Select inference precision   |
| `setThreads(count)`      | Set CPU threads              |
| `setCacheFolder(folder)` | Set model cache              |
| `setOffline(flag)`       | Enable/disable network       |
| `setBackend(value)`      | Select server or CLI mode    |
| `setTimeout(seconds)`    | Set operation timeout        |

Setters must return a consistent result envelope.

Changing model configuration while a job is running must not silently alter that job's behavior.

The controller must either defer the configuration change or reject it with `worker_busy`.

## **10.4 Synthesis methods**

### `synthesize(text; file; options)`

Synchronous file synthesis.

```
var $result : Object
var $file : 4D.File

$file:=Folder(fk desktop folder).file("speech.wav")

$result:=$tts.synthesize(
    "Hello from Qwen3-TTS.";
    $file;
    {overwrite: True}
)
```

Returns a completed result envelope.

### `synthesizeAsync(text; file; options)`

Starts synthesis asynchronously.

```
var $job : Object

$job:=$tts.synthesizeAsync(
    "This is an asynchronous synthesis request.";
    Folder(fk desktop folder).file("speech.wav");
    {}
)
```

Returns a job handle immediately.

### `speak(text; options)`

Starts audio playback.

```
var $job : Object

$job:=$tts.speak(
    "Hello. This speech is generated locally.";
    {device: "default"}
)
```

### `speakAndRecord(text; file; options)`

Simultaneous playback and recording.

```
var $job : Object

$job:=$tts.speakAndRecord(
    "The same audio is being played and recorded.";
    Folder(fk desktop folder).file("recording.wav");
    {device: "default"}
)
```

### `designVoice(text; description; file; options)`

Convenience method for VoiceDesign.

```
var $job : Object

$job:=$tts.designVoice(
    "Welcome to the demonstration.";
    "A warm, expressive female voice with a gentle British accent.";
    Folder(fk desktop folder).file("designed.wav");
    {}
)
```

Requires the 1.7B VoiceDesign model.

### `cloneVoice(text; reference; file; options)`

Convenience method for voice cloning.

```
var $job : Object

$job:=$tts.cloneVoice(
    "Hello from the cloned voice.";
    {
        file: File("/absolute/path/reference.wav");
        transcript: "The transcript of the reference recording.";
        xVectorOnly: False
    };
    Folder(fk desktop folder).file("cloned.wav");
    {}
)
```

Requires a Base model.

### `play(file; options)`

Optional utility to play an existing supported audio file.

This is separate from synthesis and must not be used as the primary implementation of streaming speech.

## **10.5 Job API**

A job returned by asynchronous operations must expose:

| Method/property        | Contract                     |
| ---------------------- | ---------------------------- |
| `id`                   | Unique job ID                |
| `status()`             | Current state                |
| `wait(timeout)`        | Wait for completion          |
| `cancel()`             | Request cancellation         |
| `stop()`               | Alias for cancel             |
| `isFinished()`         | Boolean                      |
| `result()`             | Final result envelope        |
| `error()`              | Error object or null         |
| `onProgress(callback)` | Register progress callback   |
| `onComplete(callback)` | Register completion callback |
| `onError(callback)`    | Register error callback      |

The public job object must not expose the underlying `SystemWorker`.

## **10.6 Job state machine**

```
CREATED
   |
   v
QUEUED
   |
   v
LOADING_MODEL
   |
   v
READY
   |
   v
SYNTHESIZING
   |
   +---------> STREAMING
   |               |
   |               v
   +----------> PLAYING
                   |
                   v
               COMPLETED

Any active state:
   |
   +-----> CANCELLING -----> CANCELLED
   |
   +-----> FAILED
```

`READY` may be skipped when the model is already loaded.

`STREAMING` and `PLAYING` are descriptive states. They must not imply that the model has finished generating.

Terminal states:

```
COMPLETED
CANCELLED
FAILED
```

A terminal job cannot return to an active state.

## **10.7 Model and voice discovery**

Required methods:

```
$tts.listModels()
$tts.listVoices()
$tts.listLanguages()
$tts.listDevices()
$tts.getModelInfo()
$tts.isModelCached(model)
$tts.downloadModel(model; options)
$tts.clearModelCache(model)
```

`clearModelCache` must be an explicit destructive operation.

It must not remove files outside the component's cache directory.

## **10.8 Lifecycle methods**

Required methods:

```
$tts.start()
$tts.stop()
$tts.terminate()
$tts.status()
$tts.isRunning()
$tts.version()
$tts.doctor()
```

`terminate()` must:

1. Reject new jobs.
2. Cancel or finish active jobs according to the documented shutdown policy.
3. Send the worker shutdown request.
4. Wait for process termination.
5. Close audio IPC.
6. Release temporary files.
7. Clear internal process references.

It must be safe to call more than once.

# **11. Detailed method contracts**

The following contracts define expected argument and return behavior.

## **11.1&#x20;**`synthesize`

Signature:

```
synthesize(text: Text; file: 4D.File; options: Object) -> Object
```

Options:

| Key                 | Type    | Default          |
| ------------------- | ------- | ---------------- |
| `overwrite`         | Boolean | False            |
| `language`          | String  | Instance setting |
| `mode`              | String  | Instance setting |
| `speaker`           | String  | Instance setting |
| `instruct`          | String  | Instance setting |
| `seed`              | Integer | 42               |
| `temperature`       | Number  | 0.7              |
| `topK`              | Integer | 50               |
| `topP`              | Number  | 0.9              |
| `repetitionPenalty` | Number  | 1.05             |
| `frames`            | Integer | 2048             |

Returns:

```
{
  "ok": true,
  "value": {
    "file": "/absolute/path/speech.wav",
    "duration": 3.4,
    "sampleRate": 24000,
    "channels": 1,
    "encoding": "pcm_s16le",
    "jobID": "job-001"
  },
  "error": null
}
```

## **11.2&#x20;**`synthesizeAsync`

Signature:

```
synthesizeAsync(
    text: Text;
    file: 4D.File;
    options: Object
) -> cs._Qwen3TTSJob
```

Must return before synthesis completes.

## **11.3&#x20;**`speak`

Signature:

```
speak(text: Text; options: Object) -> cs._Qwen3TTSJob
```

Options:

| Key        | Type    | Default          |
| ---------- | ------- | ---------------- |
| `device`   | String  | `default`        |
| `language` | String  | Instance setting |
| `stream`   | Boolean | True             |
| `wait`     | Boolean | False            |

The default is asynchronous playback.

## **11.4&#x20;**`speakAndRecord`

Signature:

```
speakAndRecord(
    text: Text;
    file: 4D.File;
    options: Object
) -> cs._Qwen3TTSJob
```

The method must use one generation stream and distribute it to both destinations.

## **11.5&#x20;**`designVoice`

Signature:

```
designVoice(
    text: Text;
    description: Text;
    file: 4D.File;
    options: Object
) -> cs._Qwen3TTSJob
```

Must enforce VoiceDesign compatibility.

## **11.6&#x20;**`cloneVoice`

Signature:

```
cloneVoice(
    text: Text;
    reference: Object;
    file: 4D.File;
    options: Object
) -> cs._Qwen3TTSJob
```

Reference object:

```
{
  "file": "/absolute/path/reference.wav",
  "transcript": "Reference recording transcript.",
  "xVectorOnly": false
}
```

Must enforce Base model compatibility.

## **11.7 Result envelope**

All synchronous methods must use:

```
{
  "ok": true,
  "value": {},
  "error": null
}
```

Failure:

```
{
  "ok": false,
  "value": null,
  "error": {
    "code": "generation_failed",
    "message": "Speech generation failed.",
    "details": {}
  }
}
```

Do not return inconsistent result structures across methods.

# **12. Internal 4D class architecture**

## **12.1&#x20;**`cs._Qwen3TTSCLI`

Responsibilities:

- Resolve executable path.
- Construct argument arrays.
- Launch one-shot commands.
- Capture stdout and stderr separately.
- Validate executable availability.
- Return process exit information.

Required private methods:

```
resolveExecutable() -> 4D.File
buildArguments(operation; options) -> Collection
execute(operation; options) -> Object
getExitCode() -> Integer
```

Never concatenate user-provided text into a shell command.

Use the argument-array facility of `4D.SystemWorker`.

## **12.2&#x20;**`cs._Qwen3TTSWorker`

Responsibilities:

- Launch persistent server.
- Maintain worker lifecycle.
- Send JSONL requests.
- Parse JSONL events.
- Manage binary audio IPC.
- Detect unexpected process termination.
- Restart the worker when appropriate.

Required methods:

```
start(options) -> Object
send(request) -> Object
readEvents() -> Object
ping() -> Boolean
isRunning() -> Boolean
shutdown() -> Object
restart() -> Object
```

Worker startup must verify the protocol version before accepting synthesis requests.

## **12.3&#x20;**`cs._Qwen3TTSJob`

Responsibilities:

- Represent an individual synthesis job.
- Maintain state.
- Receive events.
- Track progress.
- Support cancellation.
- Store final result and errors.

Required methods:

```
initialize(request) -> Object
status() -> Text
wait(timeout) -> Object
cancel() -> Object
result() -> Object
isFinished() -> Boolean
```

## **12.4&#x20;**`cs._Qwen3TTSSettings`

Responsibilities:

- Maintain default settings.
- Validate model/mode compatibility.
- Normalize language and speaker identifiers.
- Resolve cache directories.
- Validate numeric parameters.
- Produce normalized request objects.

Configuration changes must not mutate already-submitted jobs.

# **13. Rust project structure**

Recommended repository structure:

```
qwen3-tts-4d/
│
├── Project/
│   └── Sources/
│       ├── Classes/
│       │   ├── Qwen3TTS.4dm
│       │   ├── _Qwen3TTSCLI.4dm
│       │   ├── _Qwen3TTSWorker.4dm
│       │   ├── _Qwen3TTSJob.4dm
│       │   ├── _Qwen3TTSSettings.4dm
│       │   └── _Qwen3TTSProtocol.4dm
│       │
│       ├── Methods/
│       │   └── TEST_Qwen3TTS.4dm
│       │
│       └── Resources/
│           ├── bin/
│           │   ├── macOS/
│           │   │   └── qwen3-tts-4d
│           │   └── Windows/
│           │       └── qwen3-tts-4d.exe
│           │
│           └── licenses/
│
├── rust/
│   ├── Cargo.toml
│   ├── Cargo.lock
│   │
│   └── src/
│       ├── main.rs
│       │
│       ├── cli/
│       │   ├── mod.rs
│       │   ├── arguments.rs
│       │   └── commands.rs
│       │
│       ├── engine/
│       │   ├── mod.rs
│       │   ├── traits.rs
│       │   ├── qwen.rs
│       │   ├── model.rs
│       │   ├── generation.rs
│       │   └── voice.rs
│       │
│       ├── model/
│       │   ├── mod.rs
│       │   ├── registry.rs
│       │   ├── downloader.rs
│       │   ├── validation.rs
│       │   └── tokenizer.rs
│       │
│       ├── audio/
│       │   ├── mod.rs
│       │   ├── buffer.rs
│       │   ├── streaming.rs
│       │   ├── distributor.rs
│       │   ├── playback.rs
│       │   ├── resampler.rs
│       │   └── wav.rs
│       │
│       ├── protocol/
│       │   ├── mod.rs
│       │   ├── request.rs
│       │   ├── response.rs
│       │   ├── events.rs
│       │   └── jsonl.rs
│       │
│       ├── ipc/
│       │   ├── mod.rs
│       │   ├── server.rs
│       │   ├── client.rs
│       │   └── pcm.rs
│       │
│       ├── jobs/
│       │   ├── mod.rs
│       │   ├── manager.rs
│       │   ├── state.rs
│       │   └── cancellation.rs
│       │
│       ├── server/
│       │   ├── mod.rs
│       │   └── worker.rs
│       │
│       └── error.rs
│
├── Documentation/
│   ├── Architecture.md
│   ├── CLI.md
│   ├── Protocol.md
│   ├── Models.md
│   ├── Classes/
│   │   └── Qwen3TTS.md
│   ├── Installation.md
│   └── Troubleshooting.md
│
├── tests/
│   ├── cli/
│   ├── protocol/
│   ├── models/
│   ├── audio/
│   └── integration/
│
├── .github/
│   └── workflows/
│       ├── ci.yml
│       ├── build.yml
│       └── release.yml
│
├── README.md
├── LICENSE
└── template.json
```

Follow the existing `miyako/4d-component-template` conventions for the actual 4D project structure, build scripts, naming and packaging.

The proposed structure is logical organization, not a requirement to duplicate directories already supplied by the template.

# **14. Model management and caching**

## **14.1 Cache structure**

Use a component-specific cache.

Suggested layout:

```
Qwen3TTS/
│
├── models/
│   ├── Qwen3-TTS-12Hz-0.6B-Base/
│   ├── Qwen3-TTS-12Hz-1.7B-Base/
│   ├── Qwen3-TTS-12Hz-0.6B-CustomVoice/
│   ├── Qwen3-TTS-12Hz-1.7B-CustomVoice/
│   ├── Qwen3-TTS-12Hz-1.7B-VoiceDesign/
│   └── Qwen3-TTS-Tokenizer-12Hz/
│
├── prompts/
│
├── temporary/
│
└── metadata/
    └── models.json
```

## **14.2 Download requirements**

The downloader must:

- Support Hugging Face identifiers.
- Support local model directories.
- Display download progress.
- Verify downloaded files.
- Support interrupted-download recovery where the hub client permits it.
- Avoid duplicate downloads.
- Support offline mode.
- Validate tokenizer/model compatibility.
- Record the resolved model revision.

Never silently replace a model revision.

## **14.3 Model inventory**

`models.json` should contain:

```
{
  "schema_version": 1,
  "models": [
    {
      "id": "Qwen/Qwen3-TTS-12Hz-1.7B-CustomVoice",
      "revision": "resolved-commit-hash",
      "local_path": "models/Qwen3-TTS-12Hz-1.7B-CustomVoice",
      "variant": "custom_voice",
      "parameters": "1.7B",
      "tokenizer": "Qwen/Qwen3-TTS-Tokenizer-12Hz",
      "verified": true
    }
  ]
}
```

This is component-owned metadata, not an upstream model manifest.

## **14.4 Model switching**

If a request selects a different model:

1. Check whether the requested model is already loaded.
2. If not, ensure no active inference operation is using the existing model.
3. Release the previous model.
4. Load and validate the new model.
5. Publish the model-loaded event.
6. Accept synthesis requests.

Do not attempt to hold every downloaded model in memory.

# **15. Platform and distribution requirements**

## **15.1 Initial targets**

| Platform | Architecture        | Backend     |
| -------- | ------------------- | ----------- |
| macOS    | Apple Silicon ARM64 | Metal / CPU |
| macOS    | Intel x86_64        | CPU         |
| Windows  | x86_64              | CUDA / CPU  |

Linux is a potential subsequent target.

## **15.2 macOS**

Build using the appropriate Candle features.

Recommended configurations:

```
Apple Silicon:
metal + accelerate

Intel:
cpu + accelerate
```

The universal binary must be tested on both architectures. Do not assume that enabling Metal on an ARM64 build automatically produces a valid Intel binary.

If universal packaging is not practical with the selected feature combination, ship architecture-specific executables and resolve them at runtime.

## **15.3 Windows**

Initial build target:

```
x86_64-pc-windows-msvc
```

Support:

- CPU execution.
- CUDA execution where the packaged runtime and hardware support it.
- Unicode file paths.
- Windows audio devices.
- Clean process termination.

The component must not require a globally installed Python environment.

## **15.4 Executable resolution**

Only load the executable bundled inside the component's Resources directory.

Never silently fall back to an arbitrary executable on `PATH`.

Unsupported architectures must return:

```
unsupported_platform
```

or:

```
unsupported_architecture
```

## **15.5 Installation behavior**

First use should:

1. Resolve the native executable.
2. Verify its version.
3. Create the cache directory.
4. Check model availability.
5. Download the requested model if permitted.
6. Verify the tokenizer.
7. Initialize the worker.
8. Return readiness information.

Model downloading must never happen unexpectedly when offline mode is enabled.

# **16. Security and reliability**

Requirements:

- Never execute shell fragments supplied by the caller.
- Never expose an unauthenticated network listener.
- Restrict IPC to local communication.
- Use unpredictable session tokens for network-based fallback IPC.
- Validate all file paths.
- Reject NUL characters.
- Prevent path traversal in cache operations.
- Do not log private reference audio contents.
- Do not log authentication tokens.
- Avoid placing credentials in process arguments.
- Use temporary directories with user-only permissions where supported.
- Ensure worker termination when the 4D host shuts down.
- Detect orphaned worker processes.
- Never delete caller-owned files during cleanup.

Reference audio may contain sensitive biometric information. The component should process it locally, avoid uploading it, and avoid retaining derived voice-prompt data unless explicitly requested.

Voice cloning must only be used with recordings the caller is authorized to use.

# **17. Testing strategy**

## **17.1 Rust unit tests**

Mandatory tests:

- Model identifier parsing.
- Model variant detection.
- Mode compatibility.
- Speaker validation.
- Language normalization.
- Sampling parameter validation.
- JSONL serialization.
- JSONL deserialization.
- Event sequence validation.
- Job state transitions.
- Cancellation.
- WAV header generation.
- PCM conversion.
- Resampling.
- Binary IPC framing.

## **17.2 CLI tests**

Test all commands:

```
version
doctor
models
models download
models inspect
voices
devices
synthesize
serve
status
cancel
```

Test:

- Missing arguments.
- Invalid arguments.
- Unknown models.
- Invalid mode combinations.
- Missing reference audio.
- Missing ICL transcript.
- Invalid output directories.
- Existing output files.
- Unicode text.
- Japanese text.
- Offline model availability.
- Unsupported execution devices.

## **17.3 Model integration tests**

At minimum, test one model from each conditioning family:

| Test           | Model            |
| -------------- | ---------------- |
| CustomVoice    | 0.6B CustomVoice |
| CustomVoice    | 1.7B CustomVoice |
| VoiceDesign    | 1.7B VoiceDesign |
| Clone ICL      | 0.6B Base        |
| Clone ICL      | 1.7B Base        |
| Clone X-vector | 0.6B Base        |

The remaining model combinations must also be covered in the release qualification suite.

Use a small set of fixed reference recordings with appropriate usage permissions.

## **17.4 Audio tests**

Verify:

- 24 kHz output.
- Mono channel count.
- PCM16 WAV validity.
- Correct duration.
- Non-empty samples.
- No clipping caused by conversion.
- Correct simultaneous playback and recording.
- Correct sample-rate conversion.
- Device disconnection handling.
- Cancellation behavior.
- Temporary-file cleanup.

## **17.5 4D integration tests**

Test:

1. Constructor defaults.
2. Configuration setters.
3. Model selection.
4. CustomVoice synthesis.
5. VoiceDesign synthesis.
6. VoiceClone synthesis.
7. Asynchronous jobs.
8. Job status.
9. Cancellation.
10. Worker restart.
11. Worker termination.
12. Error propagation.
13. Offline operation.
14. Simultaneous playback and recording.

The test database must not depend on interactive user input.

# **18. Performance and observability**

The component should measure:

| Metric                   | Description                             |
| ------------------------ | --------------------------------------- |
| `model_load_ms`          | Time spent loading a model              |
| `time_to_first_audio_ms` | Time from accepted request to first PCM |
| `generation_ms`          | Total generation time                   |
| `audio_duration_ms`      | Generated audio duration                |
| `real_time_factor`       | Generation time / audio duration        |
| `playback_underruns`     | Number of playback underruns            |
| `queue_wait_ms`          | Time waiting for the worker             |
| `peak_memory_bytes`      | Peak process memory when measurable     |

Do not impose arbitrary latency promises.

The upstream project documents streaming and reports different performance across model sizes and devices. The component must benchmark its actual packaged builds.

Performance tests should distinguish:

- Cold model loading.
- Warm model loading.
- Short utterances.
- Long utterances.
- Streaming synthesis.
- Non-streaming synthesis.

The worker must remain usable after an individual failed request.

# **19. Versioning and compatibility**

## **19.1 Version fields**

The executable must report:

```
{
  "executable": "qwen3-tts-4d",
  "version": "1.0.0",
  "protocol_version": 1,
  "backend": "qwen3-tts-rs",
  "backend_version": "pinned-version",
  "rust_version": "build-version",
  "supported_models": [
    "0.6B-Base",
    "1.7B-Base",
    "0.6B-CustomVoice",
    "1.7B-CustomVoice",
    "1.7B-VoiceDesign"
  ]
}
```

## **19.2 Compatibility rules**

- Protocol version changes only for breaking wire-contract changes.
- New optional JSON fields may be added within protocol version 1.
- Existing field meanings must never change.
- Unknown optional event types may be ignored.
- Unknown required request fields must produce a clear validation error.
- Public 4D method signatures must remain stable within a major component version.
- Backend upgrades must pass the complete regression suite.

# **20. Release acceptance criteria**

The implementation is ready for its first production release only when all the following conditions are met.

**Core functionality**

- Rust executable builds successfully.
- No Python runtime dependency.
- All five official model variants are supported.
- Shared 12Hz tokenizer is validated.
- All ten official languages are supported.
- All nine preset speakers are discoverable.
- CustomVoice works.
- VoiceDesign works.
- VoiceClone ICL works.
- VoiceClone X-vector-only works.

**CLI and protocol**

- Exact CLI arguments are implemented.
- All documented commands work.
- JSONL protocol version 1 is implemented.
- stdout contains only JSONL.
- stderr contains diagnostics.
- Binary PCM transport works.
- Job IDs and state transitions work.
- Cancellation works without killing the worker.

**Audio**

- WAV output is valid.
- Playback works.
- Simultaneous playback and recording work.
- Streaming begins before complete generation.
- Device selection works.
- Resampling works.
- Audio cleanup works.

**4D integration**

- `cs.Qwen3TTS` is implemented.
- Public methods follow the documented contracts.
- Asynchronous job management works.
- Worker lifecycle is reliable.
- Error envelopes are consistent.
- Model management works.
- Offline mode works.
- Component installation is self-contained.

**Distribution**

- macOS ARM64 package.
- macOS Intel package.
- Windows x64 package.
- Correct licensing notices.
- Reproducible Rust builds.
- CI tests pass.
- Release documentation is complete.

# **21. Recommended implementation sequence**

The project should be developed in the following order.

| Phase | Deliverable                         | Priority |
| ----- | ----------------------------------- | -------- |
| 1     | Rust CLI and backend adapter        | Critical |
| 2     | Model loading and validation        | Critical |
| 3     | All three synthesis modes           | Critical |
| 4     | One-shot WAV synthesis              | Critical |
| 5     | JSONL protocol                      | Critical |
| 6     | Persistent worker                   | Critical |
| 7     | Binary PCM streaming                | High     |
| 8     | CPAL playback                       | High     |
| 9     | Simultaneous playback and recording | High     |
| 10    | Cancellation and job management     | High     |
| 11    | 4D public class                     | Critical |
| 12    | Model downloader and cache          | High     |
| 13    | Cross-platform packaging            | High     |
| 14    | Integration and regression tests    | Critical |

Do not begin by implementing all the 4D methods.

First establish a reliable Rust executable and test its model, audio and protocol contracts independently. The 4D layer should then be a relatively thin orchestration layer.

# **22. Final architectural decisions**

The following decisions are normative for the first release.

| Decision                | Selected approach                  |
| ----------------------- | ---------------------------------- |
| Component type          | CLI-backed 4D component            |
| Public class            | `cs.Qwen3TTS`                      |
| Executable              | `qwen3-tts-4d`                     |
| Primary backend         | TrevorS/qwen3-tts-rs               |
| Inference framework     | Candle                             |
| Implementation language | Rust                               |
| Model family            | Official Qwen3-TTS 12Hz            |
| Model variants          | All five released synthesis models |
| Tokenizer               | Qwen3-TTS-Tokenizer-12Hz           |
| Default model           | 0.6B CustomVoice                   |
| Default speaker         | Vivian                             |
| Default mode            | CustomVoice                        |
| Default device          | Auto                               |
| Default precision       | Auto                               |
| Worker mode             | Persistent server                  |
| One-shot mode           | Supported                          |
| Control protocol        | JSONL v1                           |
| Audio transport         | Separate binary IPC                |
| Playback                | CPAL                               |
| WAV                     | Hound                              |
| Default audio           | 24 kHz mono PCM16                  |
| Playback and recording  | Shared PCM stream                  |
| Job concurrency         | One active synthesis per worker    |
| Model caching           | Component-specific                 |
| Offline operation       | Required                           |
| Python                  | Not required                       |

## **22.1 Important implementation boundary**

The upstream Qwen3-TTS Rust library is the inference engine, not the component architecture.

The component owns:

- The public CLI.
- The JSONL protocol.
- The persistent worker.
- Process lifecycle.
- Job scheduling.
- Cancellation.
- Audio-device management.
- Audio distribution.
- Model inventory.
- Model cache policy.
- 4D API.
- Packaging and installation.

The upstream crate owns:

- Qwen3-TTS model execution.
- Token generation.
- Voice conditioning.
- Audio-token decoding.
- Model-specific inference operations.

This separation is essential. It prevents the public component from becoming tightly coupled to the internal structure of a particular Rust inference implementation.

## **22.2 Primary references**

1. [Official Qwen3-TTS repository](https://github.com/QwenLM/Qwen3-TTS?utm_source=chatgpt.com) — model architecture, conditioning methods, language support and model inventory.
2. [Official Hugging Face model collection](https://huggingface.co/collections/Qwen/qwen3-tts?utm_source=chatgpt.com) — released checkpoints and tokenizer.
3. [TrevorS/qwen3-tts-rs](https://github.com/TrevorS/qwen3-tts-rs?utm_source=chatgpt.com) — primary Rust inference implementation and streaming API.
4. [second-state/qwen3_tts_rs](https://github.com/second-state/qwen3_tts_rs?utm_source=chatgpt.com) — alternative Rust implementation and server reference.
5. [danielclough/qwen3-tts-rs](https://github.com/danielclough/qwen3-tts-rs?utm_source=chatgpt.com) — alternative Candle implementation.
6. [Phonon DESIGN.md](https://github.com/miyako/Phonon/blob/main/DESIGN.md?utm_source=chatgpt.com) — CLI-backed 4D component design precedent.

**Implementation note:** The contracts in this document define the new component's behavior. They are not assertions that the same CLI commands, JSONL protocol or 4D methods already exist upstream. The developer must verify the pinned Rust crate's exact public API and adapt it through the specified backend layer. This is particularly important for streaming cancellation, model loading, tokenizer resolution and platform-specific acceleration.

The intended result is a reusable, self-contained Qwen3-TTS component whose public interface remains stable even if its underlying Rust inference engine changes.&#x20;