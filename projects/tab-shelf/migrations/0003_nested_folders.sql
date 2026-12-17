-- Folders inside folders: each folder's parent, or NULL at the top level.
-- Moves that would put a folder inside itself are refused by the UPDATE in
-- `sql::set_folder_parent`.
ALTER TABLE folders ADD COLUMN parent_id TEXT REFERENCES folders(id);
CREATE INDEX folders_parent ON folders(parent_id);

-- Looking a URL up across the shelf, to skip tabs that are already on it.
CREATE INDEX links_url ON links(url);
