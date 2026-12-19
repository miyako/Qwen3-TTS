//%attributes = {"invisible":true}
// Demo startup method: synthesise one sentence with the installed component.
// The request JSON (--user-param) names the status file, the output WAV and the
// sentence, so this project needs no database, form or manual input.
var $ignored : Integer
var $parameter; $phase; $previous : Text
var $request; $result; $report : Object
var $requestFile; $statusFile; $outputFile : 4D.File
var $tts : cs.Qwen3TTS.TTS
var DEMO_StatusFile : 4D.File
var DEMO_Phase : Text
var DEMO_PreviousHandler : Text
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
$statusFile.setText("{\"success\":false,\"finished\":false,\"phase\":\"starting\"}")
DEMO_StatusFile:=$statusFile
DEMO_Phase:="constructor"
DEMO_PreviousHandler:=Method called on error(ek local)
ON ERR CALL("Demo_error"; ek local)
$tts:=cs.Qwen3TTS.TTS.new($request.target)
DEMO_Phase:="synthesize"
$result:=$tts.synthesize(New object(\
	"text"; $request.text; \
	"language"; $request.language; \
	"speaker"; $request.speaker; \
	"outputFile"; $request.output; \
	"cacheFolder"; $request.cacheFolder; \
	"overwrite"; True))
$report:=New object("success"; False; "finished"; True; "phase"; "synthesize"; "result"; $result)
If ($result.ok)
	If (Is Windows)
		$outputFile:=File($request.output; fk platform path)
	Else
		$outputFile:=File($request.output; fk posix path)
	End if
	$report.success:=($outputFile.exists & ($outputFile.size>44))
	$report.output:=$request.output
	$report.bytes:=$outputFile.size
	$report.duration:=$result.value.duration
	$report.sampleRate:=$result.value.sampleRate
	$report.speakerName:=$result.value.speaker
Else
	$report.error:=$result.error
End if
ON ERR CALL(DEMO_PreviousHandler; ek local)
$statusFile.setText(JSON Stringify($report))
DEMO_StatusFile:=Null
DEMO_Phase:=""
DEMO_PreviousHandler:=""
QUIT 4D
