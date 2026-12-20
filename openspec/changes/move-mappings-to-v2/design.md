# Design

## Lifting by running, not by reading

Mixxx handlers are arbitrary JavaScript (components.js objects, closures, `this`), so reading the text would miss cases or misread them. The lifter runs the real mapping in openDJ's controller host with the app's controls (built once by the engine, then copied for each run):

1. **Observe.** For each message bound to one script function: snapshot the controls, the script's objects (`JSON.stringify` of each prefix object, functions left out) and the next timer; send the probe values; note what was written and read. A handler is plain when every probe wrote at most one control (the same one each time), read nothing but that control, and changed no script object or timer. Handlers that changed script objects are SHIFT or mode buttons: they're remembered.
2. **Propose** a binding for each plain handler: for notes `button`, then none, then `switch`; for CCs none, `invert`, `rot64`, `diff`, `button`.
3. **Check side by side.** Two controllers, original and lifted, get the same messages: every scripted message with its probes, then each SHIFT or mode message pressed, every candidate tried, the mode let go, every candidate tried again. After each message all controls and the MIDI output must match. A mismatch blames the message just sent (if lifted), and the lifted side's controls are set back to the original's so the run goes on. Blamed messages try their next binding; one out of bindings stays a script. The final set must pass a whole run.

What it can't see: a handler that depends on script state no message changes (a setting read at init) or on timing. Both stay correct only if the probes happen to show them; the end-to-end check in the tests loads the written file back and compares every message, not just lifted ones.

## Which row acts

The runtime kept one row per message on a tie, so a Mixxx file with two bindings on a message lost one when read as version 2. Rows with no condition now all act; the rule for conditioned rows is unchanged.
