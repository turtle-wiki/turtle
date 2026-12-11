# A Backup Target's access token is sealed with a key from the environment and never given back

A Backup Target (#229) writes the Workspace's content to a Git repository by itself, once a day. So Turtle has to hold a credential that lets it write there, between runs and across restarts. It is the first secret a person gives Turtle through the app rather than through the environment, as the SMTP password and the Identity Provider's client secret are given. The maintainer decided (#229, question 2) that it is kept encrypted in the database, with a key from the environment.

- **Sealed with `TURTLE_SECRET_KEY`.** The setting holds 32 random bytes in base64 (`openssl rand -base64 32`). The token is sealed with ChaCha20-Poly1305 (`ring`, which Turtle already builds for TLS), with a fresh random nonce each time and the Backup Target's ID as associated data, so a sealed token copied into another row does not open. The row holds `v1:` and the nonce with the sealed token in base64; the prefix lets a later way of sealing be told from this one. A value of the setting that is no such key stops Turtle at start, rather than have it seal with a key the operator did not mean.
- **Never given back.** No operation returns the token: `list_backup_targets` and every other answer say only whether one is set, so it reaches no browser, log, Export or MCP answer after it was typed. To change it, a Workspace Admin enters a new one. A new repository address never keeps the old token, so it is not sent to a host it was not made for.
- **Reaches `git` in its environment only**, as an HTTP header (`GIT_CONFIG_KEY_n`/`GIT_CONFIG_VALUE_n`): never on its command line, which other users of the server can read, and never in the address, which `git` prints.

## When the key is not set, or is lost

- **Not set:** Turtle runs as before. A Backup Target can still be set up without a token, for a repository that needs none, such as one on Turtle's own disk; saving a token is refused with a message saying whoever runs Turtle has to set `TURTLE_SECRET_KEY`, and the settings screen says so beside the field.
- **Lost or changed:** a token sealed with another key does not open. The run writes nothing and records `token_unreadable`, which the settings screen shows as "enter the token again"; entering it seals it with the key there is now. Turtle also says at start when a Backup Target keeps a token that does not open: no key is set, or another key than the one it was sealed with. Nothing else is lost: the token is the only thing sealed, and a new one is made at the Git host in a minute.
- **No rotation.** Changing the key makes every sealed token unreadable until it is entered again. With one token per Workspace that is cheaper than keeping old keys.
- **Restoring a Backup** (`turtle backup`) on another server needs the same key for the token to keep working; without it, the token is entered again.

## Considered Options

- **Plain text in the database, write-only**, as first built: simplest, but a copy of the database, or of a Backup, gives the token away. Not chosen by the maintainer.
- **A key file in the data directory**: beside the database it protects nothing a copy of the data directory does not also give.
- **Only in the environment** (`TURTLE_BACKUP_GIT_TOKEN`): nothing at rest in Turtle, but a customer of a hosted Turtle, whom this feature is for, could not set it.
- **AES-GCM instead of ChaCha20-Poly1305**: equally sound; ChaCha20-Poly1305 needs no hardware support to be fast and safe, and both are in `ring`.
- **An SSH deploy key Turtle makes** (#332): nothing secret is typed, and the key can write to one repository only. It would be sealed the same way.

## Consequences

The operator of a Turtle that backs up with a token keeps `TURTLE_SECRET_KEY` as safe as the database, and apart from it: in the environment, a secret store or a file the container reads, never in the data directory. A database or a Backup alone no longer gives the token away. The documentation still asks for a token that can write to the backup repository and nothing else.

The next secret people give Turtle through the app is sealed with the same key, with its own associated data.
