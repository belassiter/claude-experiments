# Project Rules for Tune Everything

You are working on the Tune Everything project. You must adhere to the following strictly, without requiring input from the user:

## Behavior
*   Add automated tests for any new features or bug fixes. If reasonable, add a test that fails before fixing a bug.
*   Never output code that breaks the `npm run verify` chain.
*   Only use my native replace_string_in_file or create_file visual editor tools, which are much safer. Do not use brittle shell scripts (like node -e, sed, or PowerShell string replacement) to modify files.

## The "Definition of Done" Protocol
Before telling the user a task is complete, you MUST perform these 3 steps in order (or run the `npm run verify` shortcut):

1.  **LINT**: Run `npm run lint` (and `npm run lint -- --fix` if needed).
2.  **TEST**: Run `npm test`. All tests must pass.
3.  **BUILD**: Run `npm run build` (This compiles the code but does *not* create the Windows executable).

## Documentation
*   You must maintain `copilot_journal.md` in the root folder.
*   After the verification steps pass, add an entry to the journal with the user's verbatim prompt (no paraphrasing), summarizing the changes, and a list of files changes.. Include the date and time for each entry, and add new entries to the top of the file.
