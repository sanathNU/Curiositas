-- Tags on a stash: the links stashed together, named by their stash key
-- (`<stashed_at>|<device>`, or `<day>|web` for links added by hand; see
-- crates/shelf-core/src/group.rs). Kept apart from the links, so moving some
-- of a stash's links into a folder keeps the tags on both parts.

CREATE TABLE stash_tags (
  stash_key TEXT NOT NULL,
  tag       TEXT NOT NULL,
  PRIMARY KEY (stash_key, tag)
);
CREATE INDEX stash_tags_tag ON stash_tags(tag);
