CREATE TABLE curseforge_content_origins (
	sha1 TEXT NOT NULL PRIMARY KEY,
	project_id INTEGER NOT NULL,
	file_id INTEGER NOT NULL,
	project_type TEXT NOT NULL,
	project_name TEXT NOT NULL,
	project_slug TEXT NULL,
	icon_url TEXT NULL,
	file_name TEXT NOT NULL,
	display_name TEXT NOT NULL,
	release_type INTEGER NOT NULL DEFAULT 1,
	date_published TEXT NULL,
	recorded_at INTEGER NOT NULL
);
