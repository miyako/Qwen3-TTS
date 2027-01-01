# TTS

`cs.Qwen3TTS.TTS.new({target : Text})` creates the text-to-speech API of the
component. The class delegates synthesis to the bundled `qwen3-tts` command line
tool, which runs as a separate process; this is a CLI-backed component, not a
native 4D plug-in. The namespace is configured independently of the
repository/component name. Within the component, the class is `cs.TTS`.

`target` may be omitted on macOS (universal). On Windows, explicitly pass
`"Windows-x64"`. `"macOS-universal"` is also accepted on macOS. Other target
values produce `unsupported_architecture`; no processor-name heuristic is used.

Every method is synchronous and returns the same envelope:

| Field | Meaning |
| --- | --- |
| `ok` | `True` for a successful protocol response |
| `stdout` | Raw standard output of the CLI (JSON for these commands) |
| `stderr` | Raw standard error; machine-readable errors arrive here as JSON |
| `exitCode` | Process exit status; absent when no process was started |
| `value` | Parsed protocol object on success |
| `error` | `{code, message, details}` on failure |

`value` always carries `protocol:1`. A response whose protocol is missing, not
numeric, not `1`, or whose payload is not a JSON object fails with
`invalid_protocol`; it is never partially accepted.

## Methods

| Method | Purpose |
| --- | --- |
| `version() : Object` | Component/CLI version, `{protocol:1,version:"21.0.1"}` |
| `models(cacheFolder : Text; installedOnly : Boolean) : Object` | The five known models with `installed`, `complete`, `bytes`, `missing` |
| `voices(cacheFolder : Text) : Object` | Nine preset speakers, ten languages, three modes |
| `devices(kind : Text; cacheFolder : Text) : Object` | Inference and audio devices; `kind` is `"all"`, `"inference"` or `"audio"` |
| `doctor(cacheFolder : Text; deep : Boolean) : Object` | Environment report; `deep` also loads the model and runs a short synthesis |
| `synthesize(options : Object) : Object` | Writes a WAV file from text |

An empty `cacheFolder` uses the platform default model directory
(`~/Library/Application Support/Qwen3TTS` on macOS,
`%APPDATA%\Qwen3TTS` on Windows). Pass an explicit folder to keep several model
sets side by side, or to prove that a model is absent.

## synthesize

`options` keys are optional unless marked required:

| Key | Type | Meaning |
| --- | --- | --- |
| `text` | Text | **Required.** Text to speak |
| `outputFile` | Text | **Required.** Destination `.wav` path |
| `language` | Text | **Required.** `Chinese`, `English`, `Japanese`, `Korean`, `German`, `French`, `Russian`, `Portuguese`, `Spanish`, `Italian` |
| `mode` | Text | `custom` (default), `design`, `clone` |
| `speaker` | Text | Preset speaker for `custom`, e.g. `Vivian`, `Serena`, `Ryan` |
| `instruct` | Text | Voice description for `design` mode |
| `refAudio`, `refText` | Text | Reference audio and its transcript for `clone` mode |
| `xVectorOnly` | Boolean | Use only the speaker embedding in `clone` mode |
| `model` | Text | Model id; default `0.6B-CustomVoice` |
| `cacheFolder` | Text | Model cache directory |
| `device` | Text | `auto` (default), `cpu`, `metal`, `cuda` |
| `deviceId` | Text | Output device name for `play` |
| `format` | Text | Container format; `wav` is the supported value |
| `sampleRate` | Number | 8000–192000; default is the model's native rate (24000) |
| `bitDepth` | Number | 16 or 24 |
| `channels` | Number | 1 or 2 |
| `frames` | Number | Limit the number of generated audio frames |
| `chunkFrames` | Number | Streaming chunk size |
| `seed` | Number | Sampling seed |
| `topK`, `temperature`, `topP`, `repetitionPenalty` | Number | Sampling controls |
| `duration` | Number | Target duration in seconds for `design` mode |
| `inferenceTimeout` | Number | Timeout forwarded to the CLI's own inference watchdog |
| `normalize` | Boolean | Peak-normalise the output; default `True` |
| `play` | Boolean | Play the result through the host audio device |
| `overwrite` | Boolean | Replace an existing output file |
| `textFolder` | Text | Folder for the temporary UTF-8 text file |
| `timeout` | Number | Process timeout in seconds, 1–3600, default `900` |

The text is written to a temporary UTF-8 file and passed as `--input`, so
arbitrary lengths, line breaks, quotes and non-ASCII text never reach the command
line unquoted. The file is deleted after the call.

On success `value` reports the completed job:

```json
{"protocol":1,"success":true,"command":"synthesize","jobID":"…",
 "model":"0.6B-CustomVoice","mode":"custom","language":"English",
 "speaker":"Vivian","path":"/tmp/speech.wav","duration":3.71,"samples":89040,
 "sampleRate":24000,"channels":1,"bitDepth":16,"nativeSampleRate":24000,
 "device":"metal","played":false,"normalized":true,"elapsedSeconds":2.4,
 "backendVersion":"…"}
```

Missing or wrongly typed options are rejected before any process starts and
report `invalid_argument` with `details.field` naming the offending key. They
carry no `exitCode`, because nothing ran.

## Errors

CLI failures keep `stdout`, `stderr` and `exitCode`, and adopt the CLI's
structured error, so `error.code` is the CLI's own SCREAMING_SNAKE code and
`error.message` names the offending value:

| Code | Exit | Meaning |
| --- | --- | --- |
| `MODEL_NOT_INSTALLED` | 4 | Run `qwen3-tts models download <id>`, or pass another `cacheFolder` |
| `MODEL_NOT_FOUND` | 4 | Unknown model id |
| `MODEL_CORRUPT` | 5 | Files present but unreadable or incomplete |
| `INVALID_ARGUMENT` | 2 | The CLI rejected a value, e.g. an unknown language |
| `DOWNLOAD_FAILED` | 6 | Model download interrupted |
| `SYNTHESIS_FAILED` | 7 | Inference failed |
| `AUDIO_INVALID` | 8 | Output audio could not be written |

Component-level failures use lowercase codes:
`missing_executable`, `unsupported_platform`, `unsupported_architecture`,
`invalid_argument`, `launch_failed`, `process_error`, `process_terminated`,
`invalid_protocol`. Prelaunch failures never invent an exit code.

## Example

```4d
var $tool : cs.Qwen3TTS.TTS
var $result : Object
var $target; $output : Text
$target:="macOS-universal"
If (Is Windows)
	$target:="Windows-x64"
End if
$output:=Folder(fk desktop folder).file("speech.wav").path
$tool:=cs.Qwen3TTS.TTS.new($target)
$result:=$tool.synthesize(New object("text"; "Hello from 4D."; \
	"language"; "English"; "speaker"; "Vivian"; "outputFile"; $output))
If ($result.ok)
	ALERT("Wrote "+String($result.value.duration; "0.00")+" s to "+$result.value.path)
Else
	ALERT($result.error.code+": "+$result.error.message)
End if
```

Check `doctor` first on a new machine: it reports the executable, the cache
folder, the available devices and whether the default model is installed.

## Worker mode

`synthesize` is synchronous: every call starts the bundled executable, and the
component waits at most the configured timeout. The executable also offers a
resident worker (`qwen3-tts serve`, plus `status` and `cancel`) for batch work
that should load the model once. That JSONL protocol is a CLI surface; the
class does not start, pool or reuse a worker, so no worker lifecycle leaks into
4D code.
`_cli`, `_run`, `_decode` and `_parseJson` are implementation details;
underscore names are not an access-control boundary in 4D.
