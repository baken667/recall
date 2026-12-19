# Security

Please report vulnerabilities privately through **Security → Report a vulnerability** in this repository, not in a
public issue. Include the steps to reproduce.

Recall is in early development. Only the latest version gets fixes.

## What to know when running a server

- Whoever can read the bucket can read every page, and can sign cookies. Keep its keys private.
- Anyone with a shared link has the access it gives, until it expires or is removed.
- Blocking a person or changing a role takes up to 30 seconds to reach other instances of the server.
- Do not expose the test sign-in provider from `crates/server/examples`.
