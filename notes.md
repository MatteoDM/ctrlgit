
### Changed
- Syntax colours of long files and diffs come several times sooner: the first lines are
  coloured within about a tenth of a second, and a document of more than 1,000 lines is
  coloured on the other cores too (1.4–2.6× faster on a 4-core laptop, the same colours).
- Opening a conflict, a refresh and a diff look at git's configuration files once instead of
  once per read: opening a conflict opens 7 files instead of 63, a full refresh 7 instead of
  70, which matters on Windows machines whose antivirus inspects every file opened. A change
  to those files made outside CtrlGit is still seen by the next action.

