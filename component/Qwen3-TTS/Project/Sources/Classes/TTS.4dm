property _cli : cs._CLI

Class constructor($target : Text)
	This._cli:=cs._CLI.new("qwen3-tts"; $target)

// Raw CLI responses (ok/stdout/stderr/exitCode) are decoded here into
// protocol-v1 values: `value` carries the parsed response object on success,
// `error` carries the CLI's structured error (code/message/details) on failure.
Function version()->$result : Object
	$result:=This._run(New collection("--version"); 30)

// Lists the known models and whether each one is installed in $cacheFolder.
// An empty $cacheFolder keeps the platform default cache directory.
Function models($cacheFolder : Text; $installed : Boolean)->$result : Object
	var $arguments : Collection
	$arguments:=New collection("models"; "list"; "--json")
	If ($installed)
		$arguments.push("--installed")
	End if 
	If ($cacheFolder#"")
		$arguments.push("--cache-dir"; $cacheFolder)
	End if 
	$result:=This._run($arguments; 60)

// Lists the preset speakers and the available synthesis modes.
Function voices($cacheFolder : Text)->$result : Object
	var $arguments : Collection
	$arguments:=New collection("voices"; "list"; "--json")
	If ($cacheFolder#"")
		$arguments.push("--cache-dir"; $cacheFolder)
	End if 
	$result:=This._run($arguments; 60)

// $kind is "all", "inference" or "audio".
Function devices($kind : Text; $cacheFolder : Text)->$result : Object
	var $arguments : Collection
	$arguments:=New collection("devices"; "list"; "--json")
	If (($kind="inference") | ($kind="audio"))
		$arguments.push("--kind"; $kind)
	End if 
	If ($cacheFolder#"")
		$arguments.push("--cache-dir"; $cacheFolder)
	End if 
	$result:=This._run($arguments; 60)

// $deep also loads the configured model and runs a short test synthesis.
Function doctor($cacheFolder : Text; $deep : Boolean)->$result : Object
	var $arguments : Collection
	$arguments:=New collection("doctor"; "--json")
	If ($deep)
		$arguments.push("--deep")
	End if 
	If ($cacheFolder#"")
		$arguments.push("--cache-dir"; $cacheFolder)
	End if 
	$result:=This._run($arguments; 300)

// $options keys (all optional unless noted):
//  text (Text, required), outputFile (Text, required), language (Text, required),
//  mode ("custom"|"design"|"clone"), speaker, instruct, refAudio, refText,
//  xVectorOnly (Boolean), model, cacheFolder, device, deviceId,
//  sampleRate, bitDepth, channels, frames, chunkFrames, seed, topK (integers),
//  temperature, topP, repetitionPenalty, duration (numbers),
//  format, play, normalize, overwrite (Booleans), inferenceTimeout (seconds),
//  textFolder (folder for the temporary text file),
//  timeout (integer seconds 1..3600, default 900)
Function synthesize($options : Object)->$result : Object
	var $arguments : Collection
	var $cacheFolder; $device; $deviceId; $format; $instruct; $language; $mode : Text
	var $model; $outputFile; $refAudio; $refText; $speaker; $text; $textFolder : Text
	var $bitDepth; $channels; $chunkFrames; $frames; $sampleRate; $seed; $timeout : Integer
	var $topK : Integer
	var $duration; $inferenceTimeout; $repetitionPenalty; $temperature; $topP : Real
	var $normalize; $overwrite; $play; $xVectorOnly : Boolean
	var $key : Text
	var $textFile : 4D.File
	var $previous : Text
	var CLI_LastErrors : Collection

	If ((Value type($options)#Is object) | ($options=Null))
		return New object("ok"; False; "error"; New object("code"; "invalid_argument"; "message"; "Synthesis options object is required"; "details"; New object("field"; "options")))
	End if

	$text:=""
	$outputFile:=""
	$language:=""
	$mode:=""
	$speaker:=""
	$instruct:=""
	$refAudio:=""
	$refText:=""
	$model:=""
	$cacheFolder:=""
	$device:=""
	$deviceId:=""
	$format:=""
	$textFolder:=""
	$xVectorOnly:=False
	$bitDepth:=0
	$channels:=0
	$chunkFrames:=0
	$frames:=0
	$sampleRate:=0
	$seed:=0
	$topK:=0
	$timeout:=900
	$duration:=0
	$inferenceTimeout:=0
	$repetitionPenalty:=0
	$temperature:=0
	$topP:=0
	$normalize:=True
	$overwrite:=False
	$play:=False

	For each ($key; OB Keys($options))
		Case of
			: ($key="text")
				If (Value type($options.text)#Is text)
					return New object("ok"; False; "error"; New object("code"; "invalid_argument"; "message"; "options.text must be Text"; "details"; New object("field"; "text")))
				End if
				$text:=$options.text
			: ($key="outputFile")
				If (Value type($options.outputFile)#Is text)
					return New object("ok"; False; "error"; New object("code"; "invalid_argument"; "message"; "options.outputFile must be Text"; "details"; New object("field"; "outputFile")))
				End if
				$outputFile:=$options.outputFile
			: ($key="language")
				If (Value type($options.language)=Is text)
					$language:=$options.language
				End if
			: ($key="mode")
				If (Value type($options.mode)=Is text)
					$mode:=$options.mode
				End if
			: ($key="speaker")
				If (Value type($options.speaker)=Is text)
					$speaker:=$options.speaker
				End if
			: ($key="instruct")
				If (Value type($options.instruct)=Is text)
					$instruct:=$options.instruct
				End if
			: ($key="refAudio")
				If (Value type($options.refAudio)=Is text)
					$refAudio:=$options.refAudio
				End if
			: ($key="refText")
				If (Value type($options.refText)=Is text)
					$refText:=$options.refText
				End if
			: ($key="model")
				If (Value type($options.model)=Is text)
					$model:=$options.model
				End if
			: ($key="cacheFolder")
				If (Value type($options.cacheFolder)=Is text)
					$cacheFolder:=$options.cacheFolder
				End if
			: ($key="device")
				If (Value type($options.device)=Is text)
					$device:=$options.device
				End if
			: ($key="deviceId")
				If (Value type($options.deviceId)=Is text)
					$deviceId:=$options.deviceId
				End if
			: ($key="format")
				If (Value type($options.format)=Is text)
					$format:=$options.format
				End if
			: ($key="textFolder")
				If (Value type($options.textFolder)=Is text)
					$textFolder:=$options.textFolder
				End if
			: ($key="xVectorOnly")
				If (Value type($options.xVectorOnly)=Is boolean)
					$xVectorOnly:=$options.xVectorOnly
				End if
			: ($key="normalize")
				If (Value type($options.normalize)=Is boolean)
					$normalize:=$options.normalize
				End if
			: ($key="overwrite")
				If (Value type($options.overwrite)=Is boolean)
					$overwrite:=$options.overwrite
				End if
			: ($key="play")
				If (Value type($options.play)=Is boolean)
					$play:=$options.play
				End if
			: ($key="bitDepth")
				If (Value type($options.bitDepth)=Is real)
					$bitDepth:=$options.bitDepth
				End if
			: ($key="channels")
				If (Value type($options.channels)=Is real)
					$channels:=$options.channels
				End if
			: ($key="chunkFrames")
				If (Value type($options.chunkFrames)=Is real)
					$chunkFrames:=$options.chunkFrames
				End if
			: ($key="frames")
				If (Value type($options.frames)=Is real)
					$frames:=$options.frames
				End if
			: ($key="sampleRate")
				If (Value type($options.sampleRate)=Is real)
					$sampleRate:=$options.sampleRate
				End if
			: ($key="seed")
				If (Value type($options.seed)=Is real)
					$seed:=$options.seed
				End if
			: ($key="topK")
				If (Value type($options.topK)=Is real)
					$topK:=$options.topK
				End if
			: ($key="timeout")
				If (Value type($options.timeout)=Is real)
					$timeout:=$options.timeout
				End if
			: ($key="duration")
				If (Value type($options.duration)=Is real)
					$duration:=$options.duration
				End if
			: ($key="inferenceTimeout")
				If (Value type($options.inferenceTimeout)=Is real)
					$inferenceTimeout:=$options.inferenceTimeout
				End if
			: ($key="repetitionPenalty")
				If (Value type($options.repetitionPenalty)=Is real)
					$repetitionPenalty:=$options.repetitionPenalty
				End if
			: ($key="temperature")
				If (Value type($options.temperature)=Is real)
					$temperature:=$options.temperature
				End if
			: ($key="topP")
				If (Value type($options.topP)=Is real)
					$topP:=$options.topP
				End if
		End case
	End for each

	If ($text="")
		return New object("ok"; False; "error"; New object("code"; "invalid_argument"; "message"; "options.text is required"; "details"; New object("field"; "text")))
	End if
	If ($outputFile="")
		return New object("ok"; False; "error"; New object("code"; "invalid_argument"; "message"; "options.outputFile is required"; "details"; New object("field"; "outputFile")))
	End if
	If ($language="")
		return New object("ok"; False; "error"; New object("code"; "invalid_argument"; "message"; "options.language is required"; "details"; New object("field"; "language")))
	End if
	If (($timeout<1) | ($timeout>3600))
		return New object("ok"; False; "error"; New object("code"; "invalid_argument"; "message"; "options.timeout must be between 1 and 3600 seconds"; "details"; New object("field"; "timeout")))
	End if

	If ($textFolder="")
		If (Is Windows)
			$textFolder:=Temporary folder
		Else
			// Temporary folder returns an HFS path on macOS.
			$textFolder:=Convert path system to POSIX(Temporary folder)
		End if
	End if
	If ($textFolder#"")
		Case of
			: (Substring($textFolder; Length($textFolder); 1)="/")
			: (Substring($textFolder; Length($textFolder); 1)=Char(92))
			: (Is Windows)
				$textFolder:=$textFolder+Char(92)
			Else
				$textFolder:=$textFolder+"/"
		End case
	End if
	$textFile:=This._textFile($textFolder)
	If ($textFile=Null)
		return New object("ok"; False; "error"; New object("code"; "internal_error"; "message"; "Could not create the temporary synthesis text file"))
	End if

	$result:=New object("ok"; False; "error"; New object("code"; "internal_error"; "message"; "Synthesis text could not be written"))
	$previous:=Method called on error(ek local)
	CLI_LastErrors:=Null
	ON ERR CALL("_CaptureError"; ek local)
	$textFile.setText($text)
	If (CLI_LastErrors=Null)
		$arguments:=New collection("synthesize"; "--input"; $textFile; "--output"; $outputFile; "--language"; $language; "--json")
		If ($mode#"")
			$arguments.push("--mode"; $mode)
		End if 
		If ($speaker#"")
			$arguments.push("--speaker"; $speaker)
		End if 
		If ($instruct#"")
			$arguments.push("--instruct"; $instruct)
		End if 
		If ($refAudio#"")
			$arguments.push("--ref-audio"; $refAudio)
		End if 
		If ($refText#"")
			$arguments.push("--ref-text"; $refText)
		End if 
		If ($xVectorOnly)
			$arguments.push("--x-vector-only")
		End if 
		If ($model#"")
			$arguments.push("--model"; $model)
		End if 
		If ($cacheFolder#"")
			$arguments.push("--cache-dir"; $cacheFolder)
		End if 
		If ($device#"")
			$arguments.push("--device"; $device)
		End if 
		If ($deviceId#"")
			$arguments.push("--device-id"; $deviceId)
		End if 
		If ($format#"")
			$arguments.push("--format"; $format)
		End if 
		If ($sampleRate>0)
			$arguments.push("--sample-rate"; String($sampleRate))
		End if 
		If ($channels>0)
			$arguments.push("--channels"; String($channels))
		End if 
		If ($bitDepth>0)
			$arguments.push("--bit-depth"; String($bitDepth))
		End if 
		If ($frames>0)
			$arguments.push("--frames"; String($frames))
		End if 
		If ($chunkFrames>0)
			$arguments.push("--chunk-frames"; String($chunkFrames))
		End if 
		If ($seed>0)
			$arguments.push("--seed"; String($seed))
		End if 
		If ($topK>0)
			$arguments.push("--top-k"; String($topK))
		End if 
		If ($temperature>0)
			$arguments.push("--temperature"; String($temperature))
		End if 
		If ($topP>0)
			$arguments.push("--top-p"; String($topP))
		End if 
		If ($repetitionPenalty>0)
			$arguments.push("--repetition-penalty"; String($repetitionPenalty))
		End if 
		If ($duration>0)
			$arguments.push("--duration"; String($duration))
		End if 
		If ($inferenceTimeout>0)
			$arguments.push("--timeout"; String($inferenceTimeout))
		End if 
		If (Not($normalize))
			$arguments.push("--no-normalize")
		End if 
		If ($play)
			$arguments.push("--play")
		End if 
		If ($overwrite)
			$arguments.push("--overwrite")
		End if 
		$result:=This._run($arguments; $timeout)
	End if
	ON ERR CALL("_CaptureError"; ek local)
	$textFile.delete()
	ON ERR CALL($previous; ek local)
	CLI_LastErrors:=Null
	return $result

Function _textFile($folderPath : Text)->$file : 4D.File
	var $previous : Text
	var CLI_LastErrors : Collection
	$previous:=Method called on error(ek local)
	CLI_LastErrors:=Null
	ON ERR CALL("_CaptureError"; ek local)
	If (Is Windows)
		$file:=File($folderPath+"qwen3-tts-text-"+Generate UUID+".txt"; fk platform path)
	Else
		$file:=File($folderPath+"qwen3-tts-text-"+Generate UUID+".txt"; fk posix path)
	End if
	ON ERR CALL($previous; ek local)
	If (CLI_LastErrors#Null)
		$file:=Null
	End if
	CLI_LastErrors:=Null

// Executes a CLI command list and decodes the protocol response. A nonzero
// exit status keeps the available stdout/stderr and adopts the CLI's parsed
// error object when stderr carries one.
Function _run($arguments : Collection; $timeout : Integer)->$result : Object
	var $code; $message; $stderr : Text
	var $decoded : Object
	$result:=This._cli.execute($arguments; $timeout)
	If (Not($result.ok))
		$stderr:=""
		If (Value type($result.stderr)=Is text)
			$stderr:=$result.stderr
		End if
		$decoded:=This._parseJson($stderr)
		If (($decoded#Null) & (Value type($decoded)=Is object))
			If (Value type($decoded.error)=Is object)
				$code:=""
				$message:=""
				If (Value type($decoded.error.code)=Is text)
					$code:=$decoded.error.code
				End if
				If (Value type($decoded.error.message)=Is text)
					$message:=$decoded.error.message
				End if
				If (($code#"") | ($message#""))
					$result.error:=New object("code"; $code; "message"; $message; "stderr"; $stderr)
					If (Value type($decoded.error.details)=Is object)
						$result.error.details:=$decoded.error.details
					End if
				End if
			End if
		End if
		return $result
	End if
	return This._decode($result)

// JSON Parse of arbitrary CLI output with a local error handler.
Function _parseJson($text : Text)->$parsed : Variant
	var $previous : Text
	var CLI_LastErrors : Collection
	$previous:=Method called on error(ek local)
	CLI_LastErrors:=Null
	ON ERR CALL("_CaptureError"; ek local)
	$parsed:=JSON Parse($text)
	ON ERR CALL($previous; ek local)
	If (CLI_LastErrors#Null)
		$parsed:=Null
	End if
	CLI_LastErrors:=Null

// Decodes a successful CLI stdout into the protocol-v1 response object.
// The protocol guard runs in separate If statements: 4D Boolean expressions
// do not safely short-circuit type-sensitive operations.
Function _decode($result : Object)->$decoded : Object
	var $payload : Variant
	var $previous : Text
	var $parseErrors : Collection
	var CLI_LastErrors : Collection
	If (Not($result.ok))
		return $result
	End if
	$previous:=Method called on error(ek local)
	CLI_LastErrors:=Null
	ON ERR CALL("_CaptureError"; ek local)
	$payload:=JSON Parse($result.stdout)
	ON ERR CALL($previous; ek local)
	$parseErrors:=CLI_LastErrors
	CLI_LastErrors:=Null
	If (($parseErrors#Null) | (Value type($payload)#Is object))
		$result.ok:=False
		$result.error:=New object("code"; "invalid_protocol"; "message"; "CLI response must be a JSON object"; "details"; $parseErrors)
		return $result
	End if
	If ((Value type($payload.protocol)#Is real) & (Value type($payload.protocol)#Is longint))
		$result.ok:=False
		$result.error:=New object("code"; "invalid_protocol"; "message"; "Unsupported CLI protocol version")
		return $result
	End if
	If ($payload.protocol#1)
		$result.ok:=False
		$result.error:=New object("code"; "invalid_protocol"; "message"; "Unsupported CLI protocol version")
		return $result
	End if
	$result.value:=$payload
	$decoded:=$result
