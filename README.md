# Qwen3-TTS

## Approved 4D component migration

- The root `Info.plist` is authoritative at `21.0.0`; its `CFBundleShortVersionString` and `CFBundleVersion` must match `template.json` and `package.json`.
- Release archives use `<name>.4dbase/Contents/`, including `Contents/Info.plist`, `Contents/Resources/`, `Contents/Libraries/`, and `Contents/<name>.4DZ`. Source component folders retain their original project layout.
- **Build** is the only release dispatch. Its `mode` input defaults to `patch`; the integrated bump job reads the plist, commits and pushes synchronized source, and preflight/build/publication use the resulting SHA and prefix-free tag. `bump-version.yml` is retired. Earlier text describing a separate Bump workflow or an old package layout is superseded by this contract.


A real 4D component that turns text into speech **on your own machine**, using
[Qwen3-TTS](https://github.com/QwenLM/Qwen3-TTS) through a native command line
tool bundled inside the component. There is no plug-in to install, no API key
and no audio leaves the machine; only the optional model download uses the
network.

```4d
$tts:=cs.Qwen3TTS.TTS.new()
$result:=$tts.synthesize(New object("text"; "Hello from 4D."; \
	"language"; "English"; "speaker"; "Vivian"; "outputFile"; "speech.wav"))
```

## What you get

| | |
| --- | --- |
| Host API | `cs.Qwen3TTS.TTS` — `synthesize`, `voices`, `models`, `devices`, `doctor`, `version` |
| Voice modes | `custom` (nine preset speakers), `design` (describe a voice), `clone` (reference audio) |
| Languages | Chinese, English, Japanese, Korean, German, French, Russian, Portuguese, Spanish, Italian |
| Output | `.wav`, 8–192 kHz, 16/24-bit, mono or stereo |
| macOS | universal executable (Apple silicon + Intel), macOS 12+ |
| Windows | `x64` executable; select `Windows-x64` explicitly in the constructor |
| Model size | 0.6B (default, ~2.5 GB) or 1.7B (~4.5 GB), downloaded on demand |

Text-to-speech needs the model weights, which are **not** shipped in the
component ZIP. Install them once per machine (see [Models](#models)).

## Requirements and specifications

| Surface | Specification |
| --- | --- |
| 4D source | Project compatibilityVersion 2060; 4D 20.7 LTS tool4d used locally |
| Host installation | Dependency manager GitHub support: 20 R6 or later / compatible current LTS; confirm your release |
| macOS CLI | macOS 12+; universal x86_64 + arm64; Metal acceleration when available |
| Windows CLI | x64, hosted Windows Server 2022; explicitly select `Windows-x64` in the API |
| Windows ARM64 | No native CLI artifact or verified native 4D compiler target; x64 emulation is not a supported/tested promise |
| Rust | CI 1.99.1, edition 2021, `candle` inference |
| Python | 3.10+ locally, CI 3.12 |

`package.json` is name/version metadata, not a Node application.

## Install

These instructions install the **CLI-backed component and its bundled
executable**, not a native 4D plug-in. Component packaging and Dependency
manager installation do not install a plug-in in the host.

In the host's Dependency manager add **GitHub** dependency `miyako/Qwen3-TTS`
and choose the released tag/version. The asset must be exactly `Qwen3-TTS.zip`.
Alternatively declare it in the host's `Project/Sources/dependencies.json`:

```json
{
  "version": 2100,
  "dependencies": {
    "Qwen3-TTS": {"github": "miyako/Qwen3-TTS", "tag": "21.0.0"}
  }
}
```

Reload the host and build a toolbar button, menu item or `On Startup` method
around the class. Manual installation: unzip and copy `Qwen3-TTS.4dbase` into the
host's `Components/` folder.

## Models

The component asks the bundled tool whether a model is installed before it
synthesises anything. Check, then download:

```sh
# the CLI lives inside the installed component
"/path/to/host/Components/Qwen3-TTS.4dbase/Contents/Resources/bin/macOS/qwen3-tts" models list
"/path/to/host/Components/Qwen3-TTS.4dbase/Contents/Resources/bin/macOS/qwen3-tts" models download 0.6B-CustomVoice
```

On Windows the executable is `Resources\bin\Windows\qwen3-tts.exe`.

| Model | Use |
| --- | --- |
| `0.6B-CustomVoice` | **Default.** Preset speakers, 10 languages, fastest |
| `1.7B-CustomVoice` | Same modes, higher quality, slower |
| `0.6B-Base`, `1.7B-Base` | Voice cloning with reference audio |
| `1.7B-VoiceDesign` | Voice from a written description |

Weights go to `~/Library/Application Support/Qwen3TTS/models` on macOS and
`%APPDATA%\Qwen3TTS\models` on Windows. Pass `cacheFolder` (or `--cache-dir`
on the command line) to keep several sets side by side. Downloads are resumable;
interrupting one is safe. The models are licensed by their publisher — see
[Licensing and provenance](#licensing-and-provenance).

## Use from 4D

```4d
var $tts : cs.Qwen3TTS.TTS
var $result : Object
var $target : Text
$target:="macOS-universal"
If (Is Windows)
	$target:="Windows-x64"
End if
$tts:=cs.Qwen3TTS.TTS.new($target)

// What is installed, and what can this machine do?
$result:=$tts.doctor(""; False)
If ($result.ok)
	ALERT(JSON Stringify($result.value))
End if

$result:=$tts.synthesize(New object(\
	"text"; "4D now speaks. こんにちは。"; \
	"language"; "English"; \
	"speaker"; "Vivian"; \
	"outputFile"; Folder(fk desktop folder).file("speech.wav").path; \
	"overwrite"; True))
If ($result.ok)
	ALERT("Wrote "+$result.value.path)
Else
	ALERT($result.error.code+": "+$result.error.message)
End if
```

Pick a voice from `$tts.voices("")` (nine presets), describe one with
`"mode"; "design"` and `"instruct"; "a calm, low-pitched narrator"`, or clone
one with `"mode"; "clone"`, `"refAudio"` and `"refText"`.

Calls are synchronous: the calling process blocks until the audio is written.
`timeout` (seconds, default 900) bounds the process; synthesis of a paragraph
usually takes a few seconds on Apple silicon and longer on CPU. Run long jobs in
a worker if the host must stay responsive.

| Method | Purpose |
| --- | --- |
| `version() : Object` | protocol 1 and the component version |
| `models(cacheFolder : Text; installedOnly : Boolean) : Object` | The five models with `installed`, `bytes`, `missing` |
| `voices(cacheFolder : Text) : Object` | Speakers, languages and modes |
| `devices(kind : Text; cacheFolder : Text) : Object` | `"inference"` or `"audio"` devices |
| `doctor(cacheFolder : Text; deep : Boolean) : Object` | Environment report; `deep` also runs a test synthesis |
| `synthesize(options : Object) : Object` | Writes a WAV file from text |

The full option list, result schema and error table are in
[TTS](component/Qwen3-TTS/Documentation/Classes/TTS.md).

Success is `{ok:true, stdout, stderr, exitCode:0, value}`. Failure is
`{ok:false, error:{code, message{, details}}}` with `stdout`/`stderr`/`exitCode`
retained when a process ran. `MODEL_NOT_INSTALLED` means "download the model";
`invalid_argument` means the host passed a missing or wrongly typed option and
`error.details.field` names it. Missing executable, unsupported target, launch
failure, abnormal termination, nonzero CLI status and malformed protocol are all
explicit; nonempty stderr alone is not failure. There is no PATH fallback,
runtime download, unchecked chmod or global host error handler.

## Verify the installation

[examples/speech](examples/speech) is a headless host project that synthesises
one sentence with the installed component and writes a WAV file. It contains a
`Speak` startup method, its `dependencies.json` entry and nothing else, so it is
also the smallest useful template for your own button or startup method.

```sh
python3 scripts/demo_speech.py --root . \
  --tool4d /path/to/tool4d --keep ~/Desktop/qwen3-tts-demo.wav
```

The script stages a throw-away copy of the example plus the component, runs
`--startup-method=Speak`, then checks the report and the RIFF/WAVE header of the
generated audio. A successful run ends with `"success": true`, a byte count and
the measured `duration`. Run it after installing a model: `invalid_argument`
means the request is incomplete, and `MODEL_NOT_INSTALLED` means the model is
still missing.

## CLI

The component is a thin wrapper: everything is available from the command line
as well, which makes batch synthesis and CI checks easy.

| Invocation | Status / stdout / stderr |
| --- | --- |
| `qwen3-tts --version` | 0 / `{"protocol":1,"version":"21.0.0"}` + LF / empty |
| `qwen3-tts voices list --json` | 0 / speaker, language and mode catalog / empty |
| `qwen3-tts models list --json` | 0 / five models with `installed` / empty |
| `qwen3-tts synthesize --input script.txt --language English --output out.wav` | 0 / result JSON with `--json` / empty |
| Unknown model | 4 / empty / error JSON with `MODEL_NOT_FOUND` |
| Missing or uninstalled model | 4 / empty / error JSON with `MODEL_NOT_INSTALLED` |

UTF-8, exactly one JSON object per response, LF on both systems, protocol
version 1:

```json
{"protocol":1,"success":false,"error":{"code":"MODEL_NOT_INSTALLED","details":{},"message":"model '0.6B-CustomVoice' is not installed in …","recoverable":true}}
```

Results go to stdout, machine-readable errors to stderr. Exit status: `2`
invalid arguments, `4` model not installed/not found, `5` model corrupt, `6`
download failed, `7` synthesis failed, `8` audio output failed, `9` worker or
IPC failure, `13` unsupported operation, `14` timeout.

No shell is used. `4D.SystemWorker.new` takes **command-line Text**, not an argv
collection; each literal argument is quoted, and text is handed over as a
UTF-8 file so spaces, quotes, newlines and non-ASCII text are always data.

### Worker mode for long-running batches

The same executable can stay resident so a batch pays the model load once.
This is a CLI surface only: the 4D component is synchronous and always launches
one-shot commands, so nothing in `TTS` depends on a running worker.

```sh
qwen3-tts serve                      # JSONL control channel on stdin/stdout
qwen3-tts serve --socket /tmp/qwen3-tts.sock --device metal --max-queue 4 \
                --idle-timeout 900 --model 0.6B-CustomVoice
qwen3-tts status --json              # worker state recorded in the cache directory
qwen3-tts cancel JOB_ID --json       # idempotent, also for finished jobs
```

| Surface | Behaviour |
| --- | --- |
| Control channel | One JSON object per line, 1 MiB limit, `protocol:"qwen3-tts"`, `protocol_version:1`, fields `type`, `id`, `reply_to`, `timestamp`, `payload` |
| Messages | `hello`, `ping`, `synthesize`, `cancel`, `status`, `load_model`, `unload_model`, `list_models`, `inspect_model`, `list_voices`, `list_devices`, `shutdown` |
| Playback | `play` and `stop_playback` are recognised and answered `UNSUPPORTED_OPERATION`; ask for sound per request with `"playback": true` |
| Job states | `accepted`, `queued`, `loading_model`, `preparing_input`, `generating`, `decoding`, `encoding`, `playing`, `completed`, `cancelling`, `cancelled`, `failed` |
| Queue | `--max-queue` (default 8) answers `QUEUE_FULL` instead of growing without bound |
| `output.path` | Absolute output file; without it the WAV is written to the temporary directory and reported in `completed` |
| Exit status | `9` worker/IPC failure, `13` unsupported operation, plus the codes above |

`serve --socket` binds a local Unix-domain socket and records its path in
`<cache>/worker.json`, which is how `status` and `cancel` find it; a stale file
from a crashed worker is detected and the socket is removed on exit. That
transport is POSIX only, so on Windows `serve --socket`, `status` and `cancel`
all answer `UNSUPPORTED_OPERATION` (13) while `serve` over stdin/stdout keeps
working. The Windows path is compiled and hosted-CI tested for those error
codes, not exercised as a live socket session.

`DESIGN.md` §4.2 names the executable `qwen3-tts-4d`. This destination keeps
`qwen3-tts` deliberately: it is the binary name of the pinned crate and the
basename that `_CLI` already resolves inside `Resources/bin/`, and a second
name would only add a rename step for no contract benefit. Everything else —
protocol id, version fields, error codes — follows the design unchanged.

## Architecture

| Choice | Execution and installation |
| --- | --- |
| **CLI-backed component: this repository** | Host code calls component classes, which launch a bundled native CLI in a separate process through `4D.SystemWorker`. Install the component via the Dependency manager or `Components/`; its executable ships in `Resources/bin/`. |
| **Native 4D plug-in: separate architecture** | Native code integrates through the 4D plug-in SDK. Install the plug-in in the host using 4D's supported plug-in installation mechanism, not inside a component. |

Voice synthesis needs a sizeable inference runtime, so it belongs in the
standalone CLI process: the host stays free of native 4D SDK integration, and the
same binary is reusable from a shell. See the canonical
[architecture-selection rules](AGENTS.md#architecture-and-deployment-boundary).

```text
template.json                          release identity and feature registry
cli/                                   Rust implementation of qwen3-tts
component/Qwen3-TTS/
  Project/Qwen3-TTS.4DProject           real 4D anchor
  Project/Sources/Classes/
    _CLI.4dm                           generic resource resolver
    _Process.4dm                       generic quoting/execution/status adapter
    TTS.4dm                            the feature API
  Project/Sources/Methods/_CaptureError.4dm
  Documentation/Classes/*.md            class contracts
  Resources/logo.png + logo.svg         copied from assets/ by the build
  Resources/bin/macOS/qwen3-tts         assembled universal executable
  Resources/bin/Windows/qwen3-tts.exe   x64 executable
  Resources/licenses/                   redistribution notices
tooling/compiler/                       real Compile project driver
tests/host/                             namespaced host runtime fixture
tests/host/contract.json                feature/execution host assertion registry
tests/cli-contract.json                 native CLI smoke vectors
scripts/                                initialize/build/compile/package/test
```

The **component/project/catalog/package/release ZIP name MUST equal the repository
basename** for dependency-manager releases. Namespace is independent:
`settings.4DSettings` is XML with
`<general component_classStore_name="Qwen3TTS"/>`.
Host code uses `cs.Qwen3TTS.TTS`; internal code uses `cs.TTS`.
4D shares classes through the namespace: underscores are internal **by
convention**, not private access or an exported-class manifest.

Class docs:
[TTS](component/Qwen3-TTS/Documentation/Classes/TTS.md),
[_CLI](component/Qwen3-TTS/Documentation/Classes/_CLI.md),
[_Process](component/Qwen3-TTS/Documentation/Classes/_Process.md).
The actual compiler generates `Resources/en.lproj/syntaxEN.json`, preventing
stale completion metadata.

## Release versions and Dependency Manager tags

Use **prefix-free component versions and tags**: `0.1.0`, not `v0.1.0`.
The version in `template.json`/`package.json`, new release tag and signing proof
must agree exactly. Build publishes stable `X.Y.Z` tags; a GitHub release
display title cannot repair a prefixed or otherwise incompatible tag.
This component release rule is not a native 4D plug-in tag convention.

The official [Follow 4D version guide](https://blog.4d.com/follow-4d-version-a-smarter-way-to-manage-your-dependencies/)
describes a separate **host-version-aligned** rule: LTS tags `x.y.p` (e.g.
`20.2.3` for 4D 20.2) and R-release tags `xRy.p` (e.g. `20R3.2`).
An ordinary component release `0.1.0` does **not** imply Follow4D matching or
host compatibility; select an ordinary tag/version rule instead.
This SemVer pipeline does not implement R-release tag publication and rejects
`20R3.2`. Host-aligned distribution requires an explicit versioning/compatibility
contract, not just removing `v` or changing the release title.

Existing published `vX.Y.Z` tags/releases are left intact. The planner reads
legacy stable tags alongside prefix-free stable tags to avoid version
downgrades, but emits only prefix-free new tags for newly accepted builds.
There is no automatic aliasing, retagging or reuse of old acceptance/signing
proofs. Consumers pinned to old tags must be migrated explicitly. Upstream
Actions versions and historical external release links are unchanged.

## Maintainers: repository setup and workflows

Read [AGENTS.md](AGENTS.md) for the canonical implementation and acceptance
playbook before changing the CLI, the class API, host fixtures or workflows.
Before workflow changes, install the pinned development parser and validate the
enforced contract:

```sh
python3 -m pip install -r tooling/requirements-workflow.txt
python3 scripts/workflow_contract.py --root .
```

Keep exactly **Build**, **Bump version**, **CI**, plus the non-release Windows
signing canary: `build.yml`, `bump-version.yml`, `ci.yml` and
`windows-signing.yml`, selected by `workflow-contract.json`. Preserve immutable
Build provenance, nonpublishing CI and source-only Bump version; the names do not
imply automatic chaining. See the
[playbook comparison](AGENTS.md#workflow-adoption-and-reference-boundaries) and
[release entry points](AGENTS.md#release-entry-points-handoff-and-bounded-waiting).

An Apple release workflow needs the six repository Actions secret names below
**even when the current signing policy is unsigned**. After the workflow files
reach the default branch through authorized review, run:

```sh
python3 scripts/workflow_contract.py --root . --repository OWNER/REPOSITORY
```

This opt-in read-only check validates local semantics/checkout origin, the
canonical GitHub repository, exactly four active registered workflows,
default-branch workflow blob hashes matching local files and the six secret
names/timestamps. Missing/renamed/disabled/extra/stale workflows or missing
secret names produce failed JSON and exit 2; access errors fail explicitly.
Without `--repository`, validation stays offline, including in ordinary CI.
The live report separates `workflow_setup_ready` from `release_ready:false`;
names cannot prove credential validity, signing or runtime acceptance.

Use the [user-owned credential setup guide](AGENTS.md#user-owned-credential-setup-and-reuse)
and the bundled helper in your terminal, then repeat the name-only check. Agents
never read/upload credential values or execute Keychain/setup commands.

## Build, validate and release

For read-only JSON configuration/platform/tool inspection and local orchestration:

```sh
python3 scripts/doctor.py --root .
python3 scripts/doctor.py --root . --tool4d /path/to/tool4d
python3 scripts/accept_local.py --root . --repository OWNER/REPOSITORY \
  --tool4d /path/to/tool4d
```

Read the scripts' `--help` and [AGENTS.md](AGENTS.md) for prerequisites/stages.
`accept_local.py` invokes existing builds/assembly/source-host/compile/pack and
compiled-host checks, records `build/acceptance.json` and, when packing succeeds,
produces `dist/REPOSITORY.zip`. Optional `--cross` produces nonnative **Go-only**
artifacts; Rust/C++ cross mode is explicitly unsupported. Cross-building is not
native execution evidence. Report `not_run` separately from `passed`: even a
successful Apple Silicon compiled-host run is not full release readiness.
With `--cross` on Apple Silicon, Intel CLI vectors may also run through available
Rosetta, recorded separately from native execution. Report the actual local
toolchain (Go 1.25.1 observed), not the CI pin (Go 1.26.10).

For **Go on native macOS**, the explicit three-target artifact example is:

```sh
python3 scripts/accept_local.py --root . --repository OWNER/REPOSITORY \
  --tool4d /path/to/tool4d --cross
```

Without `--cross`, assembly still needs current artifacts and
`build-manifest.json` files for **all three targets**. For Rust/C++, restore
executables/manifests from same-commit native CI into `build/<target>/`; unsupported
cross mode is not a substitute. Manifests bind source/config/package inputs,
Git commit and binary hash; assembly rejects missing/stale/mixed artifacts.
Acceptance uses strict `passed` / `failed` / `not_run` statuses and separate
CLI build, native CLI test and Rosetta steps. Source/compiled host evidence is
preserved in `build/source-host-status.json` and `build/compiled-host-status.json`,
alongside `build/compile-status.json` and `build/acceptance.json`.
Successful local completion still reports `result:"partial"`,
`finished:true`, `release_ready:false`; failures save unfinished failed evidence.
macOS system-library checks do not inspect Windows native DLL/runtime dependencies.
The stable final pair is `dist/REPOSITORY.zip` and
`dist/REPOSITORY.acceptance.json` (ZIP SHA256, actual tool versions and embedded
host evidence). Copy both before disposing of a temporary worktree. The latest
attempt, including failures, remains in `build/acceptance.json`.

```sh
python3 -m unittest discover -s tests -v
python3 scripts/generate_icons.py --check
python3 scripts/build_cli.py --target macos-arm64
```

Use your native target: `macos-x64`, `macos-arm64`, `windows-x64`.
CI builds/tests only the selected language in native hosted jobs, uploads
same-commit binaries and combines macOS slices using `lipo`.
CI executable artifacts are **not compiled component releases**.
Architecture verification puts the file first and checks one architecture per
call (`lipo <universal-file> -verify_arch x86_64`, then `arm64`): macOS 27
`lipo` rejects several architectures after `-verify_arch`. Do not put the
filename after the architecture list or mix resources from different source
revisions.

### Real 4D tooling and configuration

[tool4d](https://developer.4d.com/docs/20/Admin/cli#tool4d) is the official **free
standalone headless tool** used by the reference component pipelines. This flow
does not require a license/serial secret. Full IDE, Server and merged applications
have separate vendor licensing. Never bundle tool4d into the MIT component.

Hosted configuration belongs in the **generated repository** under
**Settings → Secrets and variables → Actions → Variables → New repository variable**,
separate from the private secrets documented below. Template creation
does not inherit these variables. Only the hosted 4D opt-in is required; the
approved public compiler pin is already in `package.json.tool`.

| Variable | Value |
| --- | --- |
| `FOURD_ENABLED` | `true` to enable vendor tool download/use; mandatory for release |
| `TOOL4D_URL` | Optional paired override: `https://resources-download.4d.com/release/20.x/20.7/101905/mac/tool4d_arm64.tar.xz` (observed macOS ARM64 build) |
| `TOOL4D_SHA256` | Optional paired override: `40a5d177a4f73165f52abf6ec8000249d81411c41353ccf258cece8e74639261`; verify the approved archive hash out of band |

Supply URL/hash overrides together or neither; incomplete pairs fail.
GitHub automatically supplies `GITHUB_TOKEN`; only Bump version's source commit
and Build's publication jobs receive `contents: write`. Do not register it or a
personal token as another secret. Repository rules must permit the workflow bot's
non-force version commit to the explicitly selected branch; a protected-branch
rejection stops Bump version without bypassing those rules.
None of these variables or the automatic token enables signing.

Reference URL form:
`https://resources-download.4d.com/release/20.x/20.7/BUILD/mac/tool4d_arm64.tar.xz`.
`latest` is discovery-only/mutable and rejected by the downloader; checksum
mismatch fails. The fixed **20.7 build 101905** archive was downloaded and used
locally, SHA256
`40a5d177a4f73165f52abf6ec8000249d81411c41353ccf258cece8e74639261`.
The pin is public versioned metadata in `package.json.tool`, not a credential.
This archive is macOS ARM64 only, not a native Intel/Windows runtime.
Local download checks native host compatibility plus safe extraction:
The fixed vendor URL currently redirects to the official `builds2.4d.com`
CDN. Every redirect is checked before following: only the exact vendor hosts
over HTTPS/default TLS port, without URL credentials, are permitted. Expiring
CDN query parameters are transport details, not user-configurable compiler pins;
the archive must still match the approved SHA256 before extraction.

```sh
python3 scripts/ci_config.py download-tool4d
```

No URL/hash variables are needed for that default. A complete explicit CLI pair
overrides a complete environment-variable pair, which overrides the manifest.
For an approved alternate pin only:

```sh
python3 scripts/ci_config.py download-tool4d --root . \
  --url https://resources-download.4d.com/release/20.x/20.7/101905/mac/tool4d_arm64.tar.xz \
  --sha256 40a5d177a4f73165f52abf6ec8000249d81411c41353ccf258cece8e74639261
```

No imagined setup action or unpinned external compiler is used.

```sh
python3 scripts/test_4d.py --tool4d /path/to/tool4d
python3 scripts/compile_component.py --tool4d /path/to/tool4d
python3 scripts/package_component.py --repository OWNER/REPOSITORY \
  --tag 0.1.0 --unpack-test
python3 scripts/test_4d.py --tool4d /path/to/tool4d \
  --component build/release-test/REPOSITORY.4dbase
```

The driver runs real `Compile project` for `x86_64_generic` and
`arm64_macOS_lib`, requiring a **fresh successful JSON result**. Errors or absent
results fail even when tool4d exits zero. It cleans generated DerivedData before
recompile (stale compiled projects can otherwise be treated as sourceless).
Native Libraries and CompiledCode are required, not source-shaped substitutes.
The compile marker binds inputs with `input_sha256` and generated
DerivedData/Libraries with `output_sha256`, rejecting changed outputs at packaging.

Bump version synchronizes source version metadata in a separate source-only
commit. Build derives the stable version from synchronized source metadata at
the immutable dispatch `github.sha` on main and builds all CLI targets from that
exact full SHA. It never bumps the version or commits source. It compiles after
Resources assembly, packs `REPOSITORY.zip`,
and **loads the unpacked compiled package in a real 4D host before publishing**.
Uninitialized/misnamed projects, missing tool/binary/library, failed compile or
failed host test fail closed. Only after downloaded assets pass verification
does it create the prefix-free `<version>` tag and the GitHub release. Built-in `GITHUB_TOKEN`
performs the separately authorized source commit and final tag/release operations;
no personal token is needed.

```text
REPOSITORY.zip
  REPOSITORY.4dbase/
    REPOSITORY.4DZ                     standard ZIP: Project metadata + CompiledCode
    Libraries/lib4d-arm64.dylib        OUTSIDE .4DZ
    Resources/bin/macOS/CLI            universal, executable ZIP mode
    Resources/bin/Windows/CLI.exe      x64
    Resources/licenses/LICENSE        redistribution notice included
    Resources/logo.* + en.lproj/...
    Documentation/Classes/...
```

Packed `.4DZ` excludes `.4dm` Classes/Methods source. ZIP order/timestamps/modes
are deterministic; serviced native compiler outputs need not be bit-identical.
Explicit nested directory ZIP records are required: omitting them caused a real
tool4d compiled-component loader crash, despite producing a generally valid ZIP.
`Libraries/` here contains compiler-generated component support, not a private
4D plug-in backend. Bundling CLI dependencies does not authorize component-private
plug-in loading or replace host plug-in installation.

### Run workflows manually

After this workflow version is merged to the **default branch**, open
**Actions → CI → Run workflow** and choose a branch for validation.
Hosted 4D remains opt-in through `FOURD_ENABLED`; a CLI-only green run does not
prove compilation or host loading.
When `FOURD_ENABLED=true`, an initialized branch/PR/manual CI run also builds
the actual compiled component and tests its unpacked ZIP. Download
**Artifacts → compiled-component** from the completed run: it contains
`REPOSITORY.zip` and adjacent `REPOSITORY.acceptance.json`, retained for 30 days.
The evidence binds the ZIP SHA256/size, source revision, all three native build
manifests, actual tool4d identity and source/compiler/final compiled-host reports.
**component-acceptance-diagnostics** retains completed stages or failure details;
failed acceptance does not upload an accepted component. This inspection path
creates neither a tag nor a GitHub release and uses no Apple credentials.
Intel/Windows **4D**, installed-release downloads and signing remain separate
checks; hosted native CLI execution is not native 4D execution.

The same non-publishing stage can be invoked after restoring same-revision
native binaries and `build-manifest.json` files under `build/<target>/`:

```sh
python3 scripts/accept_hosted.py --root . --repository OWNER/REPOSITORY \
  --tool4d .tools/tool4d.app/Contents/MacOS/tool4d
```

It requires `execution:"passed"` in each verified native manifest, reassembles
resources, source-tests, compiles, packs and compiled-host-tests before saving
stable evidence. Cross-only manifests are not hosted native evidence.

There are three release workflows: nonpublishing **CI** (`ci.yml`) and two
manual release-facing actions, **Bump version** (`bump-version.yml`) and
**Build** (`build.yml`). They deliberately separate source version changes from
publication. A fourth, `windows-signing.yml` (**Windows signing canary**), is a
manual, non-release probe required by the central signing service for
enrollment; it never publishes and is inert until its guards match the
destination repository. Do not add a fifth workflow; the contract validator
rejects any other file.

Open **Actions → Windows signing canary → Run workflow** on `main` only after
replacing its four identity guards (`github.repository`, `github.repository_id`,
`github.repository_owner_id`, `github.ref`) and the CLI executable name with the
destination's own values. Until then every canary job is skipped by design, so
a template-derived repository cannot silently exercise the central signer.

Open **Actions → Bump version → Run workflow**, explicitly select the branch
to receive the commit, and choose **mode**: **patch** (default), **minor** or
**major**. Bump version is not main-only. `scripts/release_source.py bump`
validates immutable dispatch SHA, clean checkout and all current version
surfaces before writes. The selected branch's current remote HEAD must exactly
equal that dispatch SHA; if it moved, Bump fails rather than switching revisions.
It stages bounded surfaces, commits only synchronized source metadata and
non-force pushes only the selected dispatch branch. It creates no tags, builds,
releases or workflow dispatch and does not automatically start Build.
Its `next_version` call uses the greater of current authoritative source version
and the highest stable `X.Y.Z`/legacy `vX.Y.Z` history as its base (not tag dates;
prerelease and build-metadata tags are ignored). With no stable tag, it bumps
source alone: for `0.1.0`, patch gives `0.1.1`, minor `0.2.0`, major `1.0.0`.
Every successful Bump increments source; it never reuses an old retry candidate.
Malformed/inconsistent metadata or a proposed downgrade fails before committing.
The generic version helper updates package/template metadata, selected-language
version declarations, version contracts and current CLI/class documentation
without rewriting unrelated dependency or historical versions.

After that source version is on main, separately authorize
**Actions → Build → Run workflow** on **main**. It has no inputs: there is no version, tag, bump, mode or signing input.
Build checks out the immutable full `github.sha` selected at dispatch, not a
later branch HEAD, and derives stable prefix-free `X.Y.Z` from synchronized
source metadata. Before expensive reusable CI, `release_source.py` preflight
requires a main dispatch and checkout HEAD exactly equal to `github.sha`,
validates clean/exact source and all version surfaces using `bump_release.plan`
at that same version, requires source version to exceed stable published
`X.Y.Z`/legacy `vX.Y.Z` history, and checks tag/release collisions and main
ancestry. Preflight refreshes remote-tracking refs but mutates no source or release.
Main may advance afterward, but Build's
source SHA remains the dispatch SHA, never the newer main HEAD; that SHA must
remain in main's history. Build retains main-only publication and passes the same full SHA to
reusable CI, acceptance and every assembly/compiler/signing/publication checkout.
All existing package, compiler, runtime, provenance and signing checks remain
mandatory; source version derivation never substitutes for artifact acceptance.
CI runs on branch pushes, PRs and manual requests, not tag pushes; the bot's
`GITHUB_TOKEN` source-version commit does not trigger a recursive CI run. Build calls CI
explicitly and performs mandatory 4D acceptance separately, without duplicating
CI's optional compiled-package inspection.
Signing policy is read from that immutable dispatch SHA; there is no manual override.
Do not dispatch publication or create tags without approval. Merely opening
this PR does not make the new **Run workflow** button available in the default
template; the workflow file must first merge.

### Optional signing/notarization

**Unsigned is the default; signing is implemented and opt-in.**
`release-policy.json` has `schema:1` and an initially empty
`apple_notarized_versions` array. To require signing for a component release,
commit its exact intended version (without `v`) before running Build:

```json
{"schema":1,"apple_notarized_versions":["0.1.0"]}
```

The policy is independent of repository, namespace, CLI and selected language.
Initialization preserves it. A missing policy or an unlisted version is
unsigned; malformed policy fails closed. To sign every version without editing
the policy per release, set the list to exactly `["*"]` (it cannot be mixed with
versions). The policy gate accesses no
secrets and emits `apple_signing`; only its signed branch receives the
credentials below. Unsigned CI/local acceptance and unsigned publication do not consume
them, but complete workflow setup still requires all six names.
Registering credentials alone does not change the policy.

Follow the canonical [user-owned credential setup and reuse guide](AGENTS.md#user-owned-credential-setup-and-reuse)
before configuring signed releases. It includes the bundled
[user-run helper](scripts/set-release-secrets.sh), reuse of the existing macOS
login Keychain service, first-time setup/replacement and troubleshooting.
The helper uploads the six required secrets; the signing identity is read
from the imported certificate, so `CODESIGN_APPLE_ID` is optional. Agents never execute the helper
or read/set credential values. Secret setup does not authorize publication.

In the **newly generated repository**, register private credentials under
**Settings → Secrets and variables → Actions → Secrets → New repository secret**.
GitHub's **Use this template does not inherit secrets or repository variables**.
Never put credentials, exported certificates, private keys or account passwords
in source, `package.json`, workflow YAML, logs or a pull request.

| Repository Actions secret | Exact value/type |
| --- | --- |
| `APPLE_DEVELOPER_ID_CERTIFICATE` | Base64 encoding of an exported **Developer ID Application `.p12` containing the private key**, not just a public `.cer`, PEM certificate or its filename. Export the signing identity and private key together from Keychain Access. |
| `APPLE_DEVELOPER_ID_CERTIFICATE_PASSWORD` | The password chosen when exporting that `.p12`; not the Apple Account password or temporary keychain password. |
| `KEYCHAIN_PASSWORD` | An arbitrary strong, randomly generated password for the workflow's temporary keychain. It need not match any account password. |
| `NOTARYTOOL_APPLE_ID` | The Apple Account **email address** authorized to notarize for the Developer team. |
| `NOTARYTOOL_TEAM_ID` | The Apple Developer **Team ID** associated with the signing identity and notarization account. |
| `NOTARYTOOL_PASSWORD` | An Apple **app-specific password** generated for notarization; **not** the ordinary Apple Account login password. |
| `CODESIGN_APPLE_ID` | **Optional.** Not needed: the signing identity is read from the temporary keychain that holds the imported `.p12`, which must contain exactly one Developer ID Application identity whose team is `NOTARYTOOL_TEAM_ID`. If set, it pins that identity and the release fails when they differ. Value: the full identity, such as `Developer ID Application: Organization (TEAMID)`, or its SHA-1 fingerprint. **Not an email address.** |

Keep public build configuration separate under **Actions → Variables**:
`FOURD_ENABLED=true` is the intentional hosted 4D opt-in. The approved public
tool4d build and archive SHA256 are already pinned in `package.json.tool`;
`TOOL4D_URL` and `TOOL4D_SHA256` are **optional paired overrides**, not required
secrets. Supply both or neither; incomplete/invalid overrides fail.
GitHub supplies `GITHUB_TOKEN` automatically; only Bump version's source commit
and Build's publication jobs grant it `contents: write`. Do not register a
personal token for these workflows.

The implemented `scripts/sign_release.py` validates all credentials before
signing and requires the checkout to equal the resolved release SHA. It
reproduces the current unsigned ZIP from verified compilation inputs, then
signs an **isolated distribution copy** of the universal CLI and native Mach-O
Libraries with Developer ID, hardened runtime and timestamp verification.
It never edits the compiler marker or signs the original compiler outputs.
The helper signs a DMG, requires notarization JSON **Accepted**, staples and
validates that DMG, mounts the final container and repacks the dependency-manager
ZIP from its actual contents. Temporary keychain, certificate and owned mounts
are cleaned on success or failure. Windows Authenticode signing is available
for the bundled Windows CLI through the centrally controlled reusable workflow
`miyako/4d-windows-signing/.github/workflows/sign-windows.yml` pinned at
`49913ef2a87d436369b3e08f4f840e7ae0c37db9`. It signs only the Windows `.exe`
inside the component; this template does not ship a `.4DX` plug-in. The
`release-policy.json` `windows_authenticode_versions` list defaults to empty
(unsigned); opting in requires central repository/workflow authorization first.
Enrollment in `miyako/4d-windows-signing` is a prerequisite: the service's
enrollment automation expects the destination's `.github/workflows/windows-signing.yml`
canary, this repository's release caller pinned at the commit above, and
`template.json` marked initialized with a matching `cli`. A component that is
not enrolled must leave the policy list empty; Build then keeps the tested
unsigned `.exe` and skips `windows_sign` entirely.
The shared central policy currently authorizes Shadow only, so this template is
not enrolled and must remain unsigned until explicitly added to that policy.
No per-repository Azure credentials are used.

The Windows path stages only `build/windows-x64/<cli>.exe` from the tested
unsigned artifact and exposes its run-scoped `artifact-id`/`artifact-digest`.
`download-artifact` with `path:` and no `name:` nests the payload under
`<path>/<artifact-name>/`, so the central output is flattened explicitly with
`merge-multiple: true`; the verifier requires exactly `evidence.json`,
`original/<cli>.exe` and `signed/<cli>.exe`, and rejects extra entries and
symlinks. Re-publishing an already published version requires deleting that
release and tag first, because `release_assets.py publish` uses
`gh release create --verify-tag`.

The release stage source-tests, compiles, packages and tests the unsigned
component before signing, then unpacks the **final ZIP** and requires actual
compiled-host acceptance again. Both ZIP levels retain explicit nested
directories, executable modes, source stripping and external Libraries;
the `.4dbase` does not gain an application `Contents/` layout. The DMG is the
notarized/stapled container; bare executables and the ZIP itself are not stapled.
Signing timestamps/notarization are not bit-for-bit reproducibility promises.

Accepted release artifacts contain `REPOSITORY.zip`,
`REPOSITORY.acceptance.json`, and in signed mode `REPOSITORY.dmg` plus
`REPOSITORY-signing.json`; Windows-signing evidence is bound into the Windows
build manifest and adjacent acceptance report. The Build workflow stages the
native Windows CLI, calls the pinned central signer with the uploaded
artifact ID/digest, rechecks both artifact digests against GitHub's repository,
run, revision and expiry metadata, then validates central evidence and the
Authenticode signature,
then passes the signed executable through the unchanged component compile,
package and compiled-host gates. The acceptance report binds all asset hashes/sizes,
source revision, native manifests, compiler provenance, unsigned host and exact
final compiled-host results. Publication verifies the downloaded artifact set
again, including the final ZIP's Windows executable against its native build
manifest, and refuses missing, modified, mixed-revision or unvalidated assets.
Download the ZIP for Dependency manager/manual `.4dbase` installation, or mount
the signed DMG for the same component payload. Preserve both evidence JSON files
with the artifacts. Native Intel/Windows 4D, installed-release downloads and
signing validation on other destinations remain separate observations.
Gatekeeper/quarantine can block unsigned downloads; no runtime trust bypass or
silent unsigned fallback is supplied.

### Lifecycle checklist

Create the destination with **Use this template**, initialize its exact name and
one selected language, then replace the feature/API/docs/CLI and host contracts.
Commit the feature, notices and pinned dependencies. Set the generated
repository's **FOURD_ENABLED=true** variable; complete the workflow/secret-name
setup gate above and report effective unsigned or signed policy separately.
Run **CI → Run workflow** to
inspect the compiled ZIP/evidence without publication. After approval, run
**Bump version → Run workflow**, explicitly selecting the destination branch
and patch/minor/major. It validates and commits synchronized source metadata
only; merge that commit to main if needed. Separately authorize
**Build → Run workflow** on **main**, with no inputs and signing from policy.
Build derives the version from synchronized source at immutable dispatch
`github.sha`, preflights source/collisions/main ancestry, and builds/tests that
same full SHA through CI, acceptance and publication. It creates the tag/release
only after final asset acceptance and all required gates pass. Download
the exact-name ZIP and evidence from the accepted GitHub release. Workflow
buttons require the workflow to exist on the default branch. The uninitialized
template itself remains nonreleasable.

If Build fails, source metadata remains unchanged and no tag or release is
created before final asset acceptance. An authorized Build retry can use the
same source version if no remote collision exists; it needs no further bump
and never fabricates build success or rolls back user commits.
If publication fails *after* creating the accepted tag, it is retained:
the workflow never deletes/replaces tags, clobbers an existing release or relies
on tag-push publication.
Inspect the retained evidence and resolve that publication failure explicitly.
Main may advance during builds, but the accepted commit must still be in main's
history before a new tag is created atomically through GitHub's refs API
(including rejection of an identical-SHA collision). Downloaded assets are rechecked
against accepted hashes/sizes, revision, native manifests, signing policy and
full host contracts before any tag creation; `gh release create --verify-tag`
then publishes only the literal validated asset list.

## Icons

The artwork is `assets/logo.png`, a **real 512×512 RGBA PNG**, and
`assets/logo.svg`, a reference-style **64×64 SVG embedding a PNG data URI**
whose decoded bytes equal `logo.png`. The convention is **PNG-in-SVG**, not the
reverse (verified across all three inspirations). The build copies both into
the component's `Resources/`.

```sh
python3 scripts/generate_icons.py
python3 scripts/generate_icons.py --check
```

Replace both files in `assets/` together, then run the first command (or any
build) to refresh the Resources copies; the second fails when they are stale.
The script validates the pair and rejects anything else. Never rename SVG to PNG.

## Remarks and validation limitations

No PDF settings/algorithms, tables/authentication schema, async queue, network
installer or external PATH search. Generic helpers are internal-by-convention.
Implement cancellation/streaming explicitly for features needing more than the
finite synchronous timeout.

Local Apple Silicon validation covers all three CLI starters, initialization,
icon/package invariants, actual free tool4d compilation and namespaced host
calls against both source and the unpacked source-stripped release artifact,
including `Is compiled mode = True`. Hosted Windows/macOS Intel, Windows **4D** quoting, dependency-manager
download from a new release, and signing are separate observations; Python or
CLI tests alone do not prove them. See PR results for exact observed checks.

## Licensing and provenance

New scaffold, CLI starters, tests and original icon are **MIT**: [LICENSE](LICENSE).
Keep its copyright/license in redistributed source/binary assets. Future bundled
tools, libraries and static dependencies carry their own upstream license/NOTICE
obligations: include notices in `component/<name>/Resources/licenses/`.
4D/tool4d are separately licensed vendor tools, not MIT dependencies.
Initialization copies the selected Go BSD or Rust MIT runtime notice from
`cli-starters/<language>/licenses/` into packaged `Resources/licenses/`;
packing rejects a missing baseline notice. This does **not** audit added
dependencies or all runtime exceptions. Review Rust's release
`COPYRIGHT-library.html` for applicable standard-library third-party notices,
and Microsoft static-CRT redistribution terms for Windows C++ builds.
System dylibs are not bundled by default. Recheck notices when changing
toolchains, dependencies or linked runtime code.

Conventions were verified from
[pdfdistill-pdfcpu](https://github.com/miyako/pdfdistill-pdfcpu),
[pdfdistill-qpdf](https://github.com/miyako/pdfdistill-qpdf),
[pdfdistill-lopdf](https://github.com/miyako/pdfdistill-lopdf)
(MIT, 2026 Keisuke Miyako), and
[4d-class-compiler](https://github.com/miyako/4d-class-compiler)
(MIT, 2022 Keisuke Miyako). No feature algorithms, binaries or artwork were copied.
[4d-plugin-tutorial](https://github.com/miyako/4d-plugin-tutorial) inspired the
agent-driven tutorial UX; this is a component/standalone CLI, not its native
plug-in SDK/code. That tutorial is a separate host-installed plug-in architecture,
not guidance for adding a private plug-in backend to this component.
Official references:
[dependency naming](https://developer.4d.com/docs/Project/components),
[Compile project](https://developer.4d.com/docs/commands/compile-project),
[SystemWorker](https://developer.4d.com/docs/API/SystemWorkerClass) and
[error handling](https://developer.4d.com/docs/20/Concepts/error-handling).
