## **1. Inference backend assessment**

I examined all three Rust implementations rather than assuming that similarly named repositories provide equivalent functionality.

**1. TrevorS/qwen3-tts-rs**

My first choice

Pure Rust · Candle

- CPU, CUDA and Metal support.
- Streaming synthesis.
- CustomVoice, VoiceDesign and Base voice cloning.
- ICL and x-vector cloning.
- Hugging Face model downloads.
- Automatic model variant detection.
- A CLI already exists, but it is primarily a generation utility.

Important qualification: its own README describes the project as experimental rather than production-ready. It needs a pinned revision and independent validation before adoption.

[Source repository](https://github.com/TrevorS/qwen3-tts-rs?utm_source=chatgpt.com)

**2. danielclough/qwen3-tts-rs**

Alternative worth evaluating

Rust · Candle

- Complete Qwen3-TTS architecture implementation.
- ECAPA-TDNN speaker encoder.
- CustomVoice, VoiceDesign and VoiceClone.
- Batch generation and voice-prompt caching.
- Metal, CUDA, CPU acceleration options.
- Audio loading from files and URLs.

Its feature set is attractive, particularly the voice-prompt cache and batch support. However, it has a smaller development footprint and should be evaluated against TrevorS with the same test corpus.

[Source repository](https://github.com/danielclough/qwen3-tts-rs?utm_source=chatgpt.com)

**3. second-state/qwen3_tts_rs**

Alternative runtime

Rust · LibTorch / MLX options

- Rust inference implementation.
- Custom voice and voice cloning.
- OpenAI-compatible API server.
- Existing streaming API support.
- MLX backend option.
- Separate inference binaries.

This implementation is interesting if an existing API server or LibTorch integration is important. However, its runtime dependencies and deployment requirements make it less attractive as the first choice for a self-contained 4D component.

[Source repository](https://github.com/second-state/qwen3_tts_rs?utm_source=chatgpt.com)

The TrevorS implementation is the most natural starting point for a standalone Rust executable because it already provides a pure-Rust inference path, Apple Silicon Metal support, streaming and the three synthesis modes.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://github.com\&sz=32)

GitHub+2



**Proposed decision:** use TrevorS as the initial inference dependency, but isolate it behind an internal Rust adapter. This makes it possible to replace the inference implementation without changing the CLI protocol or 4D API.

Do not make the 4D component depend directly on upstream CLI argument conventions.

## **2. Model inventory and capabilities**

The component should recognize the five released model variants and the shared tokenizer.

| Model            | Intended operation                       |
| ---------------- | ---------------------------------------- |
| 0.6B Base        | Voice cloning                            |
| 1.7B Base        | Higher-quality voice cloning             |
| 0.6B CustomVoice | Preset speakers                          |
| 1.7B CustomVoice | Preset speakers with instruction control |
| 1.7B VoiceDesign | Natural-language voice creation          |

All use the Qwen3-TTS 12Hz tokenizer family.

[Qwen3-TTS: 500만 시간의 학습 데이터, 12Hz 초저지연 토크나이저로 완성한 오픈소스 Omni-Audio 모델 - 읽을거리&정보공유 - PyTorchKR](https://images.openai.com/static-rsc-4/JZfy_IEGO3NXoayPVTsSPUE--T1f46oxdJa--ii56qy5dZm8Ncbz5FJQH4rnJehqkWBXvX41733k3cSx5kjz1dj0h4wnt2FymX2_FNXXZV7RZQNR1FNA59u5auFZu2SjSe388Oagwwu_REGqFCTD55aKhdUbRADkouRa1e1mShI?purpose=inline)

[discuss.pytorch.kr](https://discuss.pytorch.kr/t/qwen3-tts-500-12hz-omni-audio/8817?utm_source=chatgpt.com)

The important distinction is that these are not simply different quality settings of one interchangeable model.

### **Synthesis modes**

**CustomVoice**

```
text + language + speaker + optional instruction
                       |
                  CustomVoice
                       |
                    audio
```

**VoiceDesign**

```
text + language + voice description
                       |
                  VoiceDesign
                       |
                    audio
```

**VoiceClone**

```
text + language + reference audio
                  + optional transcript
                       |
                     Base
                       |
                    audio
```

Voice cloning has two conditioning strategies:

- ICL: reference audio plus transcript. Preferred for quality.
- X-vector only: reference audio without transcript. Simpler, potentially lower quality.

The component must validate these combinations rather than silently substituting another synthesis mode.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://github.com\&sz=32)

GitHub+2



### **Languages**

The official family supports:

- Chinese
- English
- Japanese
- Korean
- German
- French
- Russian
- Portuguese
- Spanish
- Italian

The Rust backend's actual language coverage must be verified per pinned revision. Do not assume that every upstream language is necessarily implemented in every fork.

### **Built-in speakers**

The official CustomVoice catalog contains nine speakers:

`Vivian`, `Serena`, `Uncle_Fu`, `Dylan`, `Eric`, `Ryan`, `Aiden`, `Ono_Anna`, `Sohee`.

These should be discovered from the selected model/runtime wherever possible, not permanently hardcoded into the 4D class.

## **3. Proposed architecture**

Follow the Phonon design philosophy: a thin 4D component, a standalone Rust executable, persistent inference workers, and a stable JSONL protocol.

**4D host application**

Database methods and application logic

**cs.Qwen3TTS**

Public 4D class · Configuration · Jobs · Models · Voices

**\_WorkerController / \_Process**

4D.SystemWorker · JSONL · Process lifecycle

**qwen3-tts-4d**

Persistent Rust worker · Request dispatcher · Job scheduler

**Inference engine adapter**

TrevorS / Candle

CustomVoice

VoiceDesign

VoiceClone

12Hz tokenizer · Talker · CodePredictor · Audio decoder

**Audio distributor**

CPAL playback

**WAV writer**

24 kHz PCM

### **Important architectural decisions**

1. The Rust executable owns inference, audio playback, WAV encoding and streaming.
2. 4D never manipulates model tensors or inference internals.
3. Model loading is persistent, not repeated for every utterance.
4. Each synthesis request is a separately identifiable job.
5. Playback and recording consume the same PCM stream.
6. JSONL is used for control and lifecycle events, not continuous audio.
7. Binary PCM is transported through a separate channel.

I would use a dedicated localhost IPC channel with an ephemeral port and authentication token for binary audio, provided `4D.SystemWorker` cannot reliably expose the required binary pipes. Bind only to loopback.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://github.com\&sz=32)

GitHub+2



## **4. CLI specification**

Executable:

```
qwen3-tts-4d
```

The CLI should have two interfaces:

- Conventional subcommands for diagnostics, model management and one-shot synthesis.
- A persistent `serve` mode for 4D integration.

The latter is the important interface. It is a component-specific protocol, not merely a wrapper around the upstream CLI.

### **4.1 Command hierarchy**

```
qwen3-tts-4d
│
├── version
├── doctor
│
├── models
│   ├── list
│   ├── info
│   ├── download
│   ├── remove
│   └── verify
│
├── voices
│   └── list
│
├── devices
│   └── list
│
├── synthesize
│
├── serve
│
└── status
```

### **4.2 One-shot synthesis**

CustomVoice:

```
qwen3-tts-4d synthesize \
  --model Qwen/Qwen3-TTS-12Hz-1.7B-CustomVoice \
  --mode custom \
  --text "Hello from 4D." \
  --speaker Ryan \
  --language English \
  --output speech.wav
```

VoiceDesign:

```
qwen3-tts-4d synthesize \
  --model Qwen/Qwen3-TTS-12Hz-1.7B-VoiceDesign \
  --mode design \
  --text "Welcome to the future." \
  --instruct "A mature British male narrator, warm and articulate." \
  --language English \
  --output speech.wav
```

VoiceClone:

```
qwen3-tts-4d synthesize \
  --model Qwen/Qwen3-TTS-12Hz-1.7B-Base \
  --mode clone \
  --text "Hello, this is my cloned voice." \
  --ref-audio reference.wav \
  --ref-text "This is the reference recording." \
  --language English \
  --output speech.wav
```

X-vector cloning:

```
qwen3-tts-4d synthesize \
  --model Qwen/Qwen3-TTS-12Hz-0.6B-Base \
  --mode clone \
  --text "Hello there." \
  --ref-audio reference.wav \
  --x-vector-only \
  --output speech.wav
```

### **4.3 Common options**

| Option                 | Description                              |
| ---------------------- | ---------------------------------------- |
| `--model`              | Model ID or local directory              |
| `--mode`               | `custom`, `design`, `clone`              |
| `--text`               | Text to synthesize                       |
| `--language`           | Target language                          |
| `--speaker`            | Built-in speaker                         |
| `--instruct`           | Natural-language voice instruction       |
| `--ref-audio`          | Reference recording                      |
| `--ref-text`           | Reference transcript                     |
| `--x-vector-only`      | Speaker embedding-only cloning           |
| `--output`             | Output WAV                               |
| `--device`             | `auto`, `cpu`, `cuda`, `cuda:N`, `metal` |
| `--threads`            | CPU thread count                         |
| `--seed`               | Random seed                              |
| `--temperature`        | Sampling temperature                     |
| `--top-k`              | Top-k sampling                           |
| `--top-p`              | Nucleus sampling                         |
| `--repetition-penalty` | Repetition penalty                       |
| `--frames`             | Maximum generation frames                |
| `--offline`            | Disable network access                   |

Generation parameters should follow the actual pinned backend API. Do not expose parameters that the engine cannot implement.

In particular, `rate` should not be advertised as a native model parameter unless verified. It can be introduced later as an explicitly documented post-processing operation.

### **4.4 Audio output options**

```
--output-mode file
--output-mode device
--output-mode both
--device-id default
```

The three output modes have identical semantics to Phonon:

| Mode     | Behavior                                 |
| -------- | ---------------------------------------- |
| `file`   | Generate WAV only                        |
| `device` | Play audio                               |
| `both`   | Play and record the same generated audio |

Canonical audio representation:

- Sample rate: 24,000 Hz
- Channels: mono
- Internal format: float32 PCM
- WAV output: PCM16 by default

The Rust implementation should own resampling and WAV encoding.

## **5. Persistent worker protocol**

This is the most important part of the design.

Start the executable:

```
qwen3-tts-4d serve \
  --cache-dir /path/to/cache \
  --device auto \
  --threads 0 \
  --protocol 1
```

The process remains alive and accepts multiple requests.

### **Request protocol**

JSON Lines over stdin.

Example:

```
{
  "protocol": 1,
  "request_id": "req-001",
  "operation": "synthesize",
  "model": "Qwen/Qwen3-TTS-12Hz-1.7B-CustomVoice",
  "mode": "custom",
  "text": "Hello from 4D.",
  "language": "English",
  "speaker": "Ryan",
  "instruct": "Speak warmly.",
  "output": {
    "mode": "both",
    "file": "/tmp/speech.wav",
    "device": "default"
  }
}
```

A second request:

```
{
  "protocol": 1,
  "request_id": "req-002",
  "operation": "synthesize",
  "model": "Qwen/Qwen3-TTS-12Hz-1.7B-Base",
  "mode": "clone",
  "text": "This is a cloned voice.",
  "language": "English",
  "ref_audio": "/tmp/reference.wav",
  "ref_text": "This is my reference recording.",
  "output": {
    "mode": "file",
    "file": "/tmp/clone.wav"
  }
}
```

### **Worker events**

Stdout must contain only valid JSON objects, one per line.

Suggested events:

```
{"protocol":1,"event":"ready"}
{"protocol":1,"event":"accepted","job_id":"job-001"}
{"protocol":1,"event":"model_loading","job_id":"job-001"}
{"protocol":1,"event":"model_loaded","job_id":"job-001"}
{"protocol":1,"event":"synthesis_started","job_id":"job-001"}
{"protocol":1,"event":"first_audio","job_id":"job-001","elapsed_ms":450}
{"protocol":1,"event":"audio_progress","job_id":"job-001","audio_duration_ms":1200}
{"protocol":1,"event":"completed","job_id":"job-001","duration_ms":3400}
```

Errors:

```
{
  "protocol":1,
  "event":"failed",
  "job_id":"job-001",
  "error": {
    "code":"model_not_found",
    "message":"Model directory does not exist."
  }
}
```

Cancellation:

```
{
  "protocol":1,
  "operation":"cancel",
  "job_id":"job-001"
}
```

The worker should support:

- `synthesize`
- `cancel`
- `get_status`
- `list_models`
- `list_voices`
- `list_devices`
- `download_model`
- `shutdown`

For streaming audio, events should reference the binary transport and include sequence numbers, timestamps and audio format information. Do not base64-encode continuous PCM into JSONL.

## **6. Proposed 4D public API**

Namespace:

```
cs.Qwen3TTS
```

One public class, following the Phonon approach.

### **Constructor**

```
var $tts : cs.Qwen3TTS

$tts:=cs.Qwen3TTS.new({
    backend: "server";
    model: "Qwen/Qwen3-TTS-12Hz-1.7B-CustomVoice";
    mode: "custom";
    language: "English";
    speaker: "Ryan";
    device: "default";
    threads: 0;
    cacheFolder: Folder(fk user preferences folder).folder("Qwen3TTS");
    offline: False;
    timeout: 300
})
```

### **Configuration methods**

```
setModel(model)
setMode(mode)
setLanguage(language)
setSpeaker(speaker)
setInstruction(instruct)
setReferenceAudio(file; transcript)
setDevice(device)
setThreads(count)
setCacheFolder(folder)
setOffline(boolean)
setBackend("cli" | "server")
```

### **Synthesis methods**

| Method                                | Purpose                     | Return |
| ------------------------------------- | --------------------------- | ------ |
| `synthesize(text; file; options)`     | Synthesize WAV              | Object |
| `speak(text; options)`                | Asynchronous playback       | Job    |
| `speakToFile(text; file; options)`    | Asynchronous WAV generation | Job    |
| `speakAndRecord(text; file; options)` | Playback and recording      | Job    |
| `play(file; options)`                 | Play existing audio         | Job    |

Example:

```
var $job : Object

$job:=$tts.speak(
    "Welcome to the Qwen3 speech engine.";
    {
        mode: "custom";
        speaker: "Ryan";
        language: "English";
        instruct: "Speak with enthusiasm.";
        wait: False
    }
)
```

Voice design:

```
var $job : Object

$job:=$tts.speak(
    "This is a newly designed voice.";
    {
        mode: "design";
        instruct: "A calm, sophisticated Japanese female narrator.";
        language: "English"
    }
)
```

Voice cloning:

```
var $job : Object

$job:=$tts.speak(
    "This is a reproduction of the reference voice.";
    {
        mode: "clone";
        refAudio: $referenceFile;
        refText: "The transcript of the reference recording.";
        language: "English"
    }
)
```

### **Job API**

Every asynchronous operation returns a job handle.

```
$job.id
$job.status()
$job.wait(timeout)
$job.stop()
$job.cancel()
$job.isFinished()
$job.result()
```

States:

```
queued
initializing
loading_model
running
playing
completed
cancelled
failed
```

Status should include:

- Job ID
- State and stage
- Elapsed time
- First audio latency
- Generated audio duration
- Output file
- Device
- Error information

### **Discovery API**

```
listModels()
getModelInfo(model)
listVoices(options)
listLanguages()
listDevices()

downloadModel(model; options)
isModelCached(model)
clearModelCache(model)

version()
doctor()
getLastError()
terminate()
```

All public methods should use the same result envelope as Phonon.

## **7. Platform and deployment considerations**

**Recommended initial targets**

[Apple MacBook Pro Notebook 16.2 inch 16 GB 512... | Lyreco](https://images.openai.com/static-rsc-4/gQ_tzY-26rpAYISlOmXZjR06PYq7dn29uNxbVHgAC1Tkw5rWA6Rs7EhtWXoePpU0wnGDp8nU7rXZApCTlr-5A2ZzRCkvO4oj6axjOwj7JfK-Cuhz1yOE7O-J5tcBXC3_OD2MDMVMy0JUyPTa_36n22DhG8G0lMN_-7yGR6h512I?purpose=inline)

**macOS universal**

Priority 1

Apple Silicon Metal and Intel CPU. Separate builds combined where supported.

[Questions and Answers: MSI PRO DP180 Desktop Intel Core i5-13400F 16GB Memory 1TB SSD Black PDP18013TC054 - Best Buy](https://images.openai.com/static-rsc-4/FOeMtmoYryEaMbtRzfa8SKEwo5ehci_a3x1t7FBmlsqJqXxdCtoj251xWg_fjW9kmutcBcN5sFsHZxfbdhFMyo20mG7aC8N5zCTkWfJOzSBSK8nAnfBGAE7nkAdv0rODH8OSfw4DOm0exKMnNKkh9lAblKl8dgbKbrjHY2dlQlw?purpose=inline)

**Windows x64**

Priority 1

CPU first, then CUDA. Verify Candle backend and audio dependencies.

[NVIDIA DGX Spark Review: A GB10-Infused Mini AI Development Powerhouse - Page 2](https://images.openai.com/static-rsc-4/PmDjxPR_TfRm3_-7ZzfT-L0EpISV16HNNIB2pPBNcc9eB16kPxQzdluF55IqU25cxOqdCUnIOLmxJezjlN50f9TtGxS_RQAocyKPWwdl7fZBQwZVXHbRgTUAs1U1GGs1D3KyVSPjOQc_2YRCccVMIcVOI0nmIG7WCiPMdG6tUyY?purpose=inline)

**Linux x64**

Future extension

CUDA and CPU. Useful for headless inference and development.

I would keep the default component distribution free of model weights.

The five model variants and tokenizer can be downloaded separately, avoiding a very large component installation.

Recommended resource structure:

```
Resources/
  bin/
    macOS/
      qwen3-tts-4d
    Windows/
      qwen3-tts-4d.exe

  licenses/
    qwen3-tts-rs/
    qwen3-tts-models/

  models/
    (optional bundled models)
```

Use a user-writable cache outside the component installation directory.

The official model repositories use Apache 2.0 licensing, but the Rust implementation and all third-party dependencies have their own licenses that must be recorded separately.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://github.com\&sz=32)

GitHub+2



## **8. Important implementation decisions**

I would explicitly include these requirements in the developer specification.

| Topic               | Decision                                         |
| ------------------- | ------------------------------------------------ |
| Inference           | TrevorS Candle implementation initially          |
| Backend abstraction | Mandatory                                        |
| Persistent worker   | Default                                          |
| One-shot CLI        | Supported                                        |
| Model loading       | Lazy and cached                                  |
| Audio playback      | CPAL                                             |
| WAV writing         | Rust                                             |
| Streaming           | Incremental audio delivery                       |
| Protocol            | Versioned JSONL                                  |
| Binary audio        | Separate IPC channel                             |
| 4D integration      | SystemWorker                                     |
| Model distribution  | Download separately                              |
| Error handling      | Stable machine-readable codes                    |
| Cancellation        | Per-job cancellation                             |
| Concurrency         | One active generation per model worker initially |

### **A few things I would not implement in v1**

- SSML.
- Phoneme-level editing.
- A proprietary voice editor.
- Voice training or fine-tuning.
- Audio effects processing.
- Automatic speech recognition.
- Multiple simultaneous playback mixing.

These would unnecessarily expand the scope.

One feature I would retain in the architecture, however, is **voice prompt caching**. Reusing a reference voice prompt across multiple synthesis requests is particularly valuable for applications generating many utterances with the same cloned voice.

## **9. Proposed project structure**

```
qwen3-tts-4d/
│
├── Project/
│   ├── Sources/
│   │   ├── Classes/
│   │   │   ├── Qwen3TTS.4dm
│   │   │   ├── _CLI.4dm
│   │   │   ├── _Process.4dm
│   │   │   ├── _WorkerController.4dm
│   │   │   ├── _Job.4dm
│   │   │   └── _Settings.4dm
│   │   └── Methods/
│   │       ├── TEST_Qwen3TTS.4dm
│   │       └── _CaptureError.4dm
│   │
│   └── Resources/
│       ├── bin/
│       ├── licenses/
│       └── logo.png
│
├── rust/
│   ├── Cargo.toml
│   ├── Cargo.lock
│   └── src/
│       ├── main.rs
│       ├── cli/
│       ├── protocol/
│       ├── engine/
│       │   ├── mod.rs
│       │   ├── backend.rs
│       │   └── trevors.rs
│       ├── model/
│       ├── voice/
│       ├── audio/
│       ├── playback/
│       ├── jobs/
│       └── server/
│
├── Documentation/
│   ├── Classes/
│   │   └── Qwen3TTS.md
│   ├── Architecture.md
│   ├── CLI.md
│   ├── Protocol.md
│   ├── Models.md
│   ├── Troubleshooting.md
│   └── Licensing.md
│
├── tests/
│   ├── cli/
│   ├── protocol/
│   ├── audio/
│   └── host/
│
├── .github/
├── template.json
├── README.md
└── LICENSE
```

## **10. Reference material**

These are the primary implementation references.

| Reference                                                                                           | Purpose                                 |
| --------------------------------------------------------------------------------------------------- | --------------------------------------- |
| [Phonon DESIGN.md](https://github.com/miyako/Phonon/blob/main/DESIGN.md?utm_source=chatgpt.com)     | Component architecture and CLI contract |
| [Qwen3-TTS](https://github.com/QwenLM/Qwen3-TTS?utm_source=chatgpt.com)                             | Official model implementation           |
| [Hugging Face collection](https://huggingface.co/collections/Qwen/qwen3-tts?utm_source=chatgpt.com) | Model inventory                         |
| [TrevorS Rust implementation](https://github.com/TrevorS/qwen3-tts-rs?utm_source=chatgpt.com)       | Preferred inference backend             |
| [Daniel Clough implementation](https://github.com/danielclough/qwen3-tts-rs?utm_source=chatgpt.com) | Alternative backend                     |
| [Second State implementation](https://github.com/second-state/qwen3_tts_rs?utm_source=chatgpt.com)  | Alternative runtime                     |

## **My final recommendation**

I would preserve Phonon's public API philosophy almost entirely, but make three deliberate improvements:

1. **Explicit synthesis modes:** CustomVoice, VoiceDesign and VoiceClone should be first-class concepts, not incidental combinations of options.
2. **Voice prompt management:** Add reusable voice-cloning prompts and caching as a first-class capability.
3. **Streaming-first architecture:** Do not build a file-oriented CLI and subsequently attempt to retrofit streaming.

The biggest technical risk is not the 4D interface. It is validating the chosen Rust backend's actual streaming, cancellation, platform compatibility and model-loading behavior.

I would make those four items acceptance criteria before committing to the implementation.

The result should be a reusable local TTS engine for 4D, not simply a command that generates WAV files.