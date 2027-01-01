import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[1]
STARTERS = ROOT / "cli-starters"
VERSION = b'{"protocol":1,"version":"21.0.0"}\n'
UNKNOWN_MODEL_CODE = "MODEL_NOT_FOUND"


def json_line(value):
    return (json.dumps(value, ensure_ascii=False, separators=(",", ":")) + "\n").encode("utf-8")


class ContractTests:
    @classmethod
    def setUpClass(cls):
        selected = os.environ.get("TEST_CLI_LANGUAGE")
        if selected not in (None, "none", "go", "rust", "cpp"):
            raise RuntimeError("TEST_CLI_LANGUAGE must be none, go, rust, or cpp")
        if selected == "none":
            raise unittest.SkipTest("CLI toolchains disabled by TEST_CLI_LANGUAGE=none")
        if selected is not None and selected != cls.language:
            raise unittest.SkipTest("TEST_CLI_LANGUAGE selects " + selected)

        config_path = ROOT / "template.json"
        config = json.loads(config_path.read_text(encoding="utf-8")) if config_path.exists() else {}
        initialized = config.get("initialized", False) or (ROOT / "cli").is_dir()
        if initialized:
            configured = config.get("language")
            if configured not in ("go", "rust", "cpp"):
                raise RuntimeError("initialized template.json must configure a CLI language")
            if configured != cls.language:
                if selected is not None:
                    raise RuntimeError(
                        "TEST_CLI_LANGUAGE selects " + selected
                        + " but template.json configures " + configured
                    )
                raise unittest.SkipTest("initialized template selects " + configured)
            original = ROOT / "cli"
            executable_name = config["cli"]
        else:
            original = STARTERS / cls.language
            executable_name = "component-cli"
        if not original.is_dir():
            raise RuntimeError("missing CLI source directory: " + str(original))

        def unavailable(message):
            if selected is not None:
                raise RuntimeError("selected " + cls.language + " toolchain unavailable: " + message)
            raise unittest.SkipTest("unavailable toolchain: " + message)

        missing = [tool for tool in cls.tools if shutil.which(tool) is None]
        if missing:
            unavailable(", ".join(missing))
        compiler = None
        if cls.language == "cpp" and os.name != "nt":
            compiler = next(
                (shutil.which(tool) for tool in ("c++", "g++", "clang++") if shutil.which(tool)),
                None,
            )
            if compiler is None:
                unavailable("C++17 compiler")
        scratch = tempfile.TemporaryDirectory(prefix=".cli-test path ", dir=Path(__file__).parent)
        cls.addClassCleanup(scratch.cleanup)
        root = Path(scratch.name)
        source = root / "source"
        shutil.copytree(original, source)
        environment = os.environ.copy()
        executable_name += ".exe" if os.name == "nt" else ""
        execution_directory = root / "executables with spaces"
        execution_directory.mkdir()
        cls.executable = execution_directory / executable_name
        # An isolated cache keeps every vector independent of the developer's
        # downloaded models and of the host platform data directory.
        cls.cache = root / "cache with spaces"
        cls.cache.mkdir()
        if cls.language == "go":
            environment.pop("GOOS", None)
            environment.pop("GOARCH", None)
            environment["CGO_ENABLED"] = "0"
            environment.update(
                GOCACHE=str(root / "go-cache"),
                GOPATH=str(root / "go-path"),
                GOTOOLCHAIN="local",
                GOPROXY="off",
                GOSUMDB="off",
            )
            commands = [["go", "build", "-o", str(cls.executable), "."]]
        elif cls.language == "rust":
            environment.pop("CARGO_BUILD_TARGET", None)
            environment["CARGO_TARGET_DIR"] = str(root / "target")
            built_executable = root / "target" / "release" / executable_name
            commands = [["cargo", "build", "--release", "--locked"]]
        else:
            build = root / "build"
            built_executable = build / executable_name
            commands = [
                ["cmake", "-S", str(source), "-B", str(build),
                 "-DCMAKE_BUILD_TYPE=Release",
                 *([] if os.name == "nt" else ["-DCMAKE_CXX_COMPILER=" + compiler]),
                 *(["-A", "x64"] if os.name == "nt" else [])],
                ["cmake", "--build", str(build), "--config", "Release"],
            ]
        for command in commands:
            # A cold release build of the inference stack takes minutes.
            result = subprocess.run(
                command, cwd=source, env=environment, capture_output=True, timeout=1800
            )
            if result.returncode:
                raise RuntimeError(
                    "build failed: " + repr(command) + "\n"
                    + result.stdout.decode("utf-8", errors="replace")
                    + result.stderr.decode("utf-8", errors="replace")
                )
        if cls.language == "cpp" and not built_executable.exists():
            built_executable = build / "Release" / executable_name
        if cls.language != "go":
            shutil.copy2(built_executable, cls.executable)

    def run_cli(self, arguments, timeout=120):
        return subprocess.run(
            [os.fspath(self.executable), "--cache-dir", os.fspath(self.cache), *arguments],
            capture_output=True,
            timeout=timeout,
        )

    def assert_result(self, arguments, status, stdout, stderr):
        result = self.run_cli(arguments)
        self.assertEqual(result.returncode, status)
        self.assertEqual(result.stdout, stdout)
        self.assertEqual(result.stderr, stderr)

    def test_version(self):
        # The version probe is the protocol response itself so the component,
        # the host contract and Bump version share one exact literal.
        self.assert_result(["--version"], 0, VERSION, b"")
        self.assert_result(["version", "--json"], 0, VERSION, b"")

    def test_voices(self):
        result = self.run_cli(["voices", "list", "--json"])
        self.assertEqual(result.returncode, 0, result)
        self.assertEqual(result.stderr, b"")
        payload = json.loads(result.stdout)
        self.assertEqual(payload["protocol"], 1)
        self.assertIs(payload["success"], True)
        self.assertEqual(payload["modes"], ["custom", "design", "clone"])
        self.assertEqual(len(payload["languages"]), 10)
        self.assertEqual(len(payload["speakers"]), 9)
        self.assertEqual(payload["speakers"][0]["id"], "Vivian")
        self.assertEqual(payload["speakers"][1]["name"], "Serena")
        for speaker in payload["speakers"]:
            self.assertTrue(speaker["description"])
            self.assertTrue(speaker["nativeLanguage"])

    def test_models(self):
        result = self.run_cli(["models", "list", "--json"])
        self.assertEqual(result.returncode, 0, result)
        payload = json.loads(result.stdout)
        self.assertEqual(payload["protocol"], 1)
        self.assertEqual(len(payload["models"]), 5)
        self.assertFalse(any(model["installed"] for model in payload["models"]))
        installed = self.run_cli(["models", "list", "--json", "--installed"])
        self.assertEqual(json.loads(installed.stdout)["models"], [])

    def test_unknown_model(self):
        result = self.run_cli(["models", "inspect", "unknown-model", "--json"])
        self.assertEqual(result.returncode, 4, result)
        self.assertEqual(result.stdout, b"")
        payload = json.loads(result.stderr)
        self.assertIs(payload["success"], False)
        self.assertEqual(payload["protocol"], 1)
        self.assertEqual(payload["error"]["code"], UNKNOWN_MODEL_CODE)
        self.assertEqual(payload["error"]["details"]["model"], "unknown-model")

    def test_missing_model(self):
        # A synthesis request naming an uninstalled model fails before any
        # weight is read, keeping the contract usable without a download.
        output = self.cache / "speech.wav"
        result = self.run_cli([
            "synthesize", "--text", "hello", "--language", "English",
            "--output", str(output), "--json",
        ])
        self.assertEqual(result.returncode, 4, result)
        self.assertEqual(result.stdout, b"")
        self.assertEqual(json.loads(result.stderr)["error"]["code"], "MODEL_NOT_INSTALLED")
        self.assertFalse(output.exists())

    def test_invalid_arguments(self):
        for arguments in (
            [], ["unknown"], ["greet"], ["--version", "extra"],
            ["models", "list", "--json", "extra"], ["VOICES", "list"],
            ["synthesize", "--language", "English"],
        ):
            with self.subTest(arguments=arguments):
                result = self.run_cli(arguments)
                self.assertEqual(result.returncode, 2, result)
                self.assertEqual(result.stdout, b"", result)
                self.assertTrue(result.stderr, result)

    def test_help(self):
        result = self.run_cli(["--help"])
        self.assertEqual(result.returncode, 0)
        for command in (b"synthesize", b"doctor", b"models", b"voices", b"devices"):
            self.assertIn(command, result.stdout)
        # A command without its subcommand prints that command's help and
        # succeeds; it never silently does something else.
        for arguments, marker in ((["voices"], b"List preset speakers"),
                                  (["models"], b"Manage installed models")):
            result = self.run_cli(arguments)
            self.assertEqual(result.returncode, 0, result)
            self.assertIn(marker, result.stdout)

    def worker(self, arguments, stdin=None, timeout=120):
        environment = os.environ.copy()
        return subprocess.run(
            [os.fspath(self.executable), "--cache-dir", os.fspath(self.cache), *arguments],
            input=stdin,
            capture_output=True,
            timeout=timeout,
            env=environment,
        )

    def require_worker(self):
        if self.language != "rust":
            self.skipTest("the resident worker is implemented for the Rust CLI only")

    def test_help_lists_the_worker_commands(self):
        self.require_worker()
        result = self.run_cli(["--help"])
        self.assertEqual(result.returncode, 0, result)
        for command in (b"serve", b"status", b"cancel"):
            self.assertIn(command, result.stdout)
        serve_help = self.run_cli(["serve", "--help"])
        self.assertEqual(serve_help.returncode, 0, serve_help)
        for option in (b"--stdio", b"--socket", b"--device", b"--max-queue", b"--idle-timeout"):
            self.assertIn(option, serve_help.stdout)

    def test_worker_stdio_protocol(self):
        self.require_worker()
        session = [
            {"type": "hello", "id": "h1",
             "payload": {"client_name": "test", "client_version": "0.1.0",
                         "supported_protocol_versions": [1]}},
            {"type": "ping", "id": "p1", "payload": {}},
            {"type": "status", "id": "s1", "payload": {}},
            {"type": "list_voices", "id": "v1", "payload": {}},
            {"type": "synthesize", "id": "z1", "payload": {"text": "", "language": "English"}},
            {"type": "synthesize", "id": "z2",
             "payload": {"text": "hello", "language": "Klingon"}},
            {"type": "cancel", "id": "c1", "payload": {"job_id": "job-missing"}},
            {"type": "teleport", "id": "x1", "payload": {}},
        ]
        stdin = b""
        for message in session:
            envelope = {"protocol": "qwen3-tts", "protocol_version": 1,
                        "timestamp": "2026-01-01T00:00:00Z", **message}
            stdin += json_line(envelope)
        result = self.worker(["serve"], stdin=stdin)
        self.assertEqual(result.returncode, 0, result.stderr)
        replies = [json.loads(line) for line in result.stdout.decode("utf-8").splitlines()]
        self.assertEqual([reply["type"] for reply in replies],
                         ["hello", "pong", "status", "voice_list", "failed", "failed",
                          "cancelled", "protocol_error"])
        for reply, request in zip(replies, session):
            self.assertEqual(reply["protocol"], "qwen3-tts")
            self.assertEqual(reply["protocol_version"], 1)
            self.assertEqual(reply["reply_to"], request["id"])
            self.assertTrue(reply["timestamp"])
        hello = replies[0]["payload"]
        self.assertEqual(hello["selected_protocol_version"], 1)
        self.assertIn(1, hello["supported_protocol_versions"])
        self.assertEqual(hello["worker_name"], "Qwen3-TTS")
        self.assertIn("synthesis", hello["features"])
        status = replies[2]["payload"]
        self.assertEqual(status["worker_state"], "ready")
        self.assertEqual(status["queue_length"], 0)
        self.assertIsNone(status["active_job"])
        self.assertEqual(status["protocol_version"], 1)
        self.assertEqual(len(replies[3]["payload"]["modes"]), 4)
        self.assertEqual(replies[4]["payload"]["error"]["code"], "INVALID_ARGUMENT")
        self.assertIn("text", replies[4]["payload"]["error"]["message"])
        self.assertEqual(replies[5]["payload"]["error"]["code"], "UNSUPPORTED_LANGUAGE")
        self.assertEqual(replies[6]["payload"]["state"], "unknown")

    def test_worker_rejects_an_unsupported_protocol_version(self):
        self.require_worker()
        session = (
            json_line({"protocol": "qwen3-tts", "protocol_version": 9, "type": "ping",
                       "id": "p1", "timestamp": "2026-01-01T00:00:00Z", "payload": {}})
            + json_line({"protocol": "qwen3-tts", "protocol_version": 1, "type": "ping",
                         "id": "p2", "timestamp": "2026-01-01T00:00:00Z", "payload": {}})
        )
        result = self.worker(["serve"], stdin=session)
        self.assertEqual(result.returncode, 0, result.stderr)
        replies = [json.loads(line) for line in result.stdout.decode("utf-8").splitlines()]
        # The unsupported version ends the connection, so the second request is
        # never answered.
        self.assertEqual(len(replies), 1)
        self.assertEqual(replies[0]["type"], "protocol_error")
        self.assertEqual(replies[0]["payload"]["error"]["code"],
                         "PROTOCOL_VERSION_UNSUPPORTED")

    def test_the_two_worker_transports_are_exclusive(self):
        self.require_worker()
        result = self.run_cli(["serve", "--socket", "control.sock", "--stdio",
                               "--device", "cpu"])
        self.assertEqual(result.returncode, 2, result)
        self.assertEqual(result.stdout, b"", result)
        self.assertIn(b"--stdio", result.stderr)

    def test_status_and_cancel_without_a_worker(self):
        self.require_worker()
        # A worker is discoverable only through the control socket, which is
        # POSIX-only, so Windows reports the unsupported operation instead of a
        # missing worker.
        expected = 9 if os.name == "posix" else 13
        code = b"WORKER_NOT_RUNNING" if os.name == "posix" else b"UNSUPPORTED_OPERATION"
        for arguments in (["status"], ["status", "--json"], ["cancel", "job-1"]):
            with self.subTest(arguments=arguments):
                result = self.run_cli(arguments)
                self.assertEqual(result.returncode, expected, result)
                self.assertEqual(result.stdout, b"", result)
                self.assertIn(code, result.stderr)

    @unittest.skipUnless(os.name == "posix", "the control socket is POSIX only")
    def test_worker_socket_status_and_cancel(self):
        self.require_worker()
        import socket
        import time

        with tempfile.TemporaryDirectory(prefix=".worker test ", dir=Path(__file__).parent) as scratch:
            socket_path = Path(scratch) / "control.sock"
            worker = subprocess.Popen(
                [os.fspath(self.executable), "--cache-dir", os.fspath(self.cache),
                 "serve", "--socket", os.fspath(socket_path), "--device", "cpu",
                 "--idle-timeout", "120", "--log-level", "info"],
                stdout=subprocess.PIPE, stderr=subprocess.PIPE,
            )
            def stop():
                if worker.poll() is None:
                    worker.kill()
                    worker.communicate()

            self.addCleanup(stop)
            for _ in range(600):
                if socket_path.exists():
                    break
                time.sleep(0.02)
            # Reading stderr before the worker exits would block until it did,
            # and the idle timeout would end the session under the test.
            if not socket_path.exists():
                worker.kill()
                self.fail(f"the worker created no socket: {worker.communicate()[1]!r}")

            status = self.run_cli(["status", "--json"])
            self.assertEqual(status.returncode, 0, status)
            payload = json.loads(status.stdout)
            self.assertTrue(payload["success"])
            self.assertEqual(payload["command"], "status")
            self.assertEqual(payload["worker_state"], "ready")
            self.assertEqual(payload["device"], "cpu")
            self.assertGreater(payload["pid"], 0)

            cancel = self.run_cli(["cancel", "job-missing", "--json"])
            self.assertEqual(cancel.returncode, 0, cancel)
            self.assertEqual(json.loads(cancel.stdout)["state"], "unknown")

            with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as stream:
                stream.settimeout(60)
                stream.connect(os.fspath(socket_path))
                stream.sendall(json_line({
                    "protocol": "qwen3-tts", "protocol_version": 1, "type": "shutdown",
                    "id": "bye", "timestamp": "2026-01-01T00:00:00Z", "payload": {},
                }))
                reply = json.loads(stream.makefile("rb").readline())
            self.assertEqual(reply["type"], "shutdown_complete")
            self.assertEqual(worker.wait(timeout=60), 0)
            worker.communicate()
            self.assertFalse(socket_path.exists(), "the worker must remove its socket")

    def test_status_is_not_available_without_a_socket(self):
        self.require_worker()
        # `serve` over stdin/stdout owns the terminal streams, so a state file is
        # never written and the client cannot attach to it.
        result = self.worker(["serve"], stdin=b"")
        self.assertEqual(result.returncode, 0, result.stderr)
        status = self.run_cli(["status"])
        self.assertEqual(status.returncode, 9 if os.name == "posix" else 13, status)

    @unittest.skipUnless(os.name == "posix", "raw byte arguments require POSIX")
    def test_malformed_utf8(self):
        malformed = [
            b"\x80", b"\xff", b"\xc0\xaf", b"\xc1\xbf", b"\xc2",
            b"\xe2\x82", b"\xe2(\xa1", b"\xe0\x80\x80", b"\xed\xa0\x80",
            b"\xf0\x80\x80\x80", b"\xf4\x90\x80\x80", b"\xf5\x80\x80\x80",
            b"\xf8\x88\x80\x80\x80", b"valid\xfe",
        ]
        for value in malformed:
            for arguments in (
                [b"synthesize", b"--text", value, b"--language", b"English"],
                [value, b"voices", b"list"],
                [b"voices", value],
                [b"--version", value],
            ):
                with self.subTest(arguments=arguments):
                    result = subprocess.run(
                        [os.fspath(self.executable), *arguments],
                        capture_output=True,
                        timeout=120,
                    )
                    self.assertEqual(result.returncode, 2, result)
                    self.assertEqual(result.stdout, b"", result)


class GoCLI(ContractTests, unittest.TestCase):
    language = "go"
    tools = ("go",)


class RustCLI(ContractTests, unittest.TestCase):
    language = "rust"
    tools = ("cargo", "rustc")


class CppCLI(ContractTests, unittest.TestCase):
    language = "cpp"
    tools = ("cmake",)


if __name__ == "__main__":
    unittest.main()
