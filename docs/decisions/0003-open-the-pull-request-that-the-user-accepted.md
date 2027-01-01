# 0003. Open the pull request that the user accepted

Accepted, 2026-12-28 (Rue)

**Decision:** the plugin answers two more questions of Ruvi's (Ruvi decision 0161): `pull-request/open` and `pull-request/state`.
- **Only Ruvi starts it,** after the user's yes to the whole title, text and destination, and after it pushed the branch with the user's own key. No command of the plugin opens a pull request.
- **Only for a branch that Ruvi makes,** `ruvi/` and then letters, digits and `-`. It is part of an address, so anything else is refused before a call.
- **An open one of that branch is the answer.** Ruvi may ask twice, and the user may have edited the text, so nothing in it changes. One into another base is no answer, because the user said yes to this one: the message names it.
- **GitHub's list is checked again.** GitHub leaves out a filter that it doesn't understand, and a copy of the repository can have a branch with the same name. Only pull requests of this branch in this repository count.
- **The sign-in is checked before each one,** as decision 0001 asks, and the file stays locked until GitHub answers. Without a sign-in nothing is sent, and the message names `:github sign-in`.
- **How one stands can be asked without a sign-in,** in a public repository, like the list. An open one comes first, then the newest.
- **Two new addresses,** both under `api.github.com/repos/{owner}/{name}/pulls`. One reads, one opens. It is the first call that changes anything on GitHub, and the only one.
- **The text goes to `curl` by stdin,** like the token, as JSON whose quotes can't end and that never names a file.
- **A text over GitHub's 65,536 characters is cut** at the end of a line, and says so.
- **No text of GitHub's errors is shown.** A repository that the App can't reach has a message with the page where the user adds it.

**Why:** no click is left on GitHub, and the plugin still can't push, merge or see code.

**Limits:**
- A branch name that was used before, and deleted after its merge, can be found again. Then an old pull request can answer for a new branch that has none yet.
- GitHub's list can be a moment behind. A second question then gets a refusal from GitHub, after which the plugin looks once more.

**Rejected:**
- A `:github open` command: the plugin knows neither the project nor what the user accepted.
- Ask for more permissions to see the code, or to push: an App with those could merge.
- Change the text of an open pull request: the user may have edited it.
