# The application chrome around the documents: the window title, the tab
# strip and the Active Bars (#2059).

## Window title

# The main window's title. $version is the Signex version number; $count is
# how many documents have unsaved changes. While any are unsaved, the title
# starts with a dot.
chrome-window-title = { $count ->
        [0] { -brand-name } { $version }
       *[other] • { -brand-name } { $version } — { $count } unsaved
    }

## Title bar

# The title-bar pill counting the documents with unsaved changes, left of the
# theme toggle. $count is at least 1; at 0 the pill is not shown.
chrome-unsaved-pill = { $count } unsaved
# Hover text of the unsaved pill. A click on the pill saves everything.
chrome-unsaved-pill-tooltip = { $count ->
        [one] 1 document has unsaved changes. Click to save all.
       *[other] { $count } documents have unsaved changes. Click to save all.
    }

## Tab strip

# The note under the file path in the hover card of a document tab whose
# sheet was written by a newer Signex.
chrome-tab-read-only-tooltip = Read-only: written by a newer { -brand-name }. Edit it in that version.
# Placeholder of the field at the right of the tab strip that filters the
# open tabs by name or kind code.
chrome-tab-find-placeholder = Find a tab…
# Hover text of the cross that empties the Find a tab field.
chrome-tab-find-clear = Clear the filter

## Schematic Active Bar: the hover text of each button

chrome-active-bar-selection-filter = Selection Filter
chrome-active-bar-move = Move / Transform
chrome-active-bar-select = Select
chrome-active-bar-align = Align
chrome-active-bar-wiring = Wiring
chrome-active-bar-power-port = Power Port
chrome-active-bar-harness = Harness
chrome-active-bar-sheet-symbol = Sheet Symbol
chrome-active-bar-port = Port / Connector
chrome-active-bar-directives = Directives
chrome-active-bar-text = Text
chrome-active-bar-drawing-tools = Drawing Tools
chrome-active-bar-net-color = Net Color
# A button whose tool is planned but not built yet; $name is the button's
# hover text from above; the note after the dash is menu-planned-tooltip.
chrome-active-bar-planned-tooltip = { $name } — { menu-planned-tooltip }
# The button at the end of a bar too wide for its canvas; it opens the menu
# of the tools that do not fit.
chrome-active-bar-more = More Tools
# The same button while the armed tool is in its menu; $name is that tool's
# hover text.
chrome-active-bar-more-armed = More Tools — { $name }

## The corner-mode pill shown while drawing a wire or a bus

chrome-active-bar-corner-90 = 90°
chrome-active-bar-corner-45 = 45°
# The wire may leave at any angle.
chrome-active-bar-corner-any = Any

## Page tabs: document tabs that show one of a project's pages (#2523)

# A page tab's title: the project's name, then the page's own name, e.g.
# "sensor-node — Layer Stack". $project is the project name as the user
# wrote it; $page is the page name below or another catalog page name.
chrome-page-tab-title = { $project } — { $page }
# The page name of the Project tab (Project ▸ Project Options…).
chrome-page-tab-project = Project
