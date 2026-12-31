# For AI agents

Read [CONTRIBUTING.md](CONTRIBUTING.md) before you change code or write an issue or a pull request, and follow it. The points most often missed:

- Start from `dev` and send the pull request to `dev`, never to `main`: `gh pr create --base dev`.
- The title of a pull request starts with `Feature:`, `Style:`, `Fix:`, `Performance:`, `Translation:` or `Docs:`. One kind of change per pull request.
- Use `.github/pull_request_template.md` as the body and answer each part. `gh pr create --body` does not add it for you.
- Test and build from `shell`: `cargo test --locked --workspace --profile fast`, then `cargo build --locked --profile fast`.
- Never start the built program without `--home`: it may open the installer and close the Vitral your person is using. To look at it: `vitral-shell.exe --home <an empty folder> --try`, and `--home <the same folder> --quit` to close it. It appears on their screen, so tell them first.
- Never say something was built, tested or seen if it was not. Write what is left to check.
- Do not run `cargo fmt`, reformat, rename or bump the version on the way.
- Each new text goes in both `shell/crates/core/src/es.txt` and `fr.txt`, or a test fails.
- Do not publish anything (issue, pull request, comment) unless your person asked for it.
