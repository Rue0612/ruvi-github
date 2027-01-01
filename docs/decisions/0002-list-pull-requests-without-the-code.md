# 0002. List pull requests without the code

Accepted, 2026-12-29

**Decision:** `:github pulls` has Ruvi show the open pull requests of the project, and the plugin only answers what GitHub lists.
- **Ruvi asks and draws.** The plugin sends `pull-request/browse`. Ruvi finds the repository in the project's `origin`, sends `pull-request/list` with `owner/name`, and shows the answer. The plugin still can't read the project.
- **No code goes through the plugin.** It gives numbers, titles, texts, authors, bases and commits. Ruvi gets the code from GitHub by itself (Ruvi decision 0090).
- **It works without a sign-in,** for public repositories. With one, the list also has private repositories.
- **A sign-in is checked before each list,** as decision 0001 asks. An App that got more permissions ends the sign-in and there is no list. A sign-in of another App isn't sent.
- **One new address,** `api.github.com/repos/{owner}/{name}/pulls`. The name is the only part that isn't fixed: two parts of letters, digits, `-`, `_` and `.`, never `.` or `..`. No redirect is followed, so a renamed repository gives a message.
- **One call, 100 pull requests at most,** the last changed first. The answer says when there may be more.
- **Bounded:** 32 MiB from GitHub, and 8 MiB to Ruvi. Each text has its own share of that, about 70 KiB, so long ones take no room from the others. One that was cut says so.
- **A sign-out still has the last word:** the file stays locked while a list uses the token, so a sign-out in another window waits for the answer.
- **Two changes to decision 0001:** one address is no longer fixed, and texts of GitHub's are now shown, by Ruvi, which marks their hidden characters.

**Why:** the token and the network stay in this sandbox, and the code and the screen stay in Ruvi.

**Limits:**
- Without a sign-in, GitHub takes 60 questions an hour from an address, shared by everyone behind it.
- Ruvi shows what the plugin says about a title or a base. Ruvi compares the code with that base and always shows its name.

**Rejected:**
- Let the plugin draw the list: it would learn the repository only by reading the project, and each plugin would have its own keys and look.
- GraphQL, which can leave out what isn't used: it needs a sign-in, also for public repositories.
- Follow redirects: a token could be sent to another address.
