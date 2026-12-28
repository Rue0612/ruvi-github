# ruvi-github

[![CI](https://img.shields.io/github/actions/workflow/status/Rue0612/ruvi-github/ci.yml?branch=main&style=flat-square&label=CI)](https://github.com/Rue0612/ruvi-github/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue?style=flat-square)](./Cargo.toml)

GitHub for [Ruvi](https://github.com/Rue0612/ruvi). When you accept a review, it will open the pull request for you, without a click on GitHub.

> **Early stage:** there is no release yet. For now it signs in and nothing else; opening pull requests comes next. Linux only.

## What it can and can't do

- **It never sees your code,** and can't read your project. Ruvi pushes, with your own key.
- **It can't push or merge.** The sign-in is of a GitHub App of your own, with one permission: `Pull requests`. The plugin refuses an App that has another repository permission, such as `Contents`, or that can see your account's SSH keys.
- **What that permission still allows,** because GitHub has no smaller one: open, edit, close, comment on and approve pull requests, dismiss reviews, ask for reviewers, lock a conversation and change labels, in the repositories you pick. The plugin does none of this yet.
- **It reaches only `github.com` and `api.github.com`,** through Ruvi's filter, and only after you list them.
- **The sign-in stays in this plugin.** It is in `~/.local/share/ruvi/plugin-data/ruvi-github/sign-in.json`, a file only your user can read, in a folder that Ruvi closes to other plugins and to the agents it runs. It is not encrypted: a program that runs as you, outside a sandbox, can read it.

## Install

It needs Ruvi, [bubblewrap](https://github.com/containers/bubblewrap) and `/usr/bin/curl`.

### 1. Create your GitHub App

Once, on [github.com/settings/apps/new](https://github.com/settings/apps/new):

1. **GitHub App name:** any free name, such as `ruvi-<your name>`.
2. **Homepage URL:** `https://github.com/Rue0612/ruvi-github`.
3. Keep **Expire user authorization tokens** on, if it is there.
4. Turn **Enable Device Flow** on.
5. Under **Webhook**, turn **Active** off.
6. Under **Permissions**, **Repository permissions**, set **Pull requests** to **Read and write**. GitHub adds **Metadata: Read-only** by itself. Leave everything else on **No access**, also under **Organization** and **Account permissions**.
7. **Where can this GitHub App be installed?** **Only on this account**.
8. Press **Create GitHub App**, and copy the **Client ID** at the top. It is public, not a password. You don't need a client secret or a private key.
9. On the left, **Install App**, **Install**, **Only select repositories**, and pick them.

### 2. Add the plugin

In `~/.config/ruvi/config.toml`, then run `ruvi --sync`:

```toml
[plugin.ruvi-github]
url     = "https://github.com/Rue0612/ruvi-github"
version = "0.1"
allow   = ["ui", "open-links", "exec"]
sites   = ["github.com", "api.github.com"]

[plugin.ruvi-github.config]
client_id = "Iv23..."   # your App's Client ID
```

`exec` is for `curl`, which makes the calls.

## Use

| Command | Does |
| :--- | :--- |
| `:github sign-in` | Shows a code to type on GitHub's page. `o` opens the page, and `Esc` cancels |
| `:github status` | Checks the sign-in with GitHub, and says who is signed in |
| `:github sign-out` | Deletes the sign-in from this computer. GitHub keeps the access until you revoke it on [its page](https://github.com/settings/apps/authorizations), which the plugin offers to open |

Type the code only on `github.com/login/device`, and only when you started the sign-in yourself.

Run `:github sign-out` before you remove the plugin: Ruvi keeps the files of a plugin it removes.

The sign-in renews itself, and ends when it isn't used for 6 months.

## Development

`./scripts/check.sh` runs what CI runs. The design is in [docs/decisions](./docs/decisions).

**Before the first release,** with a real sign-in in a test repository, GitHub must refuse each of these to the plugin's token: merge, automatic merge, the merge queue, a push, creating a file, bringing the base branch into a pull request, and adding an SSH key. GitHub's documentation doesn't say it for automatic merge.

**Release:** bump `version` in `Cargo.toml` and `ruvi-plugin.toml`, merge, then push a signed tag like `v0.1.0`.

## License

[Apache-2.0](./LICENSE-APACHE) or [MIT](./LICENSE-MIT), at your option.
