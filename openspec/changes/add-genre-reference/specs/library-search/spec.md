## ADDED Requirements

### Requirement: Main genre filter
Search SHALL take the term `family:=<parent>`, matching the tracks whose genre has that parent genre in the genre table, however the genre is written, when the search runs. The filter bar SHALL offer a Main genre chip under "+" that lists the library's parent genres with their track counts and adds that term; with a main genre picked, the Genre chip SHALL list only the genres under it. A genre the table doesn't know SHALL have no main genre.

#### Scenario: Pick a main genre
- **WHEN** the library has 120 "Deep House" and 80 "Tech House" tracks and the DJ picks House on the Main genre chip
- **THEN** the list shows all 200, with any tracks whose genre is "House" itself, and the Genre chip lists Deep House 120 and Tech House 80

#### Scenario: A saved smart list
- **WHEN** a smart list holds `family:=House` and a track tagged "Jackin House" is added to the library
- **THEN** the list shows it without being edited
