# Agent Git workflow

- Never commit work directly on `main`. Start from the latest `main` and create a task branch before making commits.
- Keep commits conventional and group related changes into small, focused commits.
- Push the task branch and open a simple pull request targeting `main` when the user asks for commits or a PR.
- Do not push commits directly to `main` or merge a pull request unless the user explicitly asks.
- Preserve unrelated workspace changes; stage only files relevant to the task.
- Never attribute commits, pull requests, release notes, or other project work to the agent. Do not add an agent name or `Co-authored-by` trailer; use the user's configured Git identity and describe the work without claiming agent authorship.
