<!-- Each user-visible change adds one line here, in the same branch. At release this file becomes vX.Y.Z.md. -->
## What's New in vX.Y.Z

One short line: what this release is about.

### ✨ New

- Windows: a one-line install for Flockbook for the Herdr app, `powershell -c "irm https://github.com/minchenlee/flockbook/releases/latest/download/install.ps1 | iex"`.
- Flockbook Chat: a layout can show the chat in the place of a tab's terminals, with a Chat | Terminal switch; each tab keeps its view. In a split tab the chat takes only its agent's pane, and the terminal opens under it when the agent needs you.
- omp: a question it asks (one choice or several, with your own answer) shows as a card you answer in the chat. Forms with other fields are answered in the terminal.
- omp: its approval prompts (allow this tool call? Approve or Deny) show as a card you answer in the chat, and a question asked as the older `questions` list shows as a card too. A call omp draws only in part is answered in the terminal.
- The chat stays at the newest message when its pane changes width, and a long chat no longer shows "This view could not be re-rendered".
- The + button opens a menu on every system: files and photos, paste an image or copied files, commands and skills. Pasting an image works on Windows.
- Code in the chat is monospaced on Linux and Windows too.

### 🔒 Security

### 🐛 Bug Fixes

- omp: a chat resumed after its folder moved, or with an advisor or subagents running, shows its own conversation, not another one from that folder.

### ⚙️ Changes
