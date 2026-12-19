//%attributes = {"invisible":true}
var DEMO_StatusFile : 4D.File
var DEMO_Phase : Text
var DEMO_PreviousHandler : Text
var $errors : Collection
$errors:=Last errors
ON ERR CALL(DEMO_PreviousHandler; ek local)
DEMO_StatusFile.setText(JSON Stringify(New object("success"; False; "finished"; False; "phase"; DEMO_Phase; "errors"; $errors)))
QUIT 4D
