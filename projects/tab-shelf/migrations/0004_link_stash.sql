-- A link moved into another stash (a session on the page) remembers that
-- stash's key. NULL means the stash it arrived with, named by its own
-- stashed_at and stashed_from (see crates/shelf-core/src/group.rs). The
-- link keeps its own stashed_at either way.
ALTER TABLE links ADD COLUMN stash_key TEXT;
