## ADDED Requirements

### Requirement: Scrolling repaints cleanly
While the user scrolls the history, every frame SHALL show the same pixels as a full redraw of that frame: no day header, row or icon left cut off, overlapped or drawn at an old position, on macOS, Windows and Linux, in light and dark themes.

#### Scenario: Day header passes the middle of the list
- **WHEN** the user scrolls the history in small steps so that a day header moves through the visible list
- **THEN** the header and its total are drawn whole at each step, like in a full redraw

#### Scenario: Windows keeps the last frame
- **WHEN** the window system keeps the last frame and the app repaints only the parts that changed (Windows, X11)
- **THEN** each scrolled frame matches a full redraw of it
