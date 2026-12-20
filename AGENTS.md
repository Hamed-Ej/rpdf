# Agent notes

## Leave the app running for review

When a task changes the running app (UI, theme, icons, rendering, shortcuts),
finish by building and starting the app, and leave it open so the change can be
tested by hand. Do not close that instance during cleanup.

- Build first, then launch the debug binary in the background:
  `Start-Process .\target\debug\rpdf.exe` (from the repo root).
- If the change needs a specific theme or state to be visible, leave the app in
  a state where the difference can be seen (and mention what to try).
- Automated probe runs may stop the instances they start; the final instance
  left for review must stay running.
- Restore `%APPDATA%\rpdf\state.json` if a probe modified it.
