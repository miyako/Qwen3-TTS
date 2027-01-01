//%attributes = {"invisible":true}
var $ignored : Integer
var $parameter; $name; $target; $cacheFolder; $folderPath; $outputFile : Text
var $echoed : Text
var $request; $result; $report; $options : Object
var $tool : cs.Qwen3TTS.TTS
var $requestFile; $statusFile : 4D.File
var $renamedExecutable : 4D.File
var $invalid : Variant
var HOST_StatusFile : 4D.File
var HOST_Phase : Text
var HOST_PreviousHandler : Text
$ignored:=Get database parameter(User param value; $parameter)
If (Is Windows)
	$requestFile:=File($parameter; fk platform path)
Else
	$requestFile:=File($parameter; fk posix path)
End if
$request:=JSON Parse($requestFile.getText())
If (Is Windows)
	$statusFile:=File($request.status; fk platform path)
Else
	$statusFile:=File($request.status; fk posix path)
End if
$statusFile.setText("{\"success\":false,\"phase\":\"starting\"}")
HOST_StatusFile:=$statusFile
HOST_Phase:="constructor"
HOST_PreviousHandler:=Method called on error(ek local)
ON ERR CALL("Host_error"; ek local)
$target:="macOS-universal"
If (Is Windows)
	$target:="Windows-x64"
End if
$tool:=cs.Qwen3TTS.TTS.new($target)
// An isolated cache proves every model is absent without touching the
// machine's real model folder, so the host checks stay reproducible offline.
$folderPath:=$requestFile.parent.path
$cacheFolder:=$folderPath+"/models"
$outputFile:=$cacheFolder+"/speech.wav"
If (Is Windows)
	$folderPath:=$requestFile.parent.platformPath
	$cacheFolder:=$folderPath+Char(92)+"models"
	$outputFile:=$cacheFolder+Char(92)+"speech.wav"
End if
$report:=New object("success"; True; "finished"; False; "cases"; New collection)
$report.compiled:=$tool._cli.compiled
HOST_Phase:="renamed executable"
If (Is Windows)
	$renamedExecutable:=File($request.executable; fk platform path)
Else
	$renamedExecutable:=File($request.executable; fk posix path)
End if
$report.renamedExecutable:=cs.Qwen3TTS._Process.new().execute($renamedExecutable; New collection("--version"); 30)
If (Not($report.renamedExecutable.ok))
	$report.success:=False
End if
HOST_Phase:="feature cases"
If ($request.expectCompiled#$report.compiled)
	$report.success:=False
End if
$result:=$tool.version()
$report.cases.push($result)
If (Not($result.ok))
	$report.success:=False
End if
$report.version:=$result
If (Not($result.ok))
	$report.success:=False
Else
	If ($result.value.version#"21.0.1")
		$report.success:=False
	End if
End if
HOST_Phase:="voices"
$result:=$tool.voices($cacheFolder)
$report.voices:=$result
If (Not($result.ok))
	$report.success:=False
Else
	If ($result.value.speakers.length#9)
		$report.success:=False
	End if
End if
HOST_Phase:="models"
$result:=$tool.models($cacheFolder; False)
$report.models:=$result
If (Not($result.ok))
	$report.success:=False
Else
	If ($result.value.models.length#5)
		$report.success:=False
	End if
	If ($result.value.models[0].installed#False)
		$report.success:=False
	End if
End if
$result:=$tool.models($cacheFolder; True)
$report.modelsInstalled:=$result
If (Not($result.ok))
	$report.success:=False
Else
	If ($result.value.models.length#0)
		$report.success:=False
	End if
End if
HOST_Phase:="devices"
$result:=$tool.devices("inference"; $cacheFolder)
$report.devices:=$result
If (Not($result.ok))
	$report.success:=False
Else
	If ($result.value.inference.length<1)
		$report.success:=False
	End if
End if
HOST_Phase:="synthesis validation"
// The component rejects incomplete options before any process starts, so these
// results carry no exit code, while an uninstalled model surfaces the CLI error.
$result:=$tool.synthesize(New object("outputFile"; $outputFile; "language"; "English"))
$report.synthesizeMissingText:=$result
If ($result.ok | ($result.error.code#"invalid_argument"))
	$report.success:=False
End if
$result:=$tool.synthesize(New object("text"; "host check"; "language"; "English"))
$report.synthesizeMissingOutput:=$result
If ($result.ok | ($result.error.code#"invalid_argument"))
	$report.success:=False
End if
$result:=$tool.synthesize(New object("text"; "host check"; "outputFile"; $outputFile))
$report.synthesizeMissingLanguage:=$result
If ($result.ok | ($result.error.code#"invalid_argument"))
	$report.success:=False
End if
$result:=$tool.synthesize(New object("text"; "host check"; "outputFile"; $outputFile; "language"; "English"; "timeout"; 0))
$report.synthesizeBadTimeout:=$result
If ($result.ok | ($result.error.code#"invalid_argument"))
	$report.success:=False
End if
$result:=$tool.synthesize(New object("text"; 42; "outputFile"; $outputFile; "language"; "English"))
$report.synthesizeBadType:=$result
If ($result.ok | ($result.error.code#"invalid_argument"))
	$report.success:=False
End if
$result:=$tool.synthesize(Null)
$report.synthesizeNoOptions:=$result
If ($result.ok | ($result.error.code#"invalid_argument"))
	$report.success:=False
End if
$options:=New object("text"; "host check"; "outputFile"; $outputFile; "language"; "English"; "speaker"; "Vivian"; "cacheFolder"; $cacheFolder; "format"; "wav"; "sampleRate"; 24000; "bitDepth"; 16; "normalize"; True; "overwrite"; True)
$result:=$tool.synthesize($options)
$report.synthesizeMissingModel:=$result
If ($result.ok | ($result.error.code#"MODEL_NOT_INSTALLED"))
	$report.success:=False
End if
HOST_Phase:="missing executable"
$result:=cs.Qwen3TTS._CLI.new("missing-cli"; $target).execute(New collection("--version"); 30)
$report.missing:=$result
If ($result.error.code#"missing_executable")
	$report.success:=False
End if
$result:=cs.Qwen3TTS.TTS.new("unsupported-arm-target").version()
$report.unsupported:=$result
If ($result.error.code#"unsupported_architecture")
	$report.success:=False
End if
HOST_Phase:="launch failure"
$result:=cs.Qwen3TTS._Process.new().execute($requestFile; New collection; 30)
$report.launch:=$result
If ($result.error.code#"launch_failed")
	$report.success:=False
End if
HOST_Phase:="malformed protocol"
$result:=$tool._decode(New object("ok"; True; "stdout"; "not json"; "stderr"; ""; "exitCode"; 0))
$report.protocol:=$result
If ($result.error.code#"invalid_protocol")
	$report.success:=False
End if
$report.protocolTypes:=New collection
For each ($name; New collection("{\"protocol\":true,\"version\":\"invalid\"}"; "{\"protocol\":false,\"version\":\"invalid\"}"))
	$result:=$tool._decode(New object("ok"; True; "stdout"; $name; "stderr"; ""; "exitCode"; 0))
	$report.protocolTypes.push($result)
	If ($result.ok | ($result.error.code#"invalid_protocol"))
		$report.success:=False
	End if
End for each
$result:=$tool._decode(New object("ok"; True; "stdout"; "{\"protocol\":null,\"version\":\"invalid\"}"; "stderr"; ""; "exitCode"; 0))
$report.protocolNull:=$result
If ($result.ok | ($result.error.code#"invalid_protocol"))
	$report.success:=False
End if
$report.protocolScalars:=New collection
For each ($name; New collection("true"; "false"; "null"; "1"; "[]"))
	$result:=$tool._decode(New object("ok"; True; "stdout"; $name; "stderr"; ""; "exitCode"; 0))
	$report.protocolScalars.push($result)
	If ($result.ok | ($result.error.code#"invalid_protocol"))
		$report.success:=False
	End if
End for each
HOST_Phase:="File argument"
// The CLI echoes the path it received in this diagnostic, so the host proves a
// File argument survived quoting with spaces, quotes and non-ASCII characters.
// A file is not a model directory, so the CLI answers MODEL_NOT_FOUND (4).
$result:=cs.Qwen3TTS._CLI.new("qwen3-tts"; $target).execute(New collection("models"; "inspect"; $requestFile; "--json"); 30)
$report.fileArgument:=$result
If ($result.exitCode#4)
	$report.success:=False
Else
	// The diagnostic is raw CLI stderr: the path appears JSON-escaped there.
	$echoed:=JSON Stringify($parameter)
	$echoed:=Substring($echoed; 2; Length($echoed)-2)
	If (Position($echoed; $result.error.message)=0)
		$report.success:=False
	End if
End if
$report.rejectedArguments:=New collection
HOST_Phase:="scalar arguments"
For each ($invalid; New collection(123; 1.25; True; False; Null; Current date; Current time; New collection; New object))
	$result:=cs.Qwen3TTS._Process.new().execute($requestFile; New collection($invalid); 30)
	$report.rejectedArguments.push(New object("type"; Value type($invalid); "result"; $result))
	If ($result.ok | ($result.error.code#"invalid_argument"))
		$report.success:=False
	End if
End for each
$report.rejectedNul:=New collection
HOST_Phase:="NUL arguments"
For each ($name; New collection(Char(0)+"prefix"; "middle"+Char(0)+"suffix"; "trailing"+Char(0)))
	$result:=cs.Qwen3TTS._Process.new().execute($requestFile; New collection($name); 30)
	$report.rejectedNul.push($result)
	If ($result.ok | ($result.error.code#"invalid_argument"))
		$report.success:=False
	End if
End for each
$report.missingFile:=cs.Qwen3TTS._Process.new().execute(Null; New collection; 30)
$report.missingArguments:=cs.Qwen3TTS._Process.new().execute($requestFile; Null; 30)
If ($report.missingFile.ok | ($report.missingFile.error.code#"invalid_argument"))
	$report.success:=False
End if
If ($report.missingArguments.ok | ($report.missingArguments.error.code#"invalid_argument"))
	$report.success:=False
End if
HOST_Phase:="Folder argument"
$result:=cs.Qwen3TTS._CLI.new("qwen3-tts"; $target).execute(New collection("models"; "inspect"; $requestFile.parent; "--json"); 30)
$report.folderArgument:=$result
If ($result.exitCode#5)
	$report.success:=False
Else
	$echoed:=JSON Stringify($folderPath)
	$echoed:=Substring($echoed; 2; Length($echoed)-2)
	If (Position($echoed; $result.error.message)=0)
		$report.success:=False
	End if
End if
$report.finished:=True
ON ERR CALL(HOST_PreviousHandler; ek local)
$statusFile.setText(JSON Stringify($report))
HOST_StatusFile:=Null
HOST_Phase:=""
HOST_PreviousHandler:=""
QUIT 4D
