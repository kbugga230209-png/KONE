# Security

Report vulnerabilities through GitHub's private vulnerability reporting (Security tab, "Report a vulnerability"),
not a public issue. A maintainer must enable that feature in the repository settings.

KONE can run elevated. Of particular interest: command injection, the webview reaching arbitrary registry writes or
program launches, temp cleaning escaping the temp folder, and another user tampering with the backup database
(`%APPDATA%\io.github.kone.app\kone.db`), whose stored values are written back on undo.
