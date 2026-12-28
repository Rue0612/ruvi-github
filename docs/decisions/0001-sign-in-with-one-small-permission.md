# 0001. Sign in with one small permission

Accepted, 2026-12-28

**Decision:**
- **The user's own GitHub App, with `Pull requests: write` only.** Its public id is `client_id` in `config.toml`. There is no secret in the program.
- **The device sign-in:** the user types a code on GitHub's page. The page's address is fixed in the program; the one in GitHub's answer is ignored.
- **The plugin checks the App itself.** It keeps no sign-in of an App that has another permission in any installation, and deletes the one it has when the App gets one later. `contents: write` would let the token push and merge.
- **An App that can't be checked is refused:** one that isn't installed yet, or one that can see the account's SSH keys. That permission comes with the sign-in instead of an installation, and a new key could push.
- **The user's last word wins.** A closed window, or a sign-out in another window, ends a sign-in up to the moment it is saved. One never replaces another.
- **Tokens that never end are refused.**
- **`curl` makes the calls,** through Ruvi's filter, to a few addresses that are fixed in the program. It is always `/usr/bin/curl`, with an empty environment and without `.curlrc`. It takes a token by stdin, never as an argument. It follows no redirect.
- **One file, `sign-in.json`,** `0600` in the plugin's data directory, replaced in one step. The token that renews works once, so reading, renewing and saving happen under a file lock.
- **No text of GitHub's is shown** unless it is one of a few names with known characters.

**Why:** the plugin has to be able to open a pull request and must never be able to merge one. A limit that GitHub enforces holds even if the plugin has a bug.

**Limits:**
- The same permission lets the token approve pull requests. GitHub has no smaller one.
- The file isn't encrypted. A keyring needs D-Bus, which the sandbox closes.
- `exec` lets the plugin start other system programs, inside the same sandbox.
- Other account permissions, such as `Gists`, can't push or merge, and the check may not see them.
- Between two uses the App could get more permissions. Each use checks again.
- When Ruvi closes in the moment a sign-in is renewed, the new token can be lost. The user then signs in again.
- `:github sign-out` can't end the access on GitHub: that needs the App's secret. It shows the page that does.

**Rejected:**
- An OAuth App: its smallest permission to open pull requests also pushes.
- A personal token pasted by the user: it lasts longer and is easy to give too much.
- An HTTP library: one more dependency that sees the token, when Ruvi already downloads with `curl`.
- An address, an App id or a `curl` from an environment variable, for tests: it would be a way to send the token elsewhere.
