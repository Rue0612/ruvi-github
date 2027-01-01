# 0004. Send the notes as one comment

Accepted, 2026-12-28

**Decision:** the plugin answers one more question of Ruvi's (Ruvi decision 0162), `pull-request/comment`, and adds the text it gets as one comment to that pull request.
- **Only Ruvi starts it,** after the user saw the whole text and said yes. No command of the plugin writes a comment.
- **Never a review.** It calls `issues/{number}/comments`, which can only comment. GitHub's other address, `pulls/{number}/reviews`, also approves, and a test checks that no address of the plugin has it.
- **Asked once.** A second try could add a second comment, so an error goes back to Ruvi, which tells the user to look at the page.
- **The text isn't changed or cut.** Ruvi doesn't offer to send one over GitHub's limit.
- **The sign-in is checked before each one,** as decision 0001 asks, and the file stays locked until GitHub answers. The App needs nothing new: `Pull requests` on `Read and write` is enough for a comment.

**Why:** the user's notes reach the author without copying them by hand, and the plugin still can't push, merge or see code.

**Limits:**
- It is now the second call that changes something on GitHub, so decision 0003 is no longer right when it says that there is only one.
- When GitHub's answer doesn't arrive, nobody knows whether the comment is there.

**Rejected:**
- Comments beside the lines: they go through a review, whose call can also approve.
- Look for the same comment before sending: it reads what others wrote, for a case that the page shows at once.
