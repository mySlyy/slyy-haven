-- One step in the window of Slyy Haven, for scripts/window_check.sh.
-- usage: osascript window.applescript see|click|paste|press <text>
on run {verb, wanted}
	repeat 60 times
		try
			if act(verb, wanted) then return
		on error message number code
			-- Anything else passes: the window may not be there yet.
			if message contains "assistive access" or code is -1743 then error message number code
		end try
		delay 0.5
	end repeat
	error "not found in the window: " & wanted
end run

on act(verb, wanted)
	tell application "System Events"
		set haven to first process whose bundle identifier is "ai.slyy.haven"
		set frontmost of haven to true
		if verb is "press" then
			key code 36 -- Return
			return true
		end if
		repeat with element in (get entire contents of window 1 of haven)
			set elementRole to role of element
			if verb is "see" and elementRole is "AXStaticText" then
				if (value of element as text) contains wanted then return true
			else if verb is "click" and elementRole is "AXButton" then
				if my labels(element) contains wanted then
					click element
					return true
				end if
			else if verb is "paste" and (elementRole is "AXTextField" or elementRole is "AXTextArea") then
				set focused of element to true
				keystroke "a" using command down
				keystroke "v" using command down
				return true
			end if
		end repeat
	end tell
	return false
end act

-- SwiftUI puts a button's text in one of these, depending on the macOS version.
on labels(element)
	set found to ""
	tell application "System Events"
		repeat with attributeName in {"AXTitle", "AXDescription"}
			try
				set found to found & (value of attribute attributeName of element as text) & " "
			end try
		end repeat
	end tell
	return found
end labels
