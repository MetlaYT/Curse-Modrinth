ALTER TABLE minecraft_users
ADD COLUMN provider TEXT NOT NULL DEFAULT 'microsoft';

ALTER TABLE settings
ADD COLUMN show_ely_by_skins INTEGER NOT NULL DEFAULT TRUE CHECK (show_ely_by_skins IN (0, 1));
