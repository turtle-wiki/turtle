//! Opens the SQLite database (ADR-0004) and brings its schema up to date.

use anyhow::Context;
use rusqlite::Connection;
use std::path::{Path, PathBuf};

/// Where the database lives in the data directory. Creates the directory if
/// this is the first start.
pub fn database_in(data_dir: &Path) -> anyhow::Result<PathBuf> {
    std::fs::create_dir_all(data_dir)
        .with_context(|| format!("creating the data directory {}", data_dir.display()))?;
    Ok(data_dir.join(DATABASE_FILE))
}

/// The database in a data directory, if there is one: for what works on
/// a Turtle that has been started before and must not make a new one.
pub fn existing_database_in(data_dir: &Path) -> Option<PathBuf> {
    Some(data_dir.join(DATABASE_FILE)).filter(|path| path.is_file())
}

const DATABASE_FILE: &str = "turtle.db";

/// Added to the database's file name for the copy of it kept before an
/// update: `turtle.db.before-update`.
const BEFORE_UPDATE: &str = "before-update";

/// Where the copy of this database lies that Turtle keeps before an update
/// changes it: beside it, so it is found and has the room the database has.
pub fn copy_before_update_of(path: &Path) -> PathBuf {
    with_added_extension(path, BEFORE_UPDATE)
}

fn with_added_extension(path: &Path, extension: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".");
    name.push(extension);
    PathBuf::from(name)
}

/// Writes the database as it is at this moment into the file `into`, which
/// must not exist yet. SQLite writes it itself, from one read of the
/// database, so the file is whole whatever Turtle writes meanwhile; a copy
/// of the file of a database in use is not. What it writes is one file,
/// with nothing in a write-ahead log beside it.
pub fn write_copy(path: &Path, into: &Path) -> anyhow::Result<()> {
    let db = Connection::open(path).with_context(|| format!("opening {}", path.display()))?;
    write_copy_of(&db, into)
}

fn write_copy_of(db: &Connection, into: &Path) -> anyhow::Result<()> {
    // SQLite takes a name that starts with `file:` for a URI, and a
    // relative path can; an absolute one cannot.
    let into = std::path::absolute(into).with_context(|| format!("finding where {} is", into.display()))?;
    let name = into.to_str().with_context(|| format!("{} is not a name SQLite can write to", into.display()))?;
    db.execute("VACUUM INTO ?1", [name]).with_context(|| format!("writing the database to {}", into.display()))?;
    Ok(())
}

/// Keeps the database as it is, before an update changes it, in
/// `copy_before_update_of`: the way back to the Release that wrote it, which
/// refuses the database once it is updated. Only this one copy is kept. It
/// is written beside its place first, so the copy from the update before
/// stays until this one is whole.
fn keep_copy_before_update(db: &Connection, path: &Path) -> anyhow::Result<()> {
    let copy = copy_before_update_of(path);
    let partial = with_added_extension(&copy, "partial");
    let written = remove_if_there(&partial)
        .map_err(anyhow::Error::new)
        .and_then(|()| write_copy_of(db, &partial))
        .and_then(|()| std::fs::rename(&partial, &copy).with_context(|| format!("moving {} into place", partial.display())));
    if written.is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    written.with_context(|| {
        format!(
            "Turtle keeps a copy of the database before an update changes it, and could not write it to {}. The database is as it was. Make room, or let Turtle write to its data directory, and start it again.",
            copy.display()
        )
    })?;
    println!("Kept the database as it was before this update in {}.", copy.display());
    Ok(())
}

fn remove_if_there(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Schema changes, applied in order on start. The database remembers how many
/// it has seen, so a migration is never edited once released: add a new one.
/// A migration is known by its position alone. When two branches each add
/// one, whoever merges second moves theirs after the other's.
const MIGRATIONS: &[&str] = &[
    // Databases written by the first slice already have this table.
    "CREATE TABLE IF NOT EXISTS pages (id TEXT PRIMARY KEY, state BLOB NOT NULL)",
    "CREATE TABLE members (
         id TEXT PRIMARY KEY,
         email TEXT NOT NULL UNIQUE,
         name TEXT NOT NULL,
         password_hash TEXT NOT NULL,
         workspace_admin INTEGER NOT NULL,
         created_at INTEGER NOT NULL
     );
     CREATE TABLE sessions (
         id TEXT PRIMARY KEY,
         member_id TEXT NOT NULL REFERENCES members (id) ON DELETE CASCADE,
         created_at INTEGER NOT NULL,
         expires_at INTEGER NOT NULL
     );",
    // An Area's tree hangs from a root node without a parent. Grants are given
    // on nodes, so a Subtree can later carry its own (Inheritance).
    "CREATE TABLE areas (
         id TEXT PRIMARY KEY,
         name TEXT NOT NULL,
         created_at INTEGER NOT NULL
     );
     CREATE TABLE nodes (
         id TEXT PRIMARY KEY,
         area_id TEXT NOT NULL REFERENCES areas (id) ON DELETE CASCADE,
         parent_id TEXT REFERENCES nodes (id) ON DELETE CASCADE,
         kind TEXT NOT NULL,
         created_at INTEGER NOT NULL
     );
     CREATE UNIQUE INDEX one_root_per_area ON nodes (area_id) WHERE parent_id IS NULL;
     CREATE INDEX nodes_by_parent ON nodes (parent_id);
     CREATE TABLE grants (
         node_id TEXT NOT NULL REFERENCES nodes (id) ON DELETE CASCADE,
         holder TEXT NOT NULL,
         role TEXT NOT NULL CHECK (role IN ('read', 'write', 'admin')),
         PRIMARY KEY (node_id, holder)
     );",
    // Pages and Folders are nodes too. Siblings are kept in the order of
    // their position; titles need not be unique. A Page's content stays in
    // `pages`, under the ID of its node.
    "ALTER TABLE nodes ADD COLUMN title TEXT NOT NULL DEFAULT '';
     ALTER TABLE nodes ADD COLUMN position INTEGER NOT NULL DEFAULT 0;
     CREATE INDEX nodes_in_order ON nodes (parent_id, position);",
    // A deactivated Member keeps their account but cannot sign in. Links for
    // invitations and password resets are stored by a digest of their secret,
    // and deleted once used.
    "ALTER TABLE members ADD COLUMN deactivated_at INTEGER;
     CREATE TABLE single_use_links (
         id TEXT PRIMARY KEY,
         kind TEXT NOT NULL CHECK (kind IN ('invitation', 'password_reset')),
         email TEXT,
         member_id TEXT REFERENCES members (id) ON DELETE CASCADE,
         created_at INTEGER NOT NULL,
         expires_at INTEGER NOT NULL
     );",
    // A Token is stored by a digest of its value. One limited to chosen Areas
    // lists them in `token_areas`; `all_areas` keeps a Token whose Areas were
    // all deleted from reaching every Area instead of none.
    "CREATE TABLE tokens (
         id TEXT PRIMARY KEY,
         member_id TEXT NOT NULL REFERENCES members (id) ON DELETE CASCADE,
         name TEXT NOT NULL,
         secret_digest TEXT NOT NULL UNIQUE,
         read_only INTEGER NOT NULL,
         all_areas INTEGER NOT NULL,
         expires_at INTEGER,
         last_used_at INTEGER,
         created_at INTEGER NOT NULL
     );
     CREATE INDEX tokens_by_member ON tokens (member_id);
     CREATE TABLE token_areas (
         token_id TEXT NOT NULL REFERENCES tokens (id) ON DELETE CASCADE,
         area_id TEXT NOT NULL REFERENCES areas (id) ON DELETE CASCADE,
         PRIMARY KEY (token_id, area_id)
     );",
    // A Version keeps the Page's content as Markdown, which holds everything
    // a Page can say (ADR-0006) and is what Versions are compared by.
    "CREATE TABLE versions (
         page_id TEXT NOT NULL REFERENCES nodes (id) ON DELETE CASCADE,
         number INTEGER NOT NULL,
         markdown TEXT NOT NULL,
         recorded_at INTEGER NOT NULL,
         restored_from INTEGER,
         PRIMARY KEY (page_id, number)
     );
     CREATE TABLE version_authors (
         page_id TEXT NOT NULL,
         number INTEGER NOT NULL,
         member_id TEXT NOT NULL REFERENCES members (id) ON DELETE CASCADE,
         PRIMARY KEY (page_id, number, member_id),
         FOREIGN KEY (page_id, number) REFERENCES versions (page_id, number) ON DELETE CASCADE
     );",
    // An author of a Version may be an Agent acting through a Token of the
    // Member. Its name is kept as it was, so a revoked Token still shows who
    // wrote; '' means the Member themself, because NULL would not keep the
    // key unique.
    "CREATE TABLE version_authors_new (
         page_id TEXT NOT NULL,
         number INTEGER NOT NULL,
         member_id TEXT NOT NULL REFERENCES members (id) ON DELETE CASCADE,
         agent TEXT NOT NULL DEFAULT '',
         PRIMARY KEY (page_id, number, member_id, agent),
         FOREIGN KEY (page_id, number) REFERENCES versions (page_id, number) ON DELETE CASCADE
     );
     INSERT INTO version_authors_new (page_id, number, member_id)
         SELECT page_id, number, member_id FROM version_authors;
     DROP TABLE version_authors;
     ALTER TABLE version_authors_new RENAME TO version_authors;",
    // A standalone Agent has a name, Tokens and Grants of its own. A Token
    // belongs to either a Member or an Agent, and so does a Version's author.
    // The Token tables are rebuilt with their Areas set aside first, since
    // dropping `tokens` would take the rows of `token_areas` with it.
    "CREATE TABLE agents (
         id TEXT PRIMARY KEY,
         name TEXT NOT NULL,
         created_at INTEGER NOT NULL,
         deactivated_at INTEGER
     );
     CREATE TABLE tokens_new (
         id TEXT PRIMARY KEY,
         member_id TEXT REFERENCES members (id) ON DELETE CASCADE,
         agent_id TEXT REFERENCES agents (id) ON DELETE CASCADE,
         name TEXT NOT NULL,
         secret_digest TEXT NOT NULL UNIQUE,
         read_only INTEGER NOT NULL,
         all_areas INTEGER NOT NULL,
         expires_at INTEGER,
         last_used_at INTEGER,
         created_at INTEGER NOT NULL,
         CHECK ((member_id IS NULL) != (agent_id IS NULL))
     );
     INSERT INTO tokens_new (id, member_id, name, secret_digest, read_only, all_areas, expires_at, last_used_at, created_at)
         SELECT id, member_id, name, secret_digest, read_only, all_areas, expires_at, last_used_at, created_at FROM tokens;
     CREATE TABLE kept_token_areas AS SELECT token_id, area_id FROM token_areas;
     DROP TABLE token_areas;
     DROP TABLE tokens;
     ALTER TABLE tokens_new RENAME TO tokens;
     CREATE INDEX tokens_by_member ON tokens (member_id);
     CREATE INDEX tokens_by_agent ON tokens (agent_id);
     CREATE TABLE token_areas (
         token_id TEXT NOT NULL REFERENCES tokens (id) ON DELETE CASCADE,
         area_id TEXT NOT NULL REFERENCES areas (id) ON DELETE CASCADE,
         PRIMARY KEY (token_id, area_id)
     );
     INSERT INTO token_areas SELECT token_id, area_id FROM kept_token_areas;
     DROP TABLE kept_token_areas;
     CREATE TABLE version_authors_new (
         page_id TEXT NOT NULL,
         number INTEGER NOT NULL,
         member_id TEXT REFERENCES members (id) ON DELETE CASCADE,
         agent_id TEXT REFERENCES agents (id) ON DELETE CASCADE,
         agent TEXT NOT NULL DEFAULT '',
         CHECK ((member_id IS NULL) != (agent_id IS NULL)),
         FOREIGN KEY (page_id, number) REFERENCES versions (page_id, number) ON DELETE CASCADE
     );
     INSERT INTO version_authors_new (page_id, number, member_id, agent)
         SELECT page_id, number, member_id, agent FROM version_authors;
     DROP TABLE version_authors;
     ALTER TABLE version_authors_new RENAME TO version_authors;
     CREATE UNIQUE INDEX version_authors_once
         ON version_authors (page_id, number, coalesce(member_id, ''), coalesce(agent_id, ''), agent);",
    // A Personal Area belongs to one Member (ADR-0008); Members who already
    // exist get theirs here, new ones when their account is created. Its IDs
    // are made like those of any Area: 16 random bytes in lowercase hex.
    // Deleting a Member must not take their Personal Area with it, since its
    // content may still be handed over, so the reference does not cascade.
    "ALTER TABLE areas ADD COLUMN personal_member_id TEXT REFERENCES members (id);
     CREATE UNIQUE INDEX one_personal_area_per_member ON areas (personal_member_id)
         WHERE personal_member_id IS NOT NULL;
     INSERT INTO areas (id, name, created_at, personal_member_id)
         SELECT lower(hex(randomblob(16))), 'Personal', unixepoch(), id FROM members;
     INSERT INTO nodes (id, area_id, parent_id, kind, created_at)
         SELECT lower(hex(randomblob(16))), id, NULL, 'root', created_at
         FROM areas WHERE personal_member_id IS NOT NULL;",
    // A Tag exists only on the Pages that carry it, so it has no table of its
    // own and disappears with the last of them. It is stored in lower case.
    "CREATE TABLE page_tags (
         page_id TEXT NOT NULL REFERENCES nodes (id) ON DELETE CASCADE,
         tag TEXT NOT NULL,
         PRIMARY KEY (page_id, tag)
     );
     CREATE INDEX page_tags_by_tag ON page_tags (tag);",
    // A Quick Note is a Page that stays known as its Member's wherever it is
    // moved, so the mark is on the node rather than on the Personal Area.
    "ALTER TABLE nodes ADD COLUMN quick_note_member_id TEXT REFERENCES members (id);
     CREATE INDEX quick_notes_by_member ON nodes (quick_note_member_id, created_at)
         WHERE quick_note_member_id IS NOT NULL;",
    // The Trash marks the top of each deleted Subtree, and each deleted Area;
    // what is beneath stays where it was, so restoring puts it all back. Who
    // deleted it is kept like the author of a Version. Removing that Member
    // or Agent must not bring the content back, so the reference is cleared
    // instead of taking the row with it. When what an Entry in the Trash was
    // beneath is removed for good, the Entry moves to the top of its Area and
    // `was_beneath` keeps the titles of where it was, as a JSON array.
    "CREATE TABLE trash (
         node_id TEXT PRIMARY KEY REFERENCES nodes (id) ON DELETE CASCADE,
         trashed_at INTEGER NOT NULL,
         member_id TEXT REFERENCES members (id) ON DELETE SET NULL,
         agent_id TEXT REFERENCES agents (id) ON DELETE SET NULL,
         agent TEXT NOT NULL DEFAULT '',
         was_beneath TEXT
     );
     CREATE TABLE deleted_areas (
         area_id TEXT PRIMARY KEY REFERENCES areas (id) ON DELETE CASCADE,
         deleted_at INTEGER NOT NULL,
         member_id TEXT REFERENCES members (id) ON DELETE SET NULL,
         agent_id TEXT REFERENCES agents (id) ON DELETE SET NULL,
         agent TEXT NOT NULL DEFAULT ''
     );",
    // The file itself is in the data directory under its content hash, which
    // several Attachments share when they hold the same file.
    "CREATE TABLE attachments (
         id TEXT PRIMARY KEY,
         page_id TEXT NOT NULL REFERENCES nodes (id) ON DELETE CASCADE,
         name TEXT NOT NULL,
         size INTEGER NOT NULL,
         content_type TEXT NOT NULL,
         content_hash TEXT NOT NULL,
         attached_at INTEGER NOT NULL
     );
     CREATE INDEX attachments_by_page ON attachments (page_id, attached_at);",
    // OAuth (ADR-0010). Any client may register itself; its redirect
    // addresses are a JSON array. A connection a Member allows is a Token of
    // theirs that names its client; the client never sees that Token's own
    // secret, only short-lived access tokens for it, which go with it. An
    // authorization code is kept only as a digest, like every secret.
    "CREATE TABLE oauth_clients (
         id TEXT PRIMARY KEY,
         name TEXT NOT NULL,
         redirect_uris TEXT NOT NULL,
         created_at INTEGER NOT NULL
     );
     ALTER TABLE tokens ADD COLUMN client_id TEXT REFERENCES oauth_clients (id) ON DELETE CASCADE;
     CREATE TABLE authorization_codes (
         digest TEXT PRIMARY KEY,
         client_id TEXT NOT NULL REFERENCES oauth_clients (id) ON DELETE CASCADE,
         member_id TEXT NOT NULL REFERENCES members (id) ON DELETE CASCADE,
         redirect_uri TEXT NOT NULL,
         code_challenge TEXT NOT NULL,
         expires_at INTEGER NOT NULL
     );
     CREATE TABLE access_tokens (
         digest TEXT PRIMARY KEY,
         token_id TEXT NOT NULL REFERENCES tokens (id) ON DELETE CASCADE,
         expires_at INTEGER NOT NULL
     );
     CREATE INDEX access_tokens_by_token ON access_tokens (token_id);",
    // A connection's refresh tokens. Each works once and is then kept as
    // used, so one presented again is recognised as stolen and the whole
    // connection ends (OAuth 2.1 refresh token rotation). They go with the
    // connection's Token.
    "CREATE TABLE refresh_tokens (
         digest TEXT PRIMARY KEY,
         token_id TEXT NOT NULL REFERENCES tokens (id) ON DELETE CASCADE,
         used_at INTEGER
     );
     CREATE INDEX refresh_tokens_by_token ON refresh_tokens (token_id);",
    // A Member may limit a connection on the consent page, to reading or to
    // chosen Areas, as a Token is limited. The code remembers the limits
    // until it is exchanged for the connection.
    "ALTER TABLE authorization_codes ADD COLUMN read_only INTEGER NOT NULL DEFAULT 0;
     ALTER TABLE authorization_codes ADD COLUMN all_areas INTEGER NOT NULL DEFAULT 1;
     CREATE TABLE authorization_code_areas (
         code_digest TEXT NOT NULL REFERENCES authorization_codes (digest) ON DELETE CASCADE,
         area_id TEXT NOT NULL REFERENCES areas (id) ON DELETE CASCADE,
         PRIMARY KEY (code_digest, area_id)
     );",
    // Settings of the whole Workspace, which a Workspace Admin changes. One
    // installation is one Workspace (ADR-0002), so there is exactly one row.
    // Connecting AI can be turned off, for example while a policy is being
    // decided; the connections are kept, so turning it on again restores them.
    "CREATE TABLE workspace_settings (
         id INTEGER PRIMARY KEY CHECK (id = 1),
         connecting_ai INTEGER NOT NULL DEFAULT 1
     );
     INSERT INTO workspace_settings (id) VALUES (1);",
    // A code asked for with a redirect address is exchanged only with the
    // same one (RFC 6749, 4.1.3). An exchanged code is kept, naming the
    // connection it made, so that one presented again ends that connection
    // (4.1.2); it goes with the connection.
    "ALTER TABLE authorization_codes ADD COLUMN redirect_uri_named INTEGER NOT NULL DEFAULT 1;
     ALTER TABLE authorization_codes ADD COLUMN token_id TEXT REFERENCES tokens (id) ON DELETE CASCADE;",
    // PDF Styles, shared across the Workspace. Exactly one is the default:
    // the index allows no second, and no operation takes the flag from the
    // last. "Standard" holds the look PDFs had before there were PDF Styles,
    // so every Workspace, new or upgraded, starts with it.
    "CREATE TABLE pdf_styles (
         id TEXT PRIMARY KEY,
         name TEXT NOT NULL,
         is_default INTEGER NOT NULL DEFAULT 0,
         text_color TEXT NOT NULL,
         heading_color TEXT NOT NULL,
         accent_color TEXT NOT NULL,
         body_font TEXT NOT NULL,
         heading_font TEXT NOT NULL,
         code_font TEXT NOT NULL,
         body_size REAL NOT NULL,
         h1_size REAL NOT NULL,
         h2_size REAL NOT NULL,
         h3_size REAL NOT NULL,
         cover INTEGER NOT NULL,
         toc INTEGER NOT NULL,
         toc_depth INTEGER NOT NULL,
         footer_text TEXT,
         language TEXT NOT NULL,
         created_at INTEGER NOT NULL
     );
     CREATE UNIQUE INDEX pdf_styles_by_name ON pdf_styles (name COLLATE NOCASE);
     CREATE UNIQUE INDEX one_default_pdf_style ON pdf_styles (is_default) WHERE is_default;
     INSERT INTO pdf_styles (id, name, is_default, text_color, heading_color, accent_color, body_font, heading_font,
         code_font, body_size, h1_size, h2_size, h3_size, cover, toc, toc_depth, footer_text, language, created_at)
     VALUES ('standard', 'Standard', 1, '#23252b', '#17181c', '#2f5f8a', 'Inter', 'Inter', 'JetBrains Mono',
         9.6, 26, 13.5, 11, 1, 1, 2, NULL, 'en', 0);",
    // Fonts uploaded by Workspace Admins for PDF Styles, each file one style
    // of one family, kept beside the database under the hash of its content
    // (ADR-0009). Typst picks a family's file by weight and italic, so the
    // family has at most one file of each; families match as Typst matches
    // them, in any case.
    "CREATE TABLE fonts (
         id TEXT PRIMARY KEY,
         family TEXT NOT NULL,
         weight INTEGER NOT NULL,
         italic INTEGER NOT NULL,
         file_name TEXT NOT NULL,
         content_hash TEXT NOT NULL,
         uploaded_at INTEGER NOT NULL
     );
     CREATE UNIQUE INDEX one_font_per_style ON fonts (family COLLATE NOCASE, weight, italic);",
    // A PDF Style's logo: its file lies in pdf-logos beside the database
    // under the SHA-256 of its content (ADR-0009), apart from Attachments,
    // whose clean-up only asks the attachments table. Its format is the one
    // its content was found to have, so it is never judged by its name.
    "ALTER TABLE pdf_styles ADD COLUMN logo_name TEXT;
     ALTER TABLE pdf_styles ADD COLUMN logo_format TEXT;
     ALTER TABLE pdf_styles ADD COLUMN logo_hash TEXT;",
    // A Guest is an outside person with an account, invited to chosen Areas
    // or Subtrees; a Grant to all Members does not reach them.
    "ALTER TABLE members ADD COLUMN guest INTEGER NOT NULL DEFAULT 0;",
    // A Member's or Guest's Profile picture: a square PNG Turtle made from
    // what they uploaded, its file in profile-pictures beside the database
    // under the SHA-256 of its content (ADR-0009).
    "ALTER TABLE members ADD COLUMN picture_hash TEXT;",
    // Each import, so it can be looked at and undone later: who started it,
    // from what, the Pages and Folders it created and, for an import from
    // Confluence, the Page holding its report. An Entry it created that is
    // removed for good leaves the record.
    "CREATE TABLE imports (
         id TEXT PRIMARY KEY,
         area_id TEXT NOT NULL REFERENCES areas (id) ON DELETE CASCADE,
         source TEXT NOT NULL,
         started_at INTEGER NOT NULL,
         member_id TEXT REFERENCES members (id) ON DELETE SET NULL,
         agent_id TEXT REFERENCES agents (id) ON DELETE SET NULL,
         agent TEXT NOT NULL DEFAULT '',
         report_page_id TEXT REFERENCES nodes (id) ON DELETE SET NULL,
         undone_at INTEGER
     );
     CREATE INDEX imports_by_area ON imports (area_id, started_at);
     CREATE TABLE import_entries (
         import_id TEXT NOT NULL REFERENCES imports (id) ON DELETE CASCADE,
         node_id TEXT NOT NULL REFERENCES nodes (id) ON DELETE CASCADE,
         PRIMARY KEY (import_id, node_id)
     );",
    // Where each Page an import from Confluence created came from: the
    // space's key, and the page's title and ID in Confluence, so a later
    // import can point a link to that page at the Page. It stays with the
    // Page whatever becomes of the import's record, so it holds when it was
    // imported itself.
    "CREATE TABLE confluence_origins (
         node_id TEXT PRIMARY KEY REFERENCES nodes (id) ON DELETE CASCADE,
         import_id TEXT REFERENCES imports (id) ON DELETE SET NULL,
         imported_at INTEGER NOT NULL,
         space_key TEXT NOT NULL,
         title TEXT NOT NULL,
         page_id TEXT NOT NULL
     );",
    // A Page or Folder that broke Inheritance governs its Subtree with its
    // own Grants, also once none are left: then only the Admins of its Area
    // reach it. An Area's root always governs and is never marked.
    "ALTER TABLE nodes ADD COLUMN own_grants INTEGER NOT NULL DEFAULT 0;
     UPDATE nodes SET own_grants = 1
     WHERE parent_id IS NOT NULL AND id IN (SELECT node_id FROM grants);",
    // Listing Areas asks each one someone cannot read as a whole for its
    // Subtrees with Grants of their own.
    "CREATE INDEX nodes_with_own_grants ON nodes (area_id) WHERE own_grants;",
    // A Share Link on an Area's root or on a Page or Folder. Unlike a Token,
    // its secret is kept as it is: it only reads, and an Admin copies the
    // address again from the list. It belongs to the Area, not to whoever
    // made it, so removing them keeps it. It goes when its root is deleted
    // for good. A Workspace Admin can turn every Share Link off at once; they
    // are kept for when they are turned on again.
    "CREATE TABLE share_links (
         id TEXT PRIMARY KEY,
         secret TEXT NOT NULL UNIQUE,
         root_id TEXT NOT NULL REFERENCES nodes (id) ON DELETE CASCADE,
         label TEXT NOT NULL DEFAULT '',
         password_hash TEXT,
         expires_at INTEGER,
         created_at INTEGER NOT NULL,
         member_id TEXT REFERENCES members (id) ON DELETE SET NULL,
         agent_id TEXT REFERENCES agents (id) ON DELETE SET NULL,
         agent TEXT NOT NULL DEFAULT ''
     );
     CREATE INDEX share_links_by_root ON share_links (root_id);
     ALTER TABLE workspace_settings ADD COLUMN share_links INTEGER NOT NULL DEFAULT 1;",
    // An invitation of a Guest to an Area's root or to a Subtree with its own
    // Grants, stored by a digest of its secret until it is accepted. It
    // keeps the Area it was made in, so it lapses once its Subtree leaves.
    "CREATE TABLE guest_invitations (
         id TEXT PRIMARY KEY,
         secret_digest TEXT NOT NULL UNIQUE,
         email TEXT NOT NULL,
         node_id TEXT NOT NULL REFERENCES nodes (id) ON DELETE CASCADE,
         area_id TEXT NOT NULL,
         role TEXT NOT NULL CHECK (role IN ('read', 'write')),
         created_at INTEGER NOT NULL,
         expires_at INTEGER NOT NULL
     );
     CREATE INDEX guest_invitations_by_node ON guest_invitations (node_id);",
    // Groups of Members that a Grant can name as `group:<id>`, so access
    // follows teams. Only Members are in one; a Group holds no Group. A
    // Group's Grants go with it, which `ops::groups` deletes itself, since
    // `grants.holder` is text and has no foreign key.
    "CREATE TABLE groups (
         id TEXT PRIMARY KEY,
         name TEXT NOT NULL,
         created_at INTEGER NOT NULL
     );
     CREATE UNIQUE INDEX groups_by_name ON groups (name COLLATE NOCASE);
     CREATE TABLE group_members (
         group_id TEXT NOT NULL REFERENCES groups (id) ON DELETE CASCADE,
         member_id TEXT NOT NULL REFERENCES members (id) ON DELETE CASCADE,
         PRIMARY KEY (group_id, member_id)
     );
     CREATE INDEX group_members_by_member ON group_members (member_id);",
    // Signing in through the Workspace's Identity Provider over OpenID
    // Connect (ADR-0017). An account is linked to the provider's issuer and
    // subject, never to an email address; one link per account and issuer,
    // so a second provider could come later. An account made through the
    // provider has no password: its `password_hash` is empty, which no
    // password matches, until a password reset sets one. A session started
    // through the provider is marked, since it lasts shorter and is what a
    // Workspace Admin must use to turn off password sign-in for Members. The
    // allowed email domains are a JSON array of lowercase domains.
    "CREATE TABLE provider_links (
         issuer TEXT NOT NULL,
         subject TEXT NOT NULL,
         member_id TEXT NOT NULL REFERENCES members (id) ON DELETE CASCADE,
         linked_at INTEGER NOT NULL,
         PRIMARY KEY (issuer, subject),
         UNIQUE (member_id, issuer)
     );
     ALTER TABLE sessions ADD COLUMN through_provider INTEGER NOT NULL DEFAULT 0;
     ALTER TABLE workspace_settings ADD COLUMN allowed_email_domains TEXT NOT NULL DEFAULT '[]';
     ALTER TABLE workspace_settings ADD COLUMN member_password_sign_in INTEGER NOT NULL DEFAULT 1;",
    // A Group tied to a group at the Identity Provider, by the provider's
    // name or ID for it, compared exactly; NULL for a Group filled by hand.
    // One provider group fills one Group only.
    "ALTER TABLE groups ADD COLUMN provider_group TEXT;
     CREATE UNIQUE INDEX groups_by_provider_group ON groups (provider_group) WHERE provider_group IS NOT NULL;",
    // The language a Member or Guest chose for the web app, as its code
    // ('en', 'de'); NULL follows their browser.
    "ALTER TABLE members ADD COLUMN language TEXT;",
    // A Page that is a Template, a starting point for new Pages: 'area' for
    // the Area it is in now, 'workspace' for every Area; NULL for a Page
    // that is not one, as every Page was before.
    "ALTER TABLE nodes ADD COLUMN template TEXT CHECK (template IN ('area', 'workspace'));
     CREATE INDEX templates ON nodes (template, area_id) WHERE template IS NOT NULL;",
    // Comments on a Page, in Threads one level deep. They are not content:
    // no Version, Markdown or Export holds them. A Thread has a table of its
    // own, so it can later know a passage of the Page it is about. Each
    // Comment keeps its author as a Version does; one deleted while replies
    // follow it keeps its place with neither text nor author. The people a
    // Comment mentions are listed, so a person finds what waits for them.
    "CREATE TABLE comment_threads (
         id TEXT PRIMARY KEY,
         page_id TEXT NOT NULL REFERENCES nodes (id) ON DELETE CASCADE,
         started_at INTEGER NOT NULL,
         resolved_at INTEGER
     );
     CREATE INDEX comment_threads_by_page ON comment_threads (page_id, started_at);
     CREATE TABLE comments (
         id TEXT PRIMARY KEY,
         thread_id TEXT NOT NULL REFERENCES comment_threads (id) ON DELETE CASCADE,
         markdown TEXT NOT NULL,
         written_at INTEGER NOT NULL,
         member_id TEXT REFERENCES members (id) ON DELETE SET NULL,
         agent_id TEXT REFERENCES agents (id) ON DELETE SET NULL,
         agent TEXT NOT NULL DEFAULT '',
         deleted_at INTEGER
     );
     CREATE INDEX comments_in_thread ON comments (thread_id, written_at);
     CREATE INDEX comments_by_member ON comments (member_id);
     CREATE TABLE comment_mentions (
         comment_id TEXT NOT NULL REFERENCES comments (id) ON DELETE CASCADE,
         person_id TEXT NOT NULL,
         PRIMARY KEY (comment_id, person_id)
     );
     CREATE INDEX comment_mentions_by_person ON comment_mentions (person_id);",
    // The passage of its Page a Thread is about, for one started on a
    // passage: the text it held then, and where it is, as two Yjs relative
    // positions in the Page's collaborative document that move with its
    // text. It is not content: nothing of it is written into the Page.
    "ALTER TABLE comment_threads ADD COLUMN quote TEXT;
     ALTER TABLE comment_threads ADD COLUMN passage_start BLOB;
     ALTER TABLE comment_threads ADD COLUMN passage_end BLOB;",
    // When its author last changed a Comment's text; none for one that
    // reads as it was written. The earlier text is kept nowhere.
    "ALTER TABLE comments ADD COLUMN edited_at INTEGER;",
    // Whether Turtle mails a Member or Guest about Comments: on for
    // everyone, also for accounts that exist, until they turn it off.
    "ALTER TABLE members ADD COLUMN comment_mails INTEGER NOT NULL DEFAULT 1;",
    // Tokens that need a recent sign-in (#179): after how many days without
    // a sign-in through the Identity Provider a Member's Tokens stop, NULL
    // while the Workspace has not set it, and when each linked account last
    // signed in through the provider. A link made before this starts from
    // the newest session its person started through the provider, else from
    // when it was made, so that setting the days does not stop everyone at
    // once.
    "ALTER TABLE workspace_settings ADD COLUMN tokens_need_sign_in_days INTEGER;
     ALTER TABLE provider_links ADD COLUMN last_sign_in_at INTEGER NOT NULL DEFAULT 0;
     UPDATE provider_links SET last_sign_in_at = COALESCE(
         (SELECT MAX(sessions.created_at) FROM sessions
          WHERE sessions.member_id = provider_links.member_id AND sessions.through_provider),
         linked_at);",
    // The Template a new Page of the Area starts from in the web app, chosen
    // by an Admin of the Area; NULL for an empty Page, as every Area had
    // before. It holds only while that Page is a Template offered in the
    // Area, which is decided when it is read; removing the Page for good
    // clears it.
    "ALTER TABLE areas ADD COLUMN default_template_id TEXT REFERENCES nodes (id) ON DELETE SET NULL;",
    // Comments an import brought in. Where no account is the author, the
    // Comment keeps the name the Export held and belongs to nobody:
    // `author_name` is the person's name, with `agent` the Agent that wrote
    // for them, or empty for a standalone Agent, whose name is in `agent`.
    // Every Comment an import wrote points at that import, as a Page from
    // Confluence does, so it is known who brought it in and when; such a
    // Comment makes no Thread wait for anyone.
    "ALTER TABLE comments ADD COLUMN author_name TEXT;
     ALTER TABLE comments ADD COLUMN import_id TEXT REFERENCES imports (id) ON DELETE SET NULL;",
    // An Area's mark (#230): the icon and colour its Admin chose, each a
    // name from the palettes in `ops::area_marks`; NULL for the first
    // letter of its name and the colour derived from its ID, which every
    // Area had before.
    "ALTER TABLE areas ADD COLUMN icon TEXT;
     ALTER TABLE areas ADD COLUMN color TEXT;",
    // Backup Targets (#229): where Turtle writes the Export of every Area
    // but the Personal Areas by itself, once a day and when asked. For now
    // one Git repository, reached over HTTPS with an access token, sealed
    // with TURTLE_SECRET_KEY and given back by no operation (ADR-0021); empty
    // for none. `kind` lets other places fit later.
    // A run reads as the Workspace Admin who set the target up. The last
    // run's outcome is kept for the settings screen: `last_outcome` is
    // `pushed`, `unchanged` or why it failed, `last_commit` what the branch
    // then held.
    "CREATE TABLE backup_targets (
         id TEXT PRIMARY KEY,
         kind TEXT NOT NULL CHECK (kind IN ('git')),
         address TEXT NOT NULL,
         branch TEXT NOT NULL,
         sealed_access_token TEXT NOT NULL,
         set_by TEXT NOT NULL REFERENCES members (id),
         set_at INTEGER NOT NULL,
         last_run_at INTEGER,
         last_outcome TEXT,
         last_commit TEXT
     );",
];

/// Refuses a database that the running Turtle has not brought up to this
/// binary's schema, for what opens it beside that Turtle: migrating it there
/// would change the tables under a Turtle of another version.
pub fn ensure_up_to_date(path: &Path) -> anyhow::Result<()> {
    let db = Connection::open(path)
        .with_context(|| format!("opening {}", path.display()))?;
    let applied: i64 = db.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    anyhow::ensure!(
        applied as usize == MIGRATIONS.len(),
        "{} belongs to another version of Turtle than this command. Run the command with the turtle binary Turtle runs with.",
        path.display()
    );
    Ok(())
}

pub fn open(path: &Path) -> anyhow::Result<Connection> {
    let mut db =
        Connection::open(path).with_context(|| format!("opening {}", path.display()))?;
    db.pragma_update(None, "journal_mode", "WAL")?;
    db.pragma_update(None, "foreign_keys", true)?;
    // Turtle holds two connections, one for operations and one for the open
    // Pages. A transaction that reads before it writes fails at once, without
    // waiting, when the other connection wrote in between; one that takes
    // its turn to write as it begins waits for the other instead.
    db.set_transaction_behavior(rusqlite::TransactionBehavior::Immediate);

    let applied: i64 = db.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    let applied = applied as usize;
    anyhow::ensure!(
        applied <= MIGRATIONS.len(),
        "{} was written by a newer version of Turtle",
        path.display()
    );
    if applied < MIGRATIONS.len() {
        // A database that is new holds nothing to go back to.
        let holds_something: bool = db.query_row("SELECT EXISTS (SELECT 1 FROM sqlite_master)", [], |row| row.get(0))?;
        if holds_something {
            keep_copy_before_update(&db, path)?;
        }
        // All of them or none: an update that fails part way leaves the
        // database as the Release before wrote it, which still starts on
        // it, and the next start does not put a half-updated database in
        // the place of the copy kept above.
        let transaction = db.transaction()?;
        for (index, migration) in MIGRATIONS.iter().enumerate().skip(applied) {
            transaction
                .execute_batch(migration)
                .with_context(|| format!("applying migration {}", index + 1))?;
        }
        transaction.pragma_update(None, "user_version", MIGRATIONS.len() as i64)?;
        transaction.commit()?;
    }
    Ok(db)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn add_member(db: &Connection) -> rusqlite::Result<usize> {
        db.execute(
            "INSERT INTO members (id, email, name, password_hash, workspace_admin, created_at)
             VALUES ('m1', 'ada@example.com', 'Ada', 'hash', 1, 0)",
            [],
        )
    }

    #[test]
    fn the_first_start_creates_the_data_directory_and_the_database_in_it() {
        let parent = tempfile::tempdir().unwrap();
        let data_dir = parent.path().join("not/yet/there");

        let path = database_in(&data_dir).unwrap();
        let db = open(&path).unwrap();

        assert_eq!(path, data_dir.join("turtle.db"));
        assert!(path.is_file());
        add_member(&db).expect("the schema is in place");
    }

    #[test]
    fn a_transaction_that_reads_first_still_writes_when_the_other_connection_wrote_meanwhile() {
        // Turtle holds two connections: one for operations, one for the open Pages.
        let data_dir = tempfile::tempdir().unwrap();
        let path = database_in(data_dir.path()).unwrap();
        let mut operations = open(&path).unwrap();
        let open_pages = open(&path).unwrap();

        let transaction = operations.transaction().unwrap();
        let members: i64 = transaction.query_row("SELECT COUNT(*) FROM members", [], |row| row.get(0)).unwrap();
        assert_eq!(members, 0);
        let saving = std::thread::spawn(move || {
            open_pages.execute("INSERT INTO pages (id, state) VALUES ('p1', x'00')", [])
        });
        // Long enough for the other connection to have written, if it can.
        std::thread::sleep(std::time::Duration::from_millis(300));
        add_member(&transaction).expect("the write of a transaction that began by reading");
        transaction.commit().unwrap();

        saving.join().unwrap().expect("the other connection waits its turn");
    }

    #[test]
    fn a_later_start_keeps_what_is_there() {
        let data_dir = tempfile::tempdir().unwrap();
        let path = database_in(data_dir.path()).unwrap();
        add_member(&open(&path).unwrap()).unwrap();

        let db = open(&database_in(data_dir.path()).unwrap()).unwrap();

        let name: String = db
            .query_row("SELECT name FROM members WHERE id = 'm1'", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(name, "Ada");
    }

    #[test]
    fn an_older_database_is_brought_up_to_date_on_start() {
        let data_dir = tempfile::tempdir().unwrap();
        let path = database_in(data_dir.path()).unwrap();
        {
            // What the first slice wrote, before migrations were numbered.
            let old = Connection::open(&path).unwrap();
            old.execute_batch(
                "CREATE TABLE pages (id TEXT PRIMARY KEY, state BLOB NOT NULL);
                 INSERT INTO pages (id, state) VALUES ('p1', x'0102');",
            )
            .unwrap();
        }

        let db = open(&path).unwrap();

        add_member(&db).expect("the newer tables were added");
        let state: Vec<u8> = db
            .query_row("SELECT state FROM pages WHERE id = 'p1'", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(state, vec![1, 2]);
    }

    #[test]
    fn tokens_with_their_areas_and_version_authors_survive_the_arrival_of_agents() {
        let data_dir = tempfile::tempdir().unwrap();
        let path = database_in(data_dir.path()).unwrap();
        {
            // As the database was before standalone Agents.
            let old = Connection::open(&path).unwrap();
            old.pragma_update(None, "foreign_keys", true).unwrap();
            let before_agents = 8;
            for migration in &MIGRATIONS[..before_agents] {
                old.execute_batch(migration).unwrap();
            }
            old.pragma_update(None, "user_version", before_agents as i64).unwrap();
            add_member(&old).unwrap();
            old.execute_batch(
                "INSERT INTO areas (id, name, created_at) VALUES ('a1', 'Engineering', 0);
                 INSERT INTO nodes (id, area_id, parent_id, kind, created_at) VALUES ('p1', 'a1', NULL, 'root', 0);
                 INSERT INTO tokens (id, member_id, name, secret_digest, read_only, all_areas, created_at)
                     VALUES ('t1', 'm1', 'Claude', 'digest', 0, 0, 0);
                 INSERT INTO token_areas (token_id, area_id) VALUES ('t1', 'a1');
                 INSERT INTO versions (page_id, number, markdown, recorded_at) VALUES ('p1', 1, 'One.', 0);
                 INSERT INTO version_authors (page_id, number, member_id, agent) VALUES ('p1', 1, 'm1', 'Claude');",
            )
            .unwrap();
        }

        let db = open(&path).unwrap();

        let token: (String, String) = db
            .query_row(
                "SELECT tokens.member_id, token_areas.area_id FROM tokens JOIN token_areas ON token_areas.token_id = tokens.id",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(token, ("m1".into(), "a1".into()));
        let author: (String, String) = db
            .query_row("SELECT member_id, agent FROM version_authors", [], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap();
        assert_eq!(author, ("m1".into(), "Claude".into()));
    }

    #[test]
    fn members_who_already_exist_get_a_personal_area_each() {
        let data_dir = tempfile::tempdir().unwrap();
        let path = database_in(data_dir.path()).unwrap();
        {
            // As the database was before Personal Areas.
            let old = Connection::open(&path).unwrap();
            // Personal Areas came with the tenth migration.
            let before_personal_areas = 9;
            for migration in &MIGRATIONS[..before_personal_areas] {
                old.execute_batch(migration).unwrap();
            }
            old.pragma_update(None, "user_version", before_personal_areas as i64).unwrap();
            add_member(&old).unwrap();
            old.execute_batch(
                "INSERT INTO members (id, email, name, password_hash, workspace_admin, created_at)
                     VALUES ('m2', 'grace@example.com', 'Grace', 'hash', 0, 0);
                 INSERT INTO areas (id, name, created_at) VALUES ('a1', 'Engineering', 0);
                 INSERT INTO nodes (id, area_id, parent_id, kind, created_at) VALUES ('r1', 'a1', NULL, 'root', 0);",
            )
            .unwrap();
        }

        let db = open(&path).unwrap();

        let mut statement = db
            .prepare(
                "SELECT areas.name, areas.personal_member_id, count(nodes.id), length(areas.id)
                 FROM areas JOIN nodes ON nodes.area_id = areas.id AND nodes.parent_id IS NULL
                 GROUP BY areas.id ORDER BY areas.personal_member_id",
            )
            .unwrap();
        let areas: Vec<(String, Option<String>, i64, i64)> = statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(
            areas,
            [
                ("Engineering".into(), None, 1, 2),
                ("Personal".into(), Some("m1".into()), 1, 32),
                ("Personal".into(), Some("m2".into()), 1, 32),
            ]
        );
    }

    #[test]
    fn pages_that_already_exist_are_no_templates() {
        let data_dir = tempfile::tempdir().unwrap();
        let path = database_in(data_dir.path()).unwrap();
        {
            // As the database was before Templates. Found by what it adds, for
            // a later migration may be added behind it.
            let old = Connection::open(&path).unwrap();
            let before_templates = MIGRATIONS
                .iter()
                .position(|migration| migration.contains("ADD COLUMN template "))
                .expect("the migration that brings Templates");
            for migration in &MIGRATIONS[..before_templates] {
                old.execute_batch(migration).unwrap();
            }
            old.pragma_update(None, "user_version", before_templates as i64).unwrap();
            old.execute_batch(
                "INSERT INTO areas (id, name, created_at) VALUES ('a1', 'Engineering', 0);
                 INSERT INTO nodes (id, area_id, parent_id, kind, created_at) VALUES ('r1', 'a1', NULL, 'root', 0);
                 INSERT INTO nodes (id, area_id, parent_id, kind, title, created_at) VALUES ('p1', 'a1', 'r1', 'page', 'Runbook', 0);",
            )
            .unwrap();
        }

        let db = open(&path).unwrap();

        let templates: i64 = db
            .query_row("SELECT count(*) FROM nodes WHERE template IS NOT NULL", [], |row| row.get(0))
            .unwrap();
        assert_eq!(templates, 0);
        let title: String = db.query_row("SELECT title FROM nodes WHERE id = 'p1'", [], |row| row.get(0)).unwrap();
        assert_eq!(title, "Runbook");
    }

    #[test]
    fn a_link_to_the_provider_starts_from_its_persons_newest_session_through_it_else_from_when_it_was_made() {
        let data_dir = tempfile::tempdir().unwrap();
        let path = database_in(data_dir.path()).unwrap();
        {
            // As the database was before Tokens could need a recent sign-in.
            // Found by what it adds, for a later migration may be added
            // behind it.
            let old = Connection::open(&path).unwrap();
            let before = MIGRATIONS
                .iter()
                .position(|migration| migration.contains("ADD COLUMN last_sign_in_at "))
                .expect("the migration that brings the time of the last sign-in");
            for migration in &MIGRATIONS[..before] {
                old.execute_batch(migration).unwrap();
            }
            old.pragma_update(None, "user_version", before as i64).unwrap();
            old.execute_batch(
                "INSERT INTO members (id, email, name, password_hash, workspace_admin, created_at) VALUES
                     ('m1', 'ada@example.org', 'Ada', '', 1, 0),
                     ('m2', 'grace@example.org', 'Grace', '', 0, 0);
                 INSERT INTO provider_links (issuer, subject, member_id, linked_at) VALUES
                     ('https://id.example.org', 's1', 'm1', 100),
                     ('https://id.example.org', 's2', 'm2', 200);
                 INSERT INTO sessions (id, member_id, created_at, expires_at, through_provider) VALUES
                     ('older', 'm1', 300, 900, 1),
                     ('newest through the provider', 'm1', 400, 900, 1),
                     ('with a password', 'm1', 500, 900, 0),
                     ('with a password too', 'm2', 600, 900, 0);",
            )
            .unwrap();
        }

        let db = open(&path).unwrap();

        let mut statement = db.prepare("SELECT member_id, last_sign_in_at FROM provider_links ORDER BY member_id").unwrap();
        let starts: Vec<(String, i64)> =
            statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?))).unwrap().collect::<Result<_, _>>().unwrap();
        assert_eq!(starts, [("m1".to_string(), 400), ("m2".to_string(), 200)]);
        let days: Option<i64> = db.query_row("SELECT tokens_need_sign_in_days FROM workspace_settings", [], |row| row.get(0)).unwrap();
        assert_eq!(days, None, "nothing is set, so nothing changes");
    }

    #[test]
    fn areas_that_already_exist_have_no_default_template() {
        let data_dir = tempfile::tempdir().unwrap();
        let path = database_in(data_dir.path()).unwrap();
        {
            // As the database was before an Area had a default Template. Found
            // by what it adds, for a later migration may be added behind it.
            let old = Connection::open(&path).unwrap();
            let before = MIGRATIONS
                .iter()
                .position(|migration| migration.contains("ADD COLUMN default_template_id "))
                .expect("the migration that brings an Area's default Template");
            for migration in &MIGRATIONS[..before] {
                old.execute_batch(migration).unwrap();
            }
            old.pragma_update(None, "user_version", before as i64).unwrap();
            old.execute_batch(
                "INSERT INTO areas (id, name, created_at) VALUES ('a1', 'Engineering', 0);
                 INSERT INTO nodes (id, area_id, parent_id, kind, created_at) VALUES ('r1', 'a1', NULL, 'root', 0);
                 INSERT INTO nodes (id, area_id, parent_id, kind, title, template, created_at) VALUES ('p1', 'a1', 'r1', 'page', 'Runbook', 'area', 0);",
            )
            .unwrap();
        }

        let db = open(&path).unwrap();

        let (name, default): (String, Option<String>) =
            db.query_row("SELECT name, default_template_id FROM areas WHERE id = 'a1'", [], |row| Ok((row.get(0)?, row.get(1)?))).unwrap();
        assert_eq!((name.as_str(), default), ("Engineering", None));
        // A Template removed for good is no Area's default any more.
        db.execute("UPDATE areas SET default_template_id = 'p1' WHERE id = 'a1'", []).unwrap();
        db.execute("DELETE FROM nodes WHERE id = 'p1'", []).unwrap();
        let default: Option<String> = db.query_row("SELECT default_template_id FROM areas WHERE id = 'a1'", [], |row| row.get(0)).unwrap();
        assert_eq!(default, None);
    }

    #[test]
    fn areas_that_already_exist_keep_their_letter_and_colour() {
        let data_dir = tempfile::tempdir().unwrap();
        let path = database_in(data_dir.path()).unwrap();
        {
            // As the database was before an Area had a mark of its own. Found
            // by what it adds, for a later migration may be added behind it.
            let old = Connection::open(&path).unwrap();
            let before = MIGRATIONS
                .iter()
                .position(|migration| migration.contains("ADD COLUMN icon "))
                .expect("the migration that brings an Area's mark");
            for migration in &MIGRATIONS[..before] {
                old.execute_batch(migration).unwrap();
            }
            old.pragma_update(None, "user_version", before as i64).unwrap();
            old.execute_batch("INSERT INTO areas (id, name, created_at) VALUES ('a1', 'Engineering', 0);").unwrap();
        }

        let db = open(&path).unwrap();

        let mark: (String, Option<String>, Option<String>) =
            db.query_row("SELECT name, icon, color FROM areas WHERE id = 'a1'", [], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?))).unwrap();
        assert_eq!(mark, ("Engineering".into(), None, None));
    }

    /// A database as the Release before this one left it, with a Member in
    /// it: every migration but the last is applied.
    fn database_of_the_release_before(path: &Path) -> usize {
        let before = MIGRATIONS.len() - 1;
        let old = Connection::open(path).unwrap();
        for migration in &MIGRATIONS[..before] {
            old.execute_batch(migration).unwrap();
        }
        old.pragma_update(None, "user_version", before as i64).unwrap();
        add_member(&old).unwrap();
        before
    }

    fn applied(db: &Connection) -> usize {
        db.query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0)).unwrap() as usize
    }

    fn member_names(db: &Connection) -> Vec<String> {
        let mut statement = db.prepare("SELECT name FROM members ORDER BY name").unwrap();
        let names = statement.query_map([], |row| row.get(0)).unwrap();
        names.collect::<Result<_, _>>().unwrap()
    }

    /// The tables and indexes of a database, as they were created.
    fn schema(db: &Connection) -> Vec<(String, Option<String>)> {
        let mut statement = db.prepare("SELECT name, sql FROM sqlite_master ORDER BY name").unwrap();
        let schema = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?))).unwrap();
        schema.collect::<Result<_, _>>().unwrap()
    }

    #[test]
    fn a_database_is_kept_as_it_was_before_an_update_changes_it_and_only_then() {
        let data_dir = tempfile::tempdir().unwrap();
        let path = database_in(data_dir.path()).unwrap();
        let before = database_of_the_release_before(&path);
        let copy = copy_before_update_of(&path);
        assert_eq!(copy, data_dir.path().join("turtle.db.before-update"));

        let db = open(&path).unwrap();

        assert_eq!(applied(&db), MIGRATIONS.len(), "the database is updated");
        let kept = Connection::open(&copy).unwrap();
        assert_eq!((applied(&kept), member_names(&kept)), (before, vec!["Ada".to_string()]), "the copy is not");
        drop(kept);
        let files: Vec<_> = std::fs::read_dir(data_dir.path()).unwrap().map(|entry| entry.unwrap().file_name()).collect();
        assert!(!files.iter().any(|name| name.to_string_lossy().ends_with(".partial")), "{files:?}");

        // A later start has nothing to update: it makes no copy and keeps this one.
        db.execute("UPDATE members SET name = 'Ada Lovelace'", []).unwrap();
        drop(db);
        let as_it_was = std::fs::read(&copy).unwrap();
        let db = open(&path).unwrap();
        assert_eq!(member_names(&db), ["Ada Lovelace"]);
        assert_eq!(std::fs::read(&copy).unwrap(), as_it_was);
    }

    #[test]
    fn the_copy_kept_before_an_update_is_the_way_back_to_the_release_before() {
        let data_dir = tempfile::tempdir().unwrap();
        let path = database_in(data_dir.path()).unwrap();
        let before = database_of_the_release_before(&path);
        let schema_before = schema(&Connection::open(&path).unwrap());
        {
            let updated = open(&path).unwrap();
            updated.execute("UPDATE members SET name = 'Changed after the update'", []).unwrap();
            assert!(applied(&updated) > before, "which the Release before refuses, as written by a newer Turtle");
        }

        // Going back: Turtle is stopped, and the copy takes the database's place.
        std::fs::rename(copy_before_update_of(&path), &path).unwrap();

        // Opened as the Release before does, which has only its own migrations.
        let back = Connection::open(&path).unwrap();
        back.pragma_update(None, "journal_mode", "WAL").unwrap();
        assert_eq!(applied(&back), before, "nothing for the Release before to refuse");
        assert_eq!(schema(&back), schema_before, "its tables, without what the update added");
        assert_eq!(member_names(&back), ["Ada"], "and what it held when the update began");
        add_member(&back).expect_err("Ada is there already");
        back.execute("UPDATE members SET name = 'Ada Lovelace'", []).expect("it can be written to");
    }

    #[test]
    fn only_the_copy_from_the_newest_update_is_kept() {
        let data_dir = tempfile::tempdir().unwrap();
        let path = database_in(data_dir.path()).unwrap();
        let before = database_of_the_release_before(&path);
        let copy = copy_before_update_of(&path);
        std::fs::write(&copy, "the copy an earlier update kept").unwrap();

        open(&path).unwrap();

        assert_eq!(applied(&Connection::open(&copy).unwrap()), before);
        let beside: Vec<String> = std::fs::read_dir(data_dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| name.contains("before-update"))
            .collect();
        assert_eq!(beside, ["turtle.db.before-update"]);
    }

    #[test]
    fn a_new_database_is_not_copied_and_the_oldest_one_is() {
        let data_dir = tempfile::tempdir().unwrap();
        let path = database_in(data_dir.path()).unwrap();
        open(&path).unwrap();
        assert!(!copy_before_update_of(&path).exists(), "there was nothing to keep");

        // What the first slice wrote, before migrations were numbered.
        let oldest_dir = tempfile::tempdir().unwrap();
        let oldest = database_in(oldest_dir.path()).unwrap();
        Connection::open(&oldest)
            .unwrap()
            .execute_batch("CREATE TABLE pages (id TEXT PRIMARY KEY, state BLOB NOT NULL); INSERT INTO pages (id, state) VALUES ('p1', x'0102');")
            .unwrap();
        open(&oldest).unwrap();
        let kept = Connection::open(copy_before_update_of(&oldest)).unwrap();
        assert_eq!(applied(&kept), 0);
        assert_eq!(kept.query_row("SELECT count(*) FROM pages", [], |row| row.get::<_, i64>(0)).unwrap(), 1);
    }

    #[test]
    fn a_database_whose_copy_cannot_be_written_is_not_updated() {
        let data_dir = tempfile::tempdir().unwrap();
        let path = database_in(data_dir.path()).unwrap();
        let before = database_of_the_release_before(&path);
        // Something Turtle cannot put the copy in the place of.
        let in_the_way = copy_before_update_of(&path);
        std::fs::create_dir(&in_the_way).unwrap();
        std::fs::write(in_the_way.join("kept"), "").unwrap();

        let error = open(&path).unwrap_err();

        let said = format!("{error:#}");
        assert!(said.contains("could not write it to") && said.contains("turtle.db.before-update"), "{said}");
        assert!(said.contains("The database is as it was."), "{said}");
        let db = Connection::open(&path).unwrap();
        assert_eq!((applied(&db), member_names(&db)), (before, vec!["Ada".to_string()]));
        let mut left: Vec<_> = std::fs::read_dir(data_dir.path()).unwrap().map(|entry| entry.unwrap().file_name()).collect();
        left.retain(|name| name.to_string_lossy().ends_with(".partial"));
        assert!(left.is_empty(), "nothing half-written is left: {left:?}");
    }

    #[test]
    fn an_update_that_fails_part_way_changes_nothing_and_keeps_the_way_back() {
        let data_dir = tempfile::tempdir().unwrap();
        let path = database_in(data_dir.path()).unwrap();
        // What the first slice wrote, with a table in the way of the third
        // migration: the first two can be applied, the third cannot.
        Connection::open(&path)
            .unwrap()
            .execute_batch(
                "CREATE TABLE pages (id TEXT PRIMARY KEY, state BLOB NOT NULL);
                 INSERT INTO pages (id, state) VALUES ('p1', x'0102');
                 CREATE TABLE areas (in_the_way TEXT);",
            )
            .unwrap();
        let schema_before = schema(&Connection::open(&path).unwrap());

        // Twice, as when whatever runs Turtle starts it again after it failed.
        for _ in 0..2 {
            let error = open(&path).unwrap_err();
            assert!(format!("{error:#}").contains("applying migration 3"), "{error:#}");

            for database in [path.clone(), copy_before_update_of(&path)] {
                let db = Connection::open(&database).unwrap();
                assert_eq!(applied(&db), 0, "{}", database.display());
                assert_eq!(schema(&db), schema_before, "no table of the second migration in {}", database.display());
                assert_eq!(db.query_row("SELECT count(*) FROM pages", [], |row| row.get::<_, i64>(0)).unwrap(), 1);
            }
        }
    }

    #[test]
    fn a_copy_holds_the_database_as_of_one_moment_while_it_is_written_to() {
        let data_dir = tempfile::tempdir().unwrap();
        let path = database_in(data_dir.path()).unwrap();
        // Turtle, with something not yet moved from the write-ahead log into the file.
        let turtle = open(&path).unwrap();
        add_member(&turtle).unwrap();
        let into = data_dir.path().join("copy.db");

        write_copy(&path, &into).unwrap();
        turtle.execute("UPDATE members SET name = 'Later'", []).unwrap();

        let taken = Connection::open(&into).unwrap();
        assert_eq!((applied(&taken), member_names(&taken)), (MIGRATIONS.len(), vec!["Ada".to_string()]));
        assert_eq!(std::fs::read_dir(data_dir.path()).unwrap().filter(|entry| entry.as_ref().unwrap().file_name().to_string_lossy().starts_with("copy")).count(), 1, "one file");
        write_copy(&path, &into).expect_err("a copy never overwrites a file");
    }

    #[test]
    fn a_database_from_a_newer_turtle_is_refused() {
        let data_dir = tempfile::tempdir().unwrap();
        let path = database_in(data_dir.path()).unwrap();
        Connection::open(&path)
            .unwrap()
            .pragma_update(None, "user_version", 9999)
            .unwrap();

        let error = open(&path).unwrap_err();

        assert!(
            error.to_string().contains("newer version of Turtle"),
            "{error}"
        );
    }

    #[test]
    fn a_database_of_another_schema_is_not_up_to_date() {
        let data_dir = tempfile::tempdir().unwrap();
        let path = database_in(data_dir.path()).unwrap();
        open(&path).unwrap();
        ensure_up_to_date(&path).expect("a database this binary opened is up to date");

        Connection::open(&path)
            .unwrap()
            .pragma_update(None, "user_version", MIGRATIONS.len() as i64 - 1)
            .unwrap();

        let error = ensure_up_to_date(&path).unwrap_err();
        assert!(error.to_string().contains("another version of Turtle"), "{error}");
        let applied: i64 = Connection::open(&path).unwrap().query_row("PRAGMA user_version", [], |row| row.get(0)).unwrap();
        assert_eq!(applied as usize, MIGRATIONS.len() - 1, "nothing was migrated");
    }
}
