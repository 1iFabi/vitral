# For AI agents

Read [CONTRIBUTING.md](CONTRIBUTING.md) before you change code or write an issue or a pull request, and follow it. The points most often missed:

- Start from `dev` and send the pull request to `dev`, never to `main`: `gh pr create --base dev`.
- The title of a pull request starts with `Feature:`, `Style:`, `Fix:`, `Performance:`, `Translation:` or `Docs:`. One kind of change per pull request.
- Use `.github/pull_request_template.md` as the body and fill in every part. `gh pr create --body` does not add it for you.
- Never say something was built, tested or seen if it was not. Write what is left to check.
- Do not run `cargo fmt`, reformat, rename or bump the version on the way.
- Each new text goes in both `shell/crates/core/src/es.txt` and `fr.txt`.
- Do not publish anything (issue, pull request, comment) unless your person asked for it.
