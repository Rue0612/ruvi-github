# ruvi-github

[![CI](https://img.shields.io/github/actions/workflow/status/Rue0612/ruvi-github/ci.yml?branch=main&style=flat-square&label=CI)](https://github.com/Rue0612/ruvi-github/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue?style=flat-square)](./Cargo.toml)

GitHub for [Ruvi](https://github.com/Rue0612/ruvi). It lists the open pull requests of your project, for you to read them in Ruvi. When you accept a review, it also opens the pull request for you, without a click on GitHub. And when you finish reading one, it can send your notes there as a comment.

> **Early stage:** there is no release yet, and it needs a Ruvi newer than 0.6.0. It was never tried with the real GitHub. Linux only.

## What it can and can't do

- **It never sees your code,** and can't read your project. Ruvi pushes, with your own key, and gets the code of a pull request by itself.
- **It learns which repository your project is,** as `owner/name`, when you list its pull requests, send a review to one, or comment on one. GitHub gets the same name.
- **It opens a pull request only when Ruvi asks,** after your yes to the title, the text and where it goes. Ruvi pushes the code first. It never changes one that is open.
- **It sends your notes only when Ruvi asks,** after you saw the whole comment and said yes. It learns the notes, with the files and lines they are about.
- **It can't push or merge.** The sign-in is of a GitHub App of your own, with one permission: `Pull requests`. The plugin refuses an App that has another repository permission, such as `Contents`, or that can see your account's SSH keys.
- **What that permission still allows,** because GitHub has no smaller one: open, edit, close, comment on and approve pull requests, dismiss reviews, ask for reviewers, lock a conversation and change labels, in the repositories you pick. The plugin does two of them: it opens one, and it comments on one. It never approves: no address it calls can do that.
- **It reaches only `github.com` and `api.github.com`,** through Ruvi's filter, and only after you list pull requests, send a review or send your notes.
- **The sign-in stays in this plugin.** It is in `~/.local/share/ruvi/plugin-data/ruvi-github/sign-in.json`, a file only your user can read, in a folder that Ruvi closes to other plugins and to the agents it runs. It is not encrypted: a program that runs as you, outside a sandbox, can read it.

## Install

It needs Ruvi, [bubblewrap](https://github.com/containers/bubblewrap) and `/usr/bin/curl`.

To list the pull requests of public repositories, step 2 is enough, without `client_id`. A sign-in also lists those of private repositories, opens pull requests and sends your notes, and GitHub takes more questions an hour with it.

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
allow   = ["ui", "open-links", "exec", "pull-requests"]
sites   = ["github.com", "api.github.com"]

[plugin.ruvi-github.config]
client_id = "Iv23..."   # your App's Client ID, only to sign in
```

`exec` is for `curl`, which makes the calls.

## Use

| Command | Does |
| :--- | :--- |
| `:github pulls` | Lists the open pull requests of the project, the last changed first, up to 100. `Enter` reads one (`:help pull-requests` in Ruvi) |
| `:github sign-in` | Shows a code to type on GitHub's page. `o` opens the page, and `Esc` cancels |
| `:github status` | Checks the sign-in with GitHub, and says who is signed in |
| `:github sign-out` | Deletes the sign-in from this computer. GitHub keeps the access until you revoke it on [its page](https://github.com/settings/apps/authorizations), which the plugin offers to open |

Type the code only on `github.com/login/device`, and only when you started the sign-in yourself.

Run `:github sign-out` before you remove the plugin: Ruvi keeps the files of a plugin it removes.

The sign-in renews itself, and ends when it isn't used for 6 months.

### Opening a pull request

There is no command for it. Accept a review in Ruvi, in a project on GitHub, and answer `y` to its question, which says `Opened by: ruvi-github` (`:help open-pull-request` in Ruvi). The message at the end has the number and the address.

Without a sign-in, or when something fails, Ruvi says why and opens GitHub's page filled in. The code is there by then, so nothing is lost. When the App isn't in the repository, add it on [its page](https://github.com/settings/installations).

### Sending your notes

There is no command for this either. Read a pull request in Ruvi, write what needs a change with `n`, and at the end choose `Send the notes to GitHub…`. Ruvi shows the whole comment before it goes (`:help read-pull-request` in Ruvi). It needs a sign-in, and the App in that repository.

## Development

`./scripts/check.sh` runs what CI runs. The design is in [docs/decisions](./docs/decisions).

**Before the first release,** with a real sign-in in a test repository, GitHub must refuse each of these to the plugin's token: merge, automatic merge, the merge queue, a push, creating a file, bringing the base branch into a pull request, and adding an SSH key. GitHub's documentation doesn't say it for automatic merge.

**Release:** bump `version` in `Cargo.toml` and `ruvi-plugin.toml`, merge, then push a signed tag like `v0.1.0`.

## License

[Apache-2.0](./LICENSE-APACHE) or [MIT](./LICENSE-MIT), at your option.
