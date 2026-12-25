## ADDED Requirements

### Requirement: Collect All and Save
openDJ Studio SHALL offer Collect All and Save, which copies every audio file the set plays into a `Media` folder beside the set file, unless it is there already, then saves the set naming the copies and opens it again. It SHALL cover audio clips on the Session, the Arrangement and take lanes, frozen tracks' renders, Simpler and Drum Rack samples, reverb rooms, amp captures and cabinet responses. Files with the same content SHALL be copied once. Two different files with the same name SHALL both be kept. Each copy SHALL be compared with its source before the set names it, and a copy that differs SHALL be removed and reported. The source files SHALL NOT be moved, changed or deleted. A file that can't be found SHALL be reported by name and left named as it was. Before copying, Studio SHALL say how many files and how much space the copies take, and that the set opens again afterwards with its undo history cleared.

#### Scenario: A set with samples from three folders
- **WHEN** the user picks File › Collect All and Save on a saved set whose clips and Drum Rack play files from three folders elsewhere on the disk
- **THEN** Studio says how many files and how many megabytes it will copy, and after the user agrees the files are in `Media` beside the set, the set plays as before, and the three folders are unchanged

#### Scenario: The same loop used twice
- **WHEN** two clips play the same file, or two files with the same audio under different names
- **THEN** `Media` holds that audio once and both clips play it

#### Scenario: A missing file
- **WHEN** one of the set's files can't be found
- **THEN** the rest are collected, the status line names the missing file, and that clip still names where the file used to be

#### Scenario: A set never saved
- **WHEN** the user picks Collect All and Save on a set that has no file yet
- **THEN** Studio asks where to save it first

### Requirement: Sets that travel
A set file SHALL name each file in its `Media` folder by its place there, marked as such, so that the set and its `Media` folder open whole after being moved, renamed or copied to another computer or operating system. Every other file SHALL be named by its full path, and a full path written on another operating system SHALL NOT be read as a place in the set's folder. A marked place SHALL NOT reach outside the set's folder. Set files that name nothing in `Media` SHALL stay readable by earlier versions of Studio.

#### Scenario: Moving a collected set
- **WHEN** the user collects a set, copies the set file and its `Media` folder to another disk and opens the set there
- **THEN** every clip and sample plays from the copied folder and nothing is reported missing

#### Scenario: A set that was never collected
- **WHEN** the user saves a set whose samples sit beside it in the same folder, without collecting
- **THEN** the file names them by full path as before, and an earlier version of Studio opens it

### Requirement: Export options
Export Audio SHALL ask what to write: the mix, each track on its own (stems), or both; and how: WAV at 16-bit, 24-bit or 32-bit float, or FLAC at 16 or 24-bit, with dither offered for 16 and 24-bit. Each stem SHALL hold one track that sounds in the mix, through its own devices, sends and automation, SHALL start at bar 1 and SHALL be as long as the mix, and SHALL be named after the set and the track. Muted tracks SHALL get no stem.

#### Scenario: Stems for a remix
- **WHEN** the user exports a four-track song as Stems in 24-bit WAV
- **THEN** four files appear, one per track, all the same length, and laid side by side in another app they play in time

#### Scenario: A 16-bit file
- **WHEN** the user exports the mix as 16-bit WAV with dither on
- **THEN** the file is 16-bit and its quiet fade-out ends in a steady low hiss instead of breaking up
